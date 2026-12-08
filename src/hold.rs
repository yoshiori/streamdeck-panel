//! Tell a long press from a normal one. A press still acts the moment the key
//! goes down; a key held for `LONG_PRESS` also fires a long press, once.
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a key must stay down to count as a long press.
pub const LONG_PRESS: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub struct HoldTracker {
    /// Keys that are down: when they went down and whether their long press fired.
    held: HashMap<u8, (Instant, bool)>,
}

impl HoldTracker {
    pub fn down(&mut self, key: u8, now: Instant) {
        self.held.insert(key, (now, false));
    }

    pub fn up(&mut self, key: u8) {
        self.held.remove(&key);
    }

    /// Keys whose long press is due now. Each hold reports its key only once.
    pub fn long_presses(&mut self, now: Instant) -> Vec<u8> {
        let mut due: Vec<u8> = self
            .held
            .iter_mut()
            .filter(|(_, (since, fired))| !*fired && now.duration_since(*since) >= LONG_PRESS)
            .map(|(key, (_, fired))| {
                *fired = true;
                *key
            })
            .collect();
        due.sort_unstable();
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: u8 = 6;

    #[test]
    fn a_short_press_is_not_a_long_press() {
        let mut tracker = HoldTracker::default();
        let start = Instant::now();
        tracker.down(KEY, start);
        assert!(tracker.long_presses(start + LONG_PRESS / 2).is_empty());
        tracker.up(KEY);
        assert!(tracker.long_presses(start + LONG_PRESS * 2).is_empty());
    }

    #[test]
    fn a_key_held_long_enough_fires_once() {
        let mut tracker = HoldTracker::default();
        let start = Instant::now();
        tracker.down(KEY, start);
        assert_eq!(tracker.long_presses(start + LONG_PRESS), vec![KEY]);
        assert!(tracker.long_presses(start + LONG_PRESS * 3).is_empty());
    }

    #[test]
    fn pressing_again_starts_a_new_hold() {
        let mut tracker = HoldTracker::default();
        let start = Instant::now();
        tracker.down(KEY, start);
        tracker.long_presses(start + LONG_PRESS);
        tracker.up(KEY);
        let again = start + LONG_PRESS * 2;
        tracker.down(KEY, again);
        assert!(tracker.long_presses(again + LONG_PRESS / 2).is_empty());
        assert_eq!(tracker.long_presses(again + LONG_PRESS), vec![KEY]);
    }

    #[test]
    fn keys_are_timed_separately() {
        let mut tracker = HoldTracker::default();
        let start = Instant::now();
        tracker.down(1, start);
        tracker.down(KEY, start + LONG_PRESS / 2);
        assert_eq!(tracker.long_presses(start + LONG_PRESS), vec![1]);
        assert_eq!(tracker.long_presses(start + LONG_PRESS * 2), vec![KEY]);
    }

    #[test]
    fn releasing_an_unknown_key_is_harmless() {
        let mut tracker = HoldTracker::default();
        tracker.up(KEY);
        assert!(tracker.long_presses(Instant::now()).is_empty());
    }
}
