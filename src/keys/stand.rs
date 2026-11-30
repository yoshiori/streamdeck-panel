//! The stand key: lit while stand-coach says I have sat too long. A press does
//! what clicking the eww bar does (`--toggle`: "I stood" / "I sat" dialog).
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, bail};

use super::Key;
use crate::icon;
use crate::light::Light;
use crate::stand::{StandBar, light, parse_bar};

/// stand-coach's script, relative to $HOME (installed by the dotfiles).
const SCRIPT: &str = ".config/stand-coach/stand-coach.py";
/// The eww bar polls at the same pace.
const INTERVAL: Duration = Duration::from_secs(30);

pub struct StandKey {
    script: PathBuf,
    bar: StandBar,
}

impl StandKey {
    pub fn new() -> anyhow::Result<Self> {
        let home = std::env::var_os("HOME")
            .context("HOME is not set, so stand-coach's script cannot be found")?;
        Ok(Self {
            script: PathBuf::from(home).join(SCRIPT),
            bar: StandBar::default(),
        })
    }
}

impl Key for StandKey {
    fn name(&self) -> &'static str {
        "stand"
    }

    fn icon(&self) -> &'static str {
        icon::WALK
    }

    fn interval(&self) -> Duration {
        INTERVAL
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        let output = Command::new(&self.script)
            .arg("--bar")
            .output()
            .with_context(|| {
                format!(
                    "failed to run {} --bar: is stand-coach installed (chezmoi apply)?",
                    self.script.display()
                )
            })?;
        if !output.status.success() {
            bail!(
                "{} --bar failed ({}): {}",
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
        // --toggle shows a zenity dialog and waits for the answer, so it runs
        // detached; a thread reaps it so no zombie is left behind.
        match Command::new(&self.script).arg("--toggle").spawn() {
            Ok(mut child) => {
                eprintln!("streamdeck-panel: stand: key pressed, asking stood/sat");
                std::thread::spawn(move || child.wait());
            }
            Err(err) => eprintln!(
                "streamdeck-panel: stand: failed to run {} --toggle: {err}",
                self.script.display()
            ),
        }
    }
}
