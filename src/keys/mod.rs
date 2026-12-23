//! A key on the deck: where its state comes from, what it lights up for, and
//! what a press does. `Slot` adds what every key shares: refreshing on its own
//! interval, turning gray when the source fails, and redrawing only on change.
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::RgbImage;

use crate::light::Light;

pub mod agents;
pub mod meeting;
pub mod nowplaying;
pub mod pedal;
pub mod pulls;
pub mod stand;

/// A picture drawn over the whole key instead of the icon, for keys that show
/// content itself (album art). Already sized to the key.
#[derive(Debug, Clone)]
pub struct Picture {
    /// Names what the picture shows; the key is redrawn only when it changes,
    /// so comparing the pixels every poll is not needed.
    pub id: String,
    pub image: Arc<RgbImage>,
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// What a key shows: an icon (SVG) on the background for a light, or a picture.
#[derive(Debug, Clone, PartialEq)]
pub enum Face {
    Icon(&'static str, Light),
    Picture(Picture),
}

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
    /// The SVG drawn on the key (one of `crate::icon`'s constants). It may
    /// follow the last fetched state.
    fn icon(&self) -> &'static str;
    /// How often `refresh` runs.
    fn interval(&self) -> Duration;
    /// Fetch the latest state. On error the key keeps its last state (so a
    /// press still has a target) and the slot shows it as unreachable.
    fn refresh(&mut self) -> anyhow::Result<()>;
    /// The light for the last successfully fetched state.
    fn light(&self) -> Light;
    /// A picture to show instead of the icon while the source is reachable.
    /// Most keys only have an icon.
    fn picture(&self) -> Option<Picture> {
        None
    }
    /// Handle a press. Failures are logged, never fatal: the deck keeps running.
    fn press(&mut self);
    /// Handle a key held down for `crate::hold::LONG_PRESS`, after its `press`.
    /// Most keys ignore it.
    fn long_press(&mut self) {}
}

pub struct Slot {
    pub index: u8,
    key: Box<dyn Key>,
    last_refresh: Option<Instant>,
    last_error: Option<String>,
    shown: Option<Face>,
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

    /// Refresh when due and return the face to draw, or `None` when the key
    /// already shows it.
    pub fn poll(&mut self, now: Instant) -> Option<Face> {
        let due = self
            .last_refresh
            .is_none_or(|t| now.duration_since(t) >= self.key.interval());
        if due {
            self.last_refresh = Some(now);
            self.refresh();
        }
        let next = if self.last_error.is_some() {
            Face::Icon(self.key.icon(), Light::Unreachable)
        } else {
            self.key.picture().map_or_else(
                || Face::Icon(self.key.icon(), self.key.light()),
                Face::Picture,
            )
        };
        if self.shown.as_ref() == Some(&next) {
            return None;
        }
        self.shown = Some(next.clone());
        Some(next)
    }

    pub fn press(&mut self) {
        self.key.press();
        // The state usually changes right after a press; refresh on the next poll.
        self.last_refresh = None;
    }

    pub fn long_press(&mut self) {
        self.key.long_press();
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
    const ICON: &str = "<svg/>";

    fn face(light: Light) -> Face {
        Face::Icon(ICON, light)
    }

    /// Plays back scripted refresh results; `Ok(light)` becomes the key's light.
    #[derive(Default)]
    struct Script {
        results: VecDeque<Result<Light, String>>,
        refreshes: usize,
        presses: usize,
        long_presses: usize,
        picture: Option<Picture>,
        icon: &'static str,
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
            self.script.borrow().icon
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
        fn picture(&self) -> Option<Picture> {
            self.script.borrow().picture.clone()
        }
        fn press(&mut self) {
            self.script.borrow_mut().presses += 1;
        }
        fn long_press(&mut self) {
            self.script.borrow_mut().long_presses += 1;
        }
    }

    fn slot(
        results: impl IntoIterator<Item = Result<Light, String>>,
    ) -> (Slot, Rc<RefCell<Script>>) {
        let script = Rc::new(RefCell::new(Script {
            results: results.into_iter().collect(),
            icon: ICON,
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
        assert_eq!(slot.poll(Instant::now()), Some(face(Light::Attention)));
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
        assert_eq!(slot.poll(start), Some(face(Light::Clear)));
        assert_eq!(slot.poll(start + INTERVAL), None);
        assert_eq!(
            slot.poll(start + INTERVAL * 2),
            Some(face(Light::Attention))
        );
    }

    #[test]
    fn redraws_when_only_the_icon_changes() {
        const OTHER_ICON: &str = "<svg id=\"other\"/>";
        let (mut slot, script) = slot([Ok(Light::Clear), Ok(Light::Clear)]);
        let start = Instant::now();
        slot.poll(start);
        script.borrow_mut().icon = OTHER_ICON;
        assert_eq!(
            slot.poll(start + INTERVAL),
            Some(Face::Icon(OTHER_ICON, Light::Clear))
        );
    }

    #[test]
    fn failing_source_turns_gray_until_it_answers_again() {
        let (mut slot, _) = slot([
            Ok(Light::Attention),
            Err("down".into()),
            Ok(Light::Attention),
        ]);
        let start = Instant::now();
        assert_eq!(slot.poll(start), Some(face(Light::Attention)));
        assert_eq!(slot.poll(start + INTERVAL), Some(face(Light::Unreachable)));
        assert_eq!(
            slot.poll(start + INTERVAL * 2),
            Some(face(Light::Attention))
        );
    }

    fn picture(id: &str) -> Picture {
        Picture {
            id: id.to_string(),
            image: Arc::new(RgbImage::new(1, 1)),
        }
    }

    #[test]
    fn a_picture_replaces_the_icon_and_redraws_only_when_its_id_changes() {
        let (mut slot, script) = slot([Ok(Light::Clear), Ok(Light::Clear), Ok(Light::Clear)]);
        let start = Instant::now();
        script.borrow_mut().picture = Some(picture("a"));
        assert_eq!(slot.poll(start), Some(Face::Picture(picture("a"))));
        assert_eq!(slot.poll(start + INTERVAL), None);
        script.borrow_mut().picture = Some(picture("b"));
        assert_eq!(
            slot.poll(start + INTERVAL * 2),
            Some(Face::Picture(picture("b")))
        );
        script.borrow_mut().picture = None;
        assert_eq!(slot.poll(start + INTERVAL * 2), Some(face(Light::Clear)));
    }

    #[test]
    fn a_failing_source_shows_gray_even_with_a_picture() {
        let (mut slot, script) = slot([Ok(Light::Clear), Err("down".into())]);
        let start = Instant::now();
        script.borrow_mut().picture = Some(picture("a"));
        slot.poll(start);
        assert_eq!(slot.poll(start + INTERVAL), Some(face(Light::Unreachable)));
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

    #[test]
    fn long_press_forwards_and_refreshes_on_the_next_poll() {
        let (mut slot, script) = slot([Ok(Light::Clear), Ok(Light::Clear)]);
        let start = Instant::now();
        slot.poll(start);
        slot.long_press();
        slot.poll(start + Duration::from_millis(1));
        let script = script.borrow();
        assert_eq!((script.presses, script.long_presses), (0, 1));
        assert_eq!(script.refreshes, 2);
    }
}
