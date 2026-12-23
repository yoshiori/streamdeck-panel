//! Drive the Stream Deck keys. Each key shows an icon whose background tells
//! its state: black when nothing needs you, orange when something does, gray
//! when its data source cannot be reached.
//!
//! - key 0 (top-left): a herdr agent waits for you, in herdr's colors (red = blocked,
//!   teal = done); a press jumps to it.
//! - key 1: whether the desk is up or down, lit when stand-coach says you have sat
//!   too long; a press moves the desk the other way, or stops it while it moves.
//! - key 2: the next meeting starts within ten minutes; a press opens its Meet link.
//! - key 3: someone asks for my review on a PR; a press opens it and focuses its window, then the next one.
//! - key 5 (second row, left): the cover of what is playing (dimmed while paused); a press toggles play/pause.
//! - key 6 (below the stand key): a pedal challenge; a press starts one, a 2-second
//!   hold gives it up, and the key shows its phase as a color with progress along the bottom.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context;
use elgato_streamdeck::{DeviceStateUpdate, StreamDeck, list_devices, new_hidapi};
use image::{DynamicImage, Rgb};

use streamdeck_panel::hold::HoldTracker;
use streamdeck_panel::icon::render_icon;
use streamdeck_panel::keys::agents::AgentsKey;
use streamdeck_panel::keys::meeting::MeetingKey;
use streamdeck_panel::keys::nowplaying::NowPlayingKey;
use streamdeck_panel::keys::pedal::PedalKey;
use streamdeck_panel::keys::pulls::PullsKey;
use streamdeck_panel::keys::stand::StandKey;
use streamdeck_panel::keys::{Face, Key, Slot};
use streamdeck_panel::light::{ATTENTION_COLOR, ICON_COLOR, Light, NEON_ICON_SHADOW};

const AGENTS_KEY: u8 = 0;
const STAND_KEY: u8 = 1;
const MEETING_KEY: u8 = 2;
const PULLS_KEY: u8 = 3;
const NOWPLAYING_KEY: u8 = 5;
const PEDAL_KEY: u8 = 6;
/// Black while nothing needs attention, so only the attention state draws the eye.
const CLEAR_COLOR: Rgb<u8> = Rgb([0, 0, 0]);
/// herdr's dracula theme status colors (`red` for blocked, `teal` for done,
/// from herdr's `Palette::dracula`), so the agent key matches the sidebar.
/// Copied by hand: herdr does not expose its palette, so a theme change in
/// herdr needs a change here.
const AGENT_BLOCKED_COLOR: Rgb<u8> = Rgb([255, 85, 85]);
const AGENT_DONE_COLOR: Rgb<u8> = Rgb([139, 233, 253]);
/// White is hard to read on the pale teal, so the icon takes dracula's
/// background color there instead.
const AGENT_DONE_ICON_COLOR: Rgb<u8> = Rgb([40, 42, 54]);
/// GitHub's yellow for a pending review (Primer's attention color), so the PR
/// key stands apart from the orange keys.
const REVIEW_REQUESTED_COLOR: Rgb<u8> = Rgb([210, 153, 34]);
const UNREACHABLE_COLOR: Rgb<u8> = Rgb([43, 43, 43]);
const UNREACHABLE_ICON_COLOR: Rgb<u8> = Rgb([110, 110, 110]);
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

    let (width, height) = kind.key_image_format().size;
    let key_image = |svg: &str, light| {
        let (background, foreground, shadow) = match light {
            Light::Clear => (CLEAR_COLOR, ICON_COLOR, None),
            Light::Attention => (ATTENTION_COLOR, ICON_COLOR, Some(NEON_ICON_SHADOW)),
            Light::AgentBlocked => (AGENT_BLOCKED_COLOR, ICON_COLOR, Some(NEON_ICON_SHADOW)),
            Light::AgentDone => (AGENT_DONE_COLOR, AGENT_DONE_ICON_COLOR, None),
            Light::ReviewRequested => (REVIEW_REQUESTED_COLOR, ICON_COLOR, Some(NEON_ICON_SHADOW)),
            Light::Unreachable => (UNREACHABLE_COLOR, UNREACHABLE_ICON_COLOR, None),
        };
        render_icon(
            svg,
            width as u32,
            height as u32,
            background,
            foreground,
            shadow,
        )
        .map(DynamicImage::ImageRgb8)
    };
    let mut slots = vec![
        Slot::new(AGENTS_KEY, Box::new(AgentsKey::default()) as Box<dyn Key>),
        Slot::new(STAND_KEY, Box::new(StandKey::new()?)),
        Slot::new(MEETING_KEY, Box::new(MeetingKey::new()?)),
        Slot::new(PULLS_KEY, Box::new(PullsKey::default())),
        Slot::new(NOWPLAYING_KEY, Box::new(NowPlayingKey::new(width as u32))),
        Slot::new(PEDAL_KEY, Box::new(PedalKey::new(width as u32)?)),
    ];
    let reader = deck.get_reader();
    let mut holds = HoldTracker::default();

    while running.load(Ordering::SeqCst) {
        let now = Instant::now();
        let mut changed = false;
        for slot in &mut slots {
            if let Some(face) = slot.poll(now) {
                let image = match face {
                    Face::Icon(svg, light) => key_image(svg, light)?,
                    Face::Picture(picture) => DynamicImage::ImageRgb8((*picture.image).clone()),
                };
                deck.set_button_image(slot.index, image)?;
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
        let now = Instant::now();
        for update in updates {
            match update {
                DeviceStateUpdate::ButtonDown(key) => {
                    holds.down(key, now);
                    if let Some(slot) = slots.iter_mut().find(|s| s.index == key) {
                        slot.press();
                    }
                }
                DeviceStateUpdate::ButtonUp(key) => holds.up(key),
                _ => {}
            }
        }
        for key in holds.long_presses(now) {
            if let Some(slot) = slots.iter_mut().find(|s| s.index == key) {
                slot.long_press();
            }
        }
    }

    deck.reset()
        .context("failed to clear the Stream Deck on shutdown")?;
    eprintln!("streamdeck-panel: stopped");
    Ok(())
}
