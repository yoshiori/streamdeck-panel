//! One Stream Deck key with an agent icon: black when no herdr agent is waiting,
//! orange while one waits for you (blocked or unseen done), gray when herdr cannot be reached.
//! Pressing it raises the herdr window in i3 and jumps to the waiting agent's pane;
//! further presses cycle through the waiting agents.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context;
use elgato_streamdeck::{DeviceStateUpdate, StreamDeck, list_devices, new_hidapi};
use image::{DynamicImage, Rgb};

use streamdeck_panel::herdr::HerdrCli;
use streamdeck_panel::i3::focus_window_by_class;
use streamdeck_panel::icon::{Shadow, render_icon};
use streamdeck_panel::notifier::{Light, light, next_target, waiting};
use streamdeck_panel::snapshot::{Agent, parse_agents};

/// Top-left key.
const NOTIFY_KEY: u8 = 0;
/// X11 class of the terminal window herdr runs in.
const HERDR_WINDOW_CLASS: &str = "com.mitchellh.ghostty";
/// Black while nothing needs attention, so only the waiting state draws the eye.
const CLEAR_COLOR: Rgb<u8> = Rgb([0, 0, 0]);
/// Neon background with a white icon, for a cyberpunk look.
const WAITING_COLOR: Rgb<u8> = Rgb([255, 106, 0]);
const NEON_ICON_COLOR: Rgb<u8> = Rgb([255, 255, 255]);
/// Keeps the white icon readable on the bright neon backgrounds.
const NEON_ICON_SHADOW: Shadow = Shadow {
    color: Rgb([0, 0, 0]),
    opacity: 0.45,
    offset: 2.0,
};
const UNREACHABLE_COLOR: Rgb<u8> = Rgb([43, 43, 43]);
const UNREACHABLE_ICON_COLOR: Rgb<u8> = Rgb([110, 110, 110]);
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);
/// Upper bound on how long a key press waits before it is handled.
const INPUT_POLL: Duration = Duration::from_millis(50);
const BRIGHTNESS: u8 = 60;
/// hidapi reports EINTR only as text, so it is recognised by its strerror message.
const EINTR_MESSAGE: &str = "Interrupted system call";

fn main() -> anyhow::Result<()> {
    // Stop the loop on SIGINT/SIGTERM so the key is cleared instead of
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
    let (width, height) = kind.key_image_format().size;
    let key_image = |light| {
        let (background, foreground, shadow) = match light {
            Light::Clear => (CLEAR_COLOR, NEON_ICON_COLOR, None),
            Light::Waiting => (WAITING_COLOR, NEON_ICON_COLOR, Some(NEON_ICON_SHADOW)),
            Light::Unreachable => (UNREACHABLE_COLOR, UNREACHABLE_ICON_COLOR, None),
        };
        render_icon(width as u32, height as u32, background, foreground, shadow)
            .map(DynamicImage::ImageRgb8)
    };
    let reader = deck.get_reader();

    let mut agents: Vec<Agent> = Vec::new();
    let mut shown: Option<Light> = None;
    let mut last_focused: Option<String> = None;
    let mut last_refresh: Option<Instant> = None;
    let mut last_error: Option<String> = None;

    while running.load(Ordering::SeqCst) {
        if last_refresh.is_none_or(|t| t.elapsed() >= REFRESH_INTERVAL) {
            last_refresh = Some(Instant::now());
            match herdr.snapshot().and_then(|json| parse_agents(&json)) {
                Ok(fresh) => {
                    agents = fresh;
                    if last_error.take().is_some() {
                        eprintln!("streamdeck-panel: herdr is reachable again");
                    }
                }
                Err(err) => {
                    // The key turns gray; keep the last agents so a press still
                    // has a target. Log only when the error changes so a stopped
                    // herdr server does not flood the journal.
                    let message = format!("{err:#}");
                    if last_error.as_deref() != Some(&message) {
                        eprintln!("streamdeck-panel: {message}");
                        last_error = Some(message);
                    }
                }
            }
        }

        let next = light(&agents, last_error.is_none());
        if shown != Some(next) {
            deck.set_button_image(NOTIFY_KEY, key_image(next)?)?;
            deck.flush()?;
            shown = Some(next);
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
        let pressed = updates
            .iter()
            .any(|u| matches!(u, DeviceStateUpdate::ButtonDown(key) if *key == NOTIFY_KEY));
        if pressed {
            jump_to_waiting(&herdr, &agents, &mut last_focused);
            // The status may change right after focusing; refresh now.
            last_refresh = None;
        }
    }

    deck.reset()
        .context("failed to clear the Stream Deck on shutdown")?;
    eprintln!("streamdeck-panel: stopped");
    Ok(())
}

/// Raise the herdr window, then move to the next waiting agent (if any).
fn jump_to_waiting(herdr: &HerdrCli, agents: &[Agent], last_focused: &mut Option<String>) {
    if let Err(err) = focus_window_by_class(HERDR_WINDOW_CLASS) {
        eprintln!("streamdeck-panel: {err:#}");
    }
    let Some(target) = next_target(&waiting(agents), last_focused.as_deref()) else {
        eprintln!("streamdeck-panel: key pressed, no agent is waiting");
        return;
    };
    eprintln!("streamdeck-panel: key pressed, focusing {}", target.pane_id);
    match herdr.focus_agent(&target.pane_id) {
        Ok(()) => *last_focused = Some(target.pane_id.clone()),
        Err(err) => eprintln!("streamdeck-panel: {err:#}"),
    }
}
