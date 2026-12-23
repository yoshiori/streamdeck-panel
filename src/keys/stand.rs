//! The stand key: shows whether the desk is up or down, lit while stand-coach
//! says I have sat too long. A press does what clicking the eww bar does
//! (`toggle`: a dialog that offers to stand or sit, then moves the desk).
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

use super::{Key, spawn_detached};
use crate::light::Light;
use crate::stand::{StandBar, icon, light, parse_bar};

/// stand-coach's script, relative to $HOME (installed by the dotfiles).
const SCRIPT: &str = ".config/stand-coach/stand-coach.py";
/// The eww bar polls at the same pace.
const INTERVAL: Duration = Duration::from_secs(30);
/// Pace for a while after a press, so the icon soon follows the desk.
const AFTER_PRESS_INTERVAL: Duration = Duration::from_secs(3);
/// Covers the dialog (it closes itself after 60 seconds) and the 10 seconds or
/// so until stand-coach sees the desk moved.
const AFTER_PRESS_WINDOW: Duration = Duration::from_secs(90);
/// stand-coach's commands.
const BAR: &str = "bar";
const TOGGLE: &str = "toggle";

pub struct StandKey {
    script: PathBuf,
    bar: StandBar,
    pressed_at: Option<Instant>,
}

impl StandKey {
    pub fn new() -> anyhow::Result<Self> {
        let home = std::env::var_os("HOME")
            .context("HOME is not set, so stand-coach's script cannot be found")?;
        Ok(Self::with_script(PathBuf::from(home).join(SCRIPT)))
    }

    fn with_script(script: PathBuf) -> Self {
        Self {
            script,
            bar: StandBar::default(),
            pressed_at: None,
        }
    }
}

/// How often to refresh, given the time since the last press.
fn interval_after(press: Option<Duration>) -> Duration {
    match press {
        Some(elapsed) if elapsed < AFTER_PRESS_WINDOW => AFTER_PRESS_INTERVAL,
        _ => INTERVAL,
    }
}

impl Key for StandKey {
    fn name(&self) -> &'static str {
        "stand"
    }

    fn icon(&self) -> &'static str {
        icon(&self.bar)
    }

    fn interval(&self) -> Duration {
        interval_after(self.pressed_at.map(|at| at.elapsed()))
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        let output = Command::new(&self.script)
            .arg(BAR)
            .output()
            .with_context(|| {
                format!(
                    "failed to run {} {BAR}: is stand-coach installed (chezmoi apply)?",
                    self.script.display()
                )
            })?;
        if !output.status.success() {
            bail!(
                "{} {BAR} failed ({}): {}",
                self.script.display(),
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        self.bar = parse_bar(&String::from_utf8_lossy(&output.stdout))?;
        Ok(())
    }

    fn light(&self) -> Light {
        light(&self.bar)
    }

    fn press(&mut self) {
        // toggle shows a zenity dialog and waits for the answer.
        match spawn_detached(Command::new(&self.script).arg(TOGGLE)) {
            Ok(()) => {
                self.pressed_at = Some(Instant::now());
                eprintln!("streamdeck-panel: stand: key pressed, asking stand/sit");
            }
            Err(err) => eprintln!(
                "streamdeck-panel: stand: failed to run {} {TOGGLE}: {err}",
                self.script.display()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon;

    /// Answers `bar` and `toggle` only, so the old `--bar` fails here. Checked in
    /// rather than written by the test: running a just-written file can fail
    /// with ETXTBSY while other tests spawn processes.
    const FAKE_SCRIPT: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake-stand-coach.sh"
    );

    #[test]
    fn reads_the_desk_from_the_bar_command() {
        let mut key = StandKey::with_script(PathBuf::from(FAKE_SCRIPT));
        assert_eq!(key.icon(), icon::SITTING);
        key.refresh().unwrap();
        assert_eq!(key.icon(), icon::STANDING);
        assert_eq!(key.light(), Light::Clear);
    }

    #[test]
    fn a_missing_script_names_the_command_and_the_fix() {
        let mut key = StandKey::with_script(PathBuf::from("/nonexistent/stand-coach.py"));
        let err = format!("{:#}", key.refresh().unwrap_err());
        assert!(err.contains("stand-coach.py bar"), "{err}");
        assert!(err.contains("chezmoi apply"), "{err}");
    }

    #[test]
    fn a_press_polls_faster() {
        let mut key = StandKey::with_script(PathBuf::from(FAKE_SCRIPT));
        assert_eq!(key.interval(), INTERVAL);
        key.press();
        assert_eq!(key.interval(), AFTER_PRESS_INTERVAL);
    }

    #[test]
    fn fast_polling_ends_after_a_while() {
        assert_eq!(interval_after(None), INTERVAL);
        assert_eq!(interval_after(Some(Duration::ZERO)), AFTER_PRESS_INTERVAL);
        assert_eq!(interval_after(Some(AFTER_PRESS_WINDOW)), INTERVAL);
    }
}
