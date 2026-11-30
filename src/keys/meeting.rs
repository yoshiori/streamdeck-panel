//! The meeting key: lit from ten minutes before the next meeting. A press
//! opens that meeting's Meet link in the browser.
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, bail};

use super::Key;
use crate::icon;
use crate::light::Light;
use crate::meeting::{NextMeeting, light, link, parse_next_meeting};

/// The eww bar's next-meeting script, relative to $HOME (installed by the dotfiles).
const SCRIPT: &str = ".config/eww/scripts/next-meeting.py";
/// The eww bar polls at the same pace; the countdown is in whole minutes.
const INTERVAL: Duration = Duration::from_secs(60);

pub struct MeetingKey {
    script: PathBuf,
    meeting: NextMeeting,
}

impl MeetingKey {
    pub fn new() -> anyhow::Result<Self> {
        let home = std::env::var_os("HOME")
            .context("HOME is not set, so the next-meeting script cannot be found")?;
        Ok(Self {
            script: PathBuf::from(home).join(SCRIPT),
            meeting: NextMeeting::default(),
        })
    }
}

impl Key for MeetingKey {
    fn name(&self) -> &'static str {
        "meeting"
    }

    fn icon(&self) -> &'static str {
        icon::CALENDAR
    }

    fn interval(&self) -> Duration {
        INTERVAL
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        let output = Command::new(&self.script).output().with_context(|| {
            format!(
                "failed to run {}: is the eww config installed (chezmoi apply)?",
                self.script.display()
            )
        })?;
        if !output.status.success() {
            bail!(
                "{} failed ({}): {}",
                self.script.display(),
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        self.meeting = parse_next_meeting(&String::from_utf8_lossy(&output.stdout))?;
        Ok(())
    }

    fn light(&self) -> Light {
        light(&self.meeting)
    }

    fn press(&mut self) {
        let Some(url) = link(&self.meeting) else {
            eprintln!("streamdeck-panel: meeting: key pressed, no meeting link to open");
            return;
        };
        // xdg-open hands the URL to the browser and may wait on it, so it runs
        // detached; a thread reaps it so no zombie is left behind.
        match Command::new("xdg-open").arg(url).spawn() {
            Ok(mut child) => {
                eprintln!("streamdeck-panel: meeting: key pressed, opening the meeting link");
                std::thread::spawn(move || child.wait());
            }
            Err(err) => eprintln!("streamdeck-panel: meeting: failed to run xdg-open: {err}"),
        }
    }
}
