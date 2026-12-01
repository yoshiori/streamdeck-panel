//! A key on the deck: where its state comes from, what it lights up for, and
//! what a press does. `Slot` adds what every key shares: refreshing on its own
//! interval, turning gray when the source fails, and redrawing only on change.
use std::process::Command;
use std::time::{Duration, Instant};

use crate::light::Light;

pub mod agents;
pub mod meeting;
pub mod pulls;
pub mod stand;

/// Start a command a press triggers (a dialog, the browser) without waiting
/// for it, so the deck keeps reading keys. A thread reaps it so no zombie is
/// left behind.
pub fn spawn_detached(command: &mut Command) -> std::io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub trait Key {
    /// Short name for log lines.
    fn name(&self) -> &'static str;
    /// The SVG drawn on the key (one of `crate::icon`'s constants).
    fn icon(&self) -> &'static str;
    /// How often `refresh` runs.
    fn interval(&self) -> Duration;
    /// Fetch the latest state. On error the key keeps its last state (so a
    /// press still has a target) and the slot shows it as unreachable.
    fn refresh(&mut self) -> anyhow::Result<()>;
    /// The light for the last successfully fetched state.
    fn light(&self) -> Light;
    /// Handle a press. Failures are logged, never fatal: the deck keeps running.
    fn press(&mut self);
}

pub struct Slot {
    pub index: u8,
    key: Box<dyn Key>,
    last_refresh: Option<Instant>,
    last_error: Option<String>,
    shown: Option<Light>,
}

impl Slot {
    pub fn new(index: u8, key: Box<dyn Key>) -> Self {
        Self {
            index,
            key,
            last_refresh: None,
            last_error: None,
            shown: None,
        }
    }

    pub fn icon(&self) -> &'static str {
        self.key.icon()
    }

    /// Refresh when due and return the light to draw, or `None` when the key
    /// already shows it.
    pub fn poll(&mut self, now: Instant) -> Option<Light> {
        let due = self
            .last_refresh
            .is_none_or(|t| now.duration_since(t) >= self.key.interval());
        if due {
            self.last_refresh = Some(now);
            self.refresh();
        }
        let next = if self.last_error.is_some() {
            Light::Unreachable
        } else {
            self.key.light()
        };
        (self.shown != Some(next)).then(|| {
            self.shown = Some(next);
            next
        })
    }

    pub fn press(&mut self) {
        self.key.press();
        // The state usually changes right after a press; refresh on the next poll.
        self.last_refresh = None;
    }

    fn refresh(&mut self) {
        match self.key.refresh() {
            Ok(()) => {
                if self.last_error.take().is_some() {
                    eprintln!("streamdeck-panel: {}: reachable again", self.key.name());
                }
            }
            Err(err) => {
                // Log only when the error changes so a source that stays down
                // does not flood the journal.
                let message = format!("{err:#}");
                if self.last_error.as_deref() != Some(&message) {
                    eprintln!("streamdeck-panel: {}: {message}", self.key.name());
                    self.last_error = Some(message);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::*;

    const INTERVAL: Duration = Duration::from_secs(10);

    /// Plays back scripted refresh results; `Ok(light)` becomes the key's light.
    #[derive(Default)]
    struct Script {
        results: VecDeque<Result<Light, String>>,
        refreshes: usize,
        presses: usize,
    }

    struct FakeKey {
        script: Rc<RefCell<Script>>,
        light: Light,
    }

    impl Key for FakeKey {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn icon(&self) -> &'static str {
            "<svg/>"
        }
        fn interval(&self) -> Duration {
            INTERVAL
        }
        fn refresh(&mut self) -> anyhow::Result<()> {
            let mut script = self.script.borrow_mut();
            script.refreshes += 1;
            match script.results.pop_front().expect("unscripted refresh") {
                Ok(light) => {
                    self.light = light;
                    Ok(())
                }
                Err(message) => Err(anyhow::anyhow!(message)),
            }
        }
        fn light(&self) -> Light {
            self.light
        }
        fn press(&mut self) {
            self.script.borrow_mut().presses += 1;
        }
    }

    fn slot(
        results: impl IntoIterator<Item = Result<Light, String>>,
    ) -> (Slot, Rc<RefCell<Script>>) {
        let script = Rc::new(RefCell::new(Script {
            results: results.into_iter().collect(),
            ..Script::default()
        }));
        let key = FakeKey {
            script: Rc::clone(&script),
            light: Light::Clear,
        };
        (Slot::new(0, Box::new(key)), script)
    }

    #[test]
    fn first_poll_refreshes_and_draws() {
        let (mut slot, script) = slot([Ok(Light::Attention)]);
        assert_eq!(slot.poll(Instant::now()), Some(Light::Attention));
        assert_eq!(script.borrow().refreshes, 1);
    }

    #[test]
    fn refreshes_only_once_per_interval() {
        let (mut slot, script) = slot([Ok(Light::Clear), Ok(Light::Clear)]);
        let start = Instant::now();
        slot.poll(start);
        slot.poll(start + INTERVAL / 2);
        assert_eq!(script.borrow().refreshes, 1);
        slot.poll(start + INTERVAL);
        assert_eq!(script.borrow().refreshes, 2);
    }

    #[test]
    fn redraws_only_when_the_light_changes() {
        let (mut slot, _) = slot([Ok(Light::Clear), Ok(Light::Clear), Ok(Light::Attention)]);
        let start = Instant::now();
        assert_eq!(slot.poll(start), Some(Light::Clear));
        assert_eq!(slot.poll(start + INTERVAL), None);
        assert_eq!(slot.poll(start + INTERVAL * 2), Some(Light::Attention));
    }

    #[test]
    fn failing_source_turns_gray_until_it_answers_again() {
        let (mut slot, _) = slot([
            Ok(Light::Attention),
            Err("down".into()),
            Ok(Light::Attention),
        ]);
        let start = Instant::now();
        assert_eq!(slot.poll(start), Some(Light::Attention));
        assert_eq!(slot.poll(start + INTERVAL), Some(Light::Unreachable));
        assert_eq!(slot.poll(start + INTERVAL * 2), Some(Light::Attention));
    }

    #[test]
    fn press_forwards_and_refreshes_on_the_next_poll() {
        let (mut slot, script) = slot([Ok(Light::Clear), Ok(Light::Clear)]);
        let start = Instant::now();
        slot.poll(start);
        slot.press();
        slot.poll(start + Duration::from_millis(1));
        let script = script.borrow();
        assert_eq!(script.presses, 1);
        assert_eq!(script.refreshes, 2);
    }
}
