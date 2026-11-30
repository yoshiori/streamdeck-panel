//! The reply key: lit while a herdr agent waits for the user. A press raises
//! the herdr window in i3 and jumps to the waiting agent's pane; further
//! presses cycle through the waiting agents.
use std::time::Duration;

use super::Key;
use crate::herdr::HerdrCli;
use crate::i3::focus_window_by_class;
use crate::icon;
use crate::light::Light;
use crate::notifier::{light, next_target, waiting};
use crate::snapshot::{Agent, parse_agents};

/// X11 class of the terminal window herdr runs in.
const HERDR_WINDOW_CLASS: &str = "com.mitchellh.ghostty";
const INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct AgentsKey {
    herdr: HerdrCli,
    agents: Vec<Agent>,
    last_focused: Option<String>,
}

impl Key for AgentsKey {
    fn name(&self) -> &'static str {
        "herdr"
    }

    fn icon(&self) -> &'static str {
        icon::ROBOT
    }

    fn interval(&self) -> Duration {
        INTERVAL
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        self.agents = parse_agents(&self.herdr.snapshot()?)?;
        Ok(())
    }

    fn light(&self) -> Light {
        light(&self.agents)
    }

    fn press(&mut self) {
        if let Err(err) = focus_window_by_class(HERDR_WINDOW_CLASS) {
            eprintln!("streamdeck-panel: herdr: {err:#}");
        }
        let Some(target) = next_target(&waiting(&self.agents), self.last_focused.as_deref()) else {
            eprintln!("streamdeck-panel: herdr: key pressed, no agent is waiting");
            return;
        };
        eprintln!(
            "streamdeck-panel: herdr: key pressed, focusing {}",
            target.pane_id
        );
        match self.herdr.focus_agent(&target.pane_id) {
            Ok(()) => self.last_focused = Some(target.pane_id.clone()),
            Err(err) => eprintln!("streamdeck-panel: herdr: {err:#}"),
        }
    }
}
