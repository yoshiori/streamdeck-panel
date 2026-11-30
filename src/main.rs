//! Show herdr agents on a Stream Deck: one key per agent, colored by status.
//! Pressing a key focuses that agent's workspace and tab.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context;
use elgato_streamdeck::{DeviceStateUpdate, StreamDeck, list_devices, new_hidapi};
use image::DynamicImage;

use streamdeck_panel::herdr::HerdrCli;
use streamdeck_panel::panel::{KeyVisual, Slot, layout, visual};
use streamdeck_panel::render::render;
use streamdeck_panel::snapshot::parse_agents;

const REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const BLINK_HALF_PERIOD_MS: u128 = 500;
/// Upper bound on how long a key press waits before it is handled.
const INPUT_POLL: Duration = Duration::from_millis(50);
const BRIGHTNESS: u8 = 60;
/// hidapi reports EINTR only as text, so it is recognised by its strerror message.
const EINTR_MESSAGE: &str = "Interrupted system call";

fn main() -> anyhow::Result<()> {
    // Stop the loop on SIGINT/SIGTERM so the keys are cleared instead of
    // showing a stale state after `systemctl stop` or Ctrl-C.
    let running = Arc::new(AtomicBool::new(true));
    {
        let running = Arc::clone(&running);
        ctrlc::set_handler(move || running.store(false, Ordering::SeqCst))
            .context("failed to install the SIGINT/SIGTERM handler")?;
    }

    let hid = new_hidapi().context("failed to initialise hidapi")?;
    let (kind, serial) = list_devices(&hid).into_iter().next().context(
        "no Stream Deck found: check the USB connection and that your user can open /dev/hidraw*",
    )?;
    // `get_reader` takes `self: &Arc<Self>`, so the Arc is required even though
    // the deck is only used from this thread.
    #[allow(clippy::arc_with_non_send_sync)]
    let deck = Arc::new(StreamDeck::connect(&hid, kind, &serial).with_context(|| {
        format!("failed to open Stream Deck {serial}: is another program using it?")
    })?);
    deck.reset()?;
    deck.set_brightness(BRIGHTNESS)?;
    eprintln!("streamdeck-panel: using {kind:?} ({serial})");

    let herdr = HerdrCli::default();
    let key_count = kind.key_count() as usize;
    let (width, height) = kind.key_image_format().size;
    let reader = deck.get_reader();

    let started = Instant::now();
    let mut slots = vec![Slot::Empty; key_count];
    let mut painted: Vec<Option<KeyVisual>> = vec![None; key_count];
    let mut last_refresh: Option<Instant> = None;
    let mut last_error: Option<String> = None;

    while running.load(Ordering::SeqCst) {
        if last_refresh.is_none_or(|t| t.elapsed() >= REFRESH_INTERVAL) {
            last_refresh = Some(Instant::now());
            match herdr.snapshot().and_then(|json| parse_agents(&json)) {
                Ok(agents) => {
                    slots = layout(&agents, key_count);
                    if last_error.take().is_some() {
                        eprintln!("streamdeck-panel: herdr is reachable again");
                    }
                }
                Err(err) => {
                    // Keep showing the last known state; log only when the error changes
                    // so a stopped herdr server does not flood the journal.
                    let message = format!("{err:#}");
                    if last_error.as_deref() != Some(&message) {
                        eprintln!("streamdeck-panel: {message}");
                        last_error = Some(message);
                    }
                }
            }
        }

        let blink_on = (started.elapsed().as_millis() / BLINK_HALF_PERIOD_MS).is_multiple_of(2);
        let mut changed = false;
        for (key, slot) in slots.iter().enumerate() {
            let next = visual(slot, blink_on);
            if painted[key].as_ref() != Some(&next) {
                let image = render(&next, width as u32, height as u32);
                deck.set_button_image(key as u8, DynamicImage::ImageRgb8(image))?;
                painted[key] = Some(next);
                changed = true;
            }
        }
        if changed {
            deck.flush()?;
        }

        let updates = match reader.read(Some(INPUT_POLL)) {
            Ok(updates) => updates,
            // A signal (e.g. the SIGTERM we handle) interrupts the blocking read with
            // EINTR; retry so the loop can see `running == false` and clean up.
            Err(err) if err.to_string().contains(EINTR_MESSAGE) => continue,
            Err(err) => {
                return Err(err).context("lost the Stream Deck: was it unplugged?");
            }
        };
        for update in updates {
            let DeviceStateUpdate::ButtonDown(key) = update else {
                continue;
            };
            let Some(Slot::Agent(agent)) = slots.get(key as usize) else {
                eprintln!("streamdeck-panel: key {key} pressed (no agent)");
                continue;
            };
            eprintln!(
                "streamdeck-panel: key {key} pressed, focusing {} / {}",
                agent.workspace_id, agent.tab_id
            );
            if let Err(err) = herdr.focus(agent) {
                eprintln!("streamdeck-panel: {err:#}");
            }
            // Focusing clears `done`; refresh now so the key updates immediately.
            last_refresh = None;
        }
    }

    deck.reset()
        .context("failed to clear the Stream Deck on shutdown")?;
    eprintln!("streamdeck-panel: stopped");
    Ok(())
}
