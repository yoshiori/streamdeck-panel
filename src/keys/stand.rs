//! The stand key: shows whether the desk is up or down, lit while stand-coach
//! says I have sat too long. A press moves the desk the other way at once,
//! and a press while it moves stops it.
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

use super::{Key, spawn_detached};
use crate::light::Light;
use crate::stand::{DeskMove, StandBar, desk_move, icon, light, parse_bar};

/// stand-coach's script, relative to $HOME (installed by the dotfiles).
const SCRIPT: &str = ".config/stand-coach/stand-coach.py";
/// The eww bar polls at the same pace.
const INTERVAL: Duration = Duration::from_secs(30);
/// Pace for a while after a press, so the icon soon follows the desk.
const AFTER_PRESS_INTERVAL: Duration = Duration::from_secs(3);
/// Covers the desk's travel and the few seconds until stand-coach sees it.
const AFTER_PRESS_WINDOW: Duration = Duration::from_secs(30);
/// How long a press counts as "stop" after the desk was sent off. The whole way
/// takes about 13 seconds; the rest is for a slow start.
const TRAVEL: Duration = Duration::from_secs(20);
/// How long presses still stop after a stop: one that overtakes the move
/// command on its way to the desk does nothing, so it must be repeatable.
const STOP_REPEAT: Duration = Duration::from_secs(3);
/// stand-coach's status command.
const BAR: &str = "bar";
/// smart-standing-desk's command. stand-coach has none to stop the desk.
const DESK: &str = "desk";
const STOP: &str = "stop";

/// What a press does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Move(DeskMove),
    Stop,
}

pub struct StandKey {
    script: PathBuf,
    bar: StandBar,
    pressed_at: Option<Instant>,
    /// Until when the desk is taken to be moving.
    moving_until: Option<Instant>,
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
            moving_until: None,
        }
    }

    /// Decide what a press does. Stopping comes first and asks nobody, so it
    /// works whatever state stand-coach is in.
    fn next_action(&mut self, now: Instant) -> anyhow::Result<Option<Action>> {
        if let Some(until) = self.moving_until.filter(|until| now < *until) {
            self.moving_until = Some(until.min(now + STOP_REPEAT));
            return Ok(Some(Action::Stop));
        }
        // The last refresh may be 30 seconds old, and the desk may have moved.
        self.refresh()?;
        let action = desk_move(&self.bar).map(Action::Move);
        if action.is_some() {
            self.moving_until = Some(now + TRAVEL);
        }
        Ok(action)
    }

    fn command(&self, action: Action) -> Command {
        match action {
            Action::Move(to) => {
                let mut command = Command::new(&self.script);
                command.arg(to.command());
                command
            }
            Action::Stop => {
                let mut command = Command::new(DESK);
                command.arg(STOP);
                command
            }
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
        let now = Instant::now();
        let action = match self.next_action(now) {
            Ok(Some(action)) => action,
            Ok(None) => {
                eprintln!(
                    "streamdeck-panel: stand: key pressed, but stand-coach does not know where the desk is: not moving it"
                );
                return;
            }
            Err(err) => {
                eprintln!("streamdeck-panel: stand: key pressed, but not moving the desk: {err:#}");
                return;
            }
        };
        self.pressed_at = Some(now);
        let mut command = self.command(action);
        match spawn_detached(&mut command) {
            Ok(()) => eprintln!("streamdeck-panel: stand: key pressed, {action:?}"),
            Err(err) => eprintln!(
                "streamdeck-panel: stand: failed to run {command:?}: {err} (are stand-coach and desk installed and on PATH?)"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon;

    /// Reports a raised desk. Checked in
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

    fn key() -> StandKey {
        StandKey::with_script(PathBuf::from(FAKE_SCRIPT))
    }

    #[test]
    fn a_press_reads_the_desk_again_before_choosing_the_way() {
        // Never refreshed, so its own state still says the desk is down.
        assert_eq!(
            key().next_action(Instant::now()).unwrap(),
            Some(Action::Move(DeskMove::Sit))
        );
    }

    #[test]
    fn pressing_again_while_the_desk_moves_stops_it() {
        let mut key = key();
        let start = Instant::now();
        key.next_action(start).unwrap();
        assert_eq!(
            key.next_action(start + TRAVEL / 2).unwrap(),
            Some(Action::Stop)
        );
    }

    #[test]
    fn a_stop_can_be_repeated_and_then_the_desk_moves_again() {
        let mut key = key();
        let start = Instant::now();
        key.next_action(start).unwrap();
        key.next_action(start).unwrap();
        assert_eq!(
            key.next_action(start + STOP_REPEAT / 2).unwrap(),
            Some(Action::Stop)
        );
        assert_eq!(
            key.next_action(start + STOP_REPEAT * 2).unwrap(),
            Some(Action::Move(DeskMove::Sit))
        );
    }

    #[test]
    fn a_press_after_the_travel_moves_the_desk_back() {
        let mut key = key();
        let start = Instant::now();
        key.next_action(start).unwrap();
        assert_eq!(
            key.next_action(start + TRAVEL).unwrap(),
            Some(Action::Move(DeskMove::Sit))
        );
    }

    #[test]
    fn the_desk_stops_even_when_stand_coach_no_longer_answers() {
        let mut key = key();
        let start = Instant::now();
        key.next_action(start).unwrap();
        key.script = PathBuf::from("/nonexistent/stand-coach.py");
        assert_eq!(key.next_action(start).unwrap(), Some(Action::Stop));
    }

    #[test]
    fn nothing_moves_when_the_desk_cannot_be_read() {
        let mut key = StandKey::with_script(PathBuf::from("/nonexistent/stand-coach.py"));
        let now = Instant::now();
        assert!(key.next_action(now).is_err());
        assert!(key.next_action(now).is_err(), "not taken for a moving desk");
    }

    #[test]
    fn a_press_polls_faster() {
        let mut key = key();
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
