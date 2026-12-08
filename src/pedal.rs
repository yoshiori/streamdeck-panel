//! Read pedal-challenge's status file (`$XDG_RUNTIME_DIR/pedal-challenge/status.json`,
//! rewritten every second while a challenge runs) and draw what the pedal key
//! shows: the bike icon on a background for the phase, with the challenge's
//! progress as a bar along the bottom edge.
use anyhow::Context;
use image::{Rgb, RgbImage};
use serde::Deserialize;

use crate::icon::{self, Shadow, render_icon};
use crate::light::{ATTENTION_COLOR, ICON_COLOR, NEON_ICON_SHADOW};

/// A status file this old is left over from a challenge that died, so the key
/// treats it as no challenge at all.
pub const STALE_AFTER_SECS: f64 = 5.0;
/// The bar moves in this many steps, so the key is redrawn at most this often
/// over a challenge rather than every second.
pub const BAR_STEPS: u32 = 20;
/// The bar is this share of the key's height.
const BAR_HEIGHT_DIVISOR: u32 = 12;
/// The unfilled part of the bar keeps this share of the background's brightness.
const BAR_TRACK_BRIGHTNESS: f32 = 0.5;

/// Waiting for the pedalling to start (the sensor takes a while to connect).
const WAITING_COLOR: Rgb<u8> = Rgb([90, 90, 90]);
/// GitHub's success green: pedalling above the line.
const RUNNING_COLOR: Rgb<u8> = Rgb([26, 127, 55]);
/// Same red as the blocked agent key: the screen is covered.
const COVER_COLOR: Rgb<u8> = Rgb([255, 85, 85]);
/// The neon green of the first key design, kept for the one moment worth celebrating.
const DONE_COLOR: Rgb<u8> = Rgb([57, 255, 20]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Waiting,
    Running,
    Countdown,
    Cover,
    Done,
}

/// The fields of the status file this key needs; the rest is ignored.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PedalStatus {
    pub phase: Phase,
    /// Share of the challenge done, 0.0..=1.0.
    #[serde(default)]
    pub progress: f64,
    /// Unix time (seconds) the file was written.
    pub updated: f64,
}

/// What the key shows while a challenge runs. No challenge shows the plain icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub phase: Phase,
    /// How much of the bar is filled, 0..=BAR_STEPS.
    pub step: u32,
}

pub fn parse_status(json: &str) -> anyhow::Result<PedalStatus> {
    serde_json::from_str(json).context("pedal-challenge wrote an unexpected status.json")
}

/// The challenge to show at `now` (Unix seconds), or `None` when there is none:
/// no status file, or one not rewritten for `STALE_AFTER_SECS`.
pub fn shown(status: Option<&PedalStatus>, now: f64) -> Option<Shown> {
    let status = status.filter(|s| now - s.updated < STALE_AFTER_SECS)?;
    Some(Shown {
        phase: status.phase,
        step: bar_step(status.progress),
    })
}

pub fn bar_step(progress: f64) -> u32 {
    if progress.is_nan() {
        return 0;
    }
    // The cast saturates, and the clamp keeps an overshooting progress on the last step.
    ((progress * f64::from(BAR_STEPS)).floor() as u32).min(BAR_STEPS)
}

/// Names the picture, so the key is redrawn only when the phase or the bar changes.
pub fn picture_id(shown: Shown) -> String {
    format!("pedal {:?} {}/{BAR_STEPS}", shown.phase, shown.step)
}

fn background(phase: Phase) -> (Rgb<u8>, Option<Shadow>) {
    match phase {
        Phase::Waiting => (WAITING_COLOR, None),
        Phase::Running => (RUNNING_COLOR, None),
        Phase::Countdown => (ATTENTION_COLOR, Some(NEON_ICON_SHADOW)),
        Phase::Cover => (COVER_COLOR, Some(NEON_ICON_SHADOW)),
        Phase::Done => (DONE_COLOR, Some(NEON_ICON_SHADOW)),
    }
}

pub fn render(shown: Shown, size: u32) -> anyhow::Result<RgbImage> {
    let (color, shadow) = background(shown.phase);
    let mut image = render_icon(icon::BIKE, size, size, color, ICON_COLOR, shadow)?;
    draw_bar(&mut image, color, shown.step);
    Ok(image)
}

fn draw_bar(image: &mut RgbImage, background: Rgb<u8>, step: u32) {
    let (width, height) = image.dimensions();
    let top = height - height / BAR_HEIGHT_DIVISOR;
    let filled = width * step.min(BAR_STEPS) / BAR_STEPS;
    let track = Rgb(background
        .0
        .map(|c| (f32::from(c) * BAR_TRACK_BRIGHTNESS).round() as u8));
    for y in top..height {
        for x in 0..width {
            let color = if x < filled { ICON_COLOR } else { track };
            image.put_pixel(x, y, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from the contract agreed with pedal-challenge (the script
    /// did not exist yet when this key was written).
    const RUNNING: &str = r#"{"phase":"running","progress":0.42,"cadence":78,"line":65,"countdown":7,"hold":2,"result":null,"updated":1796700000}"#;
    const UPDATED: f64 = 1_796_700_000.0;
    const SIZE: u32 = 72;

    fn status(phase: Phase, progress: f64) -> PedalStatus {
        PedalStatus {
            phase,
            progress,
            updated: UPDATED,
        }
    }

    #[test]
    fn parses_the_fields_it_needs_and_ignores_the_rest() {
        assert_eq!(parse_status(RUNNING).unwrap(), status(Phase::Running, 0.42));
    }

    #[test]
    fn parses_every_phase() {
        for (name, phase) in [
            ("waiting", Phase::Waiting),
            ("running", Phase::Running),
            ("countdown", Phase::Countdown),
            ("cover", Phase::Cover),
            ("done", Phase::Done),
        ] {
            let json = format!(r#"{{"phase":"{name}","updated":1796700000.5}}"#);
            assert_eq!(parse_status(&json).unwrap().phase, phase, "{name}");
        }
    }

    #[test]
    fn missing_progress_is_zero() {
        let parsed = parse_status(r#"{"phase":"waiting","updated":1796700000}"#).unwrap();
        assert_eq!(parsed.progress, 0.0);
    }

    #[test]
    fn broken_or_unknown_status_is_an_error() {
        for json in [
            "{",
            r#"{"phase":"sprinting","updated":1}"#,
            r#"{"phase":"running"}"#,
        ] {
            let err = parse_status(json).unwrap_err();
            assert!(format!("{err:#}").contains("pedal-challenge"), "{err:#}");
        }
    }

    #[test]
    fn no_status_file_shows_nothing() {
        assert_eq!(shown(None, UPDATED), None);
    }

    #[test]
    fn a_fresh_status_is_shown() {
        let running = status(Phase::Running, 0.5);
        let expected = Some(Shown {
            phase: Phase::Running,
            step: BAR_STEPS / 2,
        });
        assert_eq!(shown(Some(&running), UPDATED), expected);
        assert_eq!(shown(Some(&running), UPDATED + 4.9), expected);
    }

    #[test]
    fn a_stale_status_shows_nothing() {
        let running = status(Phase::Running, 0.5);
        assert_eq!(shown(Some(&running), UPDATED + STALE_AFTER_SECS), None);
        assert_eq!(shown(Some(&running), UPDATED + 60.0), None);
    }

    #[test]
    fn a_status_from_the_future_is_fresh() {
        let running = status(Phase::Running, 0.0);
        assert!(shown(Some(&running), UPDATED - 2.0).is_some());
    }

    #[test]
    fn the_bar_moves_in_steps_and_stays_in_range() {
        assert_eq!(bar_step(0.0), 0);
        assert_eq!(bar_step(0.049), 0);
        assert_eq!(bar_step(0.05), 1);
        assert_eq!(bar_step(0.42), 8);
        assert_eq!(bar_step(1.0), BAR_STEPS);
        assert_eq!(bar_step(1.5), BAR_STEPS);
        assert_eq!(bar_step(-0.3), 0);
        assert_eq!(bar_step(f64::NAN), 0);
    }

    #[test]
    fn the_picture_changes_with_the_phase_or_the_bar_only() {
        let a = Shown {
            phase: Phase::Running,
            step: 3,
        };
        let same = Shown { ..a };
        let next_step = Shown { step: 4, ..a };
        let countdown = Shown {
            phase: Phase::Countdown,
            ..a
        };
        assert_eq!(picture_id(a), picture_id(same));
        assert_ne!(picture_id(a), picture_id(next_step));
        assert_ne!(picture_id(a), picture_id(countdown));
    }

    #[test]
    fn every_phase_has_its_own_background() {
        let phases = [
            Phase::Waiting,
            Phase::Running,
            Phase::Countdown,
            Phase::Cover,
            Phase::Done,
        ];
        let colors: Vec<Rgb<u8>> = phases.iter().map(|p| background(*p).0).collect();
        for (i, color) in colors.iter().enumerate() {
            assert_eq!(colors.iter().filter(|c| *c == color).count(), 1, "{i}");
        }
        assert_eq!(background(Phase::Countdown).0, ATTENTION_COLOR);
    }

    fn rendered(phase: Phase, step: u32) -> RgbImage {
        render(Shown { phase, step }, SIZE).unwrap()
    }

    fn bar_row() -> u32 {
        SIZE - 1
    }

    #[test]
    fn draws_the_bike_on_the_phase_background() {
        let image = rendered(Phase::Running, 0);
        assert_eq!(image.dimensions(), (SIZE, SIZE));
        assert_eq!(*image.get_pixel(0, 0), RUNNING_COLOR);
        assert!(image.pixels().filter(|p| **p == ICON_COLOR).count() > 100);
    }

    #[test]
    fn the_bar_fills_from_the_left_by_step() {
        let half = rendered(Phase::Running, BAR_STEPS / 2);
        assert_eq!(*half.get_pixel(0, bar_row()), ICON_COLOR);
        assert_eq!(*half.get_pixel(SIZE / 2 - 1, bar_row()), ICON_COLOR);
        assert_ne!(*half.get_pixel(SIZE / 2, bar_row()), ICON_COLOR);
        assert_ne!(*half.get_pixel(SIZE - 1, bar_row()), RUNNING_COLOR);

        let empty = rendered(Phase::Running, 0);
        assert_ne!(*empty.get_pixel(0, bar_row()), ICON_COLOR);
        let full = rendered(Phase::Running, BAR_STEPS);
        assert_eq!(*full.get_pixel(SIZE - 1, bar_row()), ICON_COLOR);
    }

    #[test]
    fn the_bar_sits_at_the_bottom_edge_only() {
        let full = rendered(Phase::Running, BAR_STEPS);
        let above_bar = SIZE - SIZE / BAR_HEIGHT_DIVISOR - 1;
        assert_eq!(*full.get_pixel(0, above_bar), RUNNING_COLOR);
        assert_eq!(
            *full.get_pixel(0, SIZE - SIZE / BAR_HEIGHT_DIVISOR),
            ICON_COLOR
        );
    }
}
