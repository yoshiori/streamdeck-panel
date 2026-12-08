//! The pedal key: starts a pedal challenge (pedal-challenge, my own desk-bike
//! coach from my dotfiles) and shows how it goes. A press starts one when none
//! runs; a long press gives up the running one.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;

use super::{Key, Picture, spawn_detached};
use crate::icon;
use crate::light::Light;
use crate::pedal::{PedalStatus, Shown, parse_status, picture_id, render, shown};

/// pedal-challenge's script, relative to $HOME (installed by the dotfiles).
const SCRIPT: &str = ".config/pedal-challenge/pedal-challenge.py";
/// The status file, relative to $XDG_RUNTIME_DIR.
const STATUS_FILE: &str = "pedal-challenge/status.json";
/// pedal-challenge rewrites its status every second.
const INTERVAL: Duration = Duration::from_secs(1);
/// `--source` names this key in pedal-challenge's event log.
const START_ARGS: &[&str] = &["--start", "--source", "streamdeck"];
const GIVE_UP_ARGS: &[&str] = &["--give-up"];

pub struct PedalKey {
    script: PathBuf,
    status_file: PathBuf,
    /// Side of a key in pixels.
    size: u32,
    shown: Option<Shown>,
    picture: Option<Picture>,
}

impl PedalKey {
    pub fn new(size: u32) -> anyhow::Result<Self> {
        let home = std::env::var_os("HOME")
            .context("HOME is not set, so pedal-challenge's script cannot be found")?;
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").context(
            "XDG_RUNTIME_DIR is not set, so pedal-challenge's status file cannot be found: run inside a user session",
        )?;
        Ok(Self::with_paths(
            PathBuf::from(home).join(SCRIPT),
            PathBuf::from(runtime).join(STATUS_FILE),
            size,
        ))
    }

    fn with_paths(script: PathBuf, status_file: PathBuf, size: u32) -> Self {
        Self {
            script,
            status_file,
            size,
            shown: None,
            picture: None,
        }
    }

    fn update(&mut self, status: Option<&PedalStatus>, now: f64) -> anyhow::Result<()> {
        let next = shown(status, now);
        if next != self.shown {
            // Rendering only on change keeps the 1-second refresh cheap.
            self.picture = match next {
                Some(next) => Some(Picture {
                    id: picture_id(next),
                    image: Arc::new(render(next, self.size)?),
                }),
                None => None,
            };
            self.shown = next;
        }
        Ok(())
    }

    fn run_script(&self, args: &[&str]) {
        let arg = args.join(" ");
        match spawn_detached(Command::new(&self.script).args(args)) {
            Ok(()) => eprintln!("streamdeck-panel: pedal: ran {arg}"),
            Err(err) => eprintln!(
                "streamdeck-panel: pedal: failed to run {} {arg}: {err} (is pedal-challenge installed (chezmoi apply)?)",
                self.script.display()
            ),
        }
    }
}

/// The status file's contents, or `None` when no challenge runs (the script
/// deletes the file when one ends).
fn read_status(path: &Path) -> anyhow::Result<Option<PedalStatus>> {
    match std::fs::read_to_string(path) {
        Ok(json) => parse_status(&json).map(Some),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err)
            .with_context(|| format!("failed to read pedal-challenge status {}", path.display())),
    }
}

/// The script argument a press runs: start a challenge only when none runs.
fn press_args(shown: Option<Shown>) -> Option<&'static [&'static str]> {
    shown.is_none().then_some(START_ARGS)
}

fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl Key for PedalKey {
    fn name(&self) -> &'static str {
        "pedal"
    }

    fn icon(&self) -> &'static str {
        icon::BIKE
    }

    fn interval(&self) -> Duration {
        INTERVAL
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        let status = read_status(&self.status_file)?;
        self.update(status.as_ref(), unix_now())
    }

    fn light(&self) -> Light {
        Light::Clear
    }

    fn picture(&self) -> Option<Picture> {
        self.picture.clone()
    }

    fn press(&mut self) {
        if let Some(args) = press_args(self.shown) {
            self.run_script(args);
        }
    }

    fn long_press(&mut self) {
        self.run_script(GIVE_UP_ARGS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pedal::Phase;

    const UPDATED: f64 = 1_796_700_000.0;
    const SIZE: u32 = 72;

    fn key() -> PedalKey {
        PedalKey::with_paths(
            PathBuf::from("/nonexistent/pedal-challenge.py"),
            PathBuf::from("/nonexistent/status.json"),
            SIZE,
        )
    }

    fn status(phase: Phase, progress: f64) -> PedalStatus {
        PedalStatus {
            phase,
            progress,
            updated: UPDATED,
        }
    }

    #[test]
    fn idle_shows_the_plain_icon() {
        let mut key = key();
        key.update(None, UPDATED).unwrap();
        assert!(key.picture().is_none());
        assert_eq!(key.light(), Light::Clear);
    }

    #[test]
    fn a_running_challenge_draws_a_picture_until_it_goes_stale() {
        let mut key = key();
        key.update(Some(&status(Phase::Running, 0.5)), UPDATED)
            .unwrap();
        let picture = key.picture().expect("a running challenge draws a picture");
        assert_eq!(picture.image.dimensions(), (SIZE, SIZE));

        key.update(Some(&status(Phase::Running, 0.5)), UPDATED + 60.0)
            .unwrap();
        assert!(key.picture().is_none());
    }

    #[test]
    fn the_picture_follows_the_phase() {
        let mut key = key();
        key.update(Some(&status(Phase::Running, 0.5)), UPDATED)
            .unwrap();
        let running = key.picture().unwrap();
        key.update(Some(&status(Phase::Countdown, 0.5)), UPDATED)
            .unwrap();
        assert_ne!(key.picture().unwrap(), running);
    }

    #[test]
    fn a_press_starts_only_when_idle() {
        assert_eq!(press_args(None), Some(START_ARGS));
        let running = Shown {
            phase: Phase::Running,
            step: 0,
        };
        assert_eq!(press_args(Some(running)), None);
    }

    fn temp_file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "streamdeck-panel-pedal-{}-{name}",
            std::process::id()
        ))
    }

    #[test]
    fn a_missing_status_file_means_no_challenge() {
        assert_eq!(read_status(&temp_file("missing")).unwrap(), None);
    }

    #[test]
    fn reads_the_status_file() {
        let path = temp_file("status.json");
        std::fs::write(
            &path,
            r#"{"phase":"cover","progress":0.1,"updated":1796700000}"#,
        )
        .unwrap();
        let read = read_status(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read.unwrap(), Some(status(Phase::Cover, 0.1)));
    }

    #[test]
    fn a_broken_status_file_is_an_error() {
        let path = temp_file("broken.json");
        std::fs::write(&path, "{").unwrap();
        let read = read_status(&path);
        std::fs::remove_file(&path).unwrap();
        let err = read.unwrap_err();
        assert!(format!("{err:#}").contains("pedal-challenge"), "{err:#}");
    }
}
