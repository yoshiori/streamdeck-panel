//! Decide what each Stream Deck key shows, independent of the hardware.
use image::Rgb;

use crate::snapshot::{Agent, AgentStatus};

/// What a single key is assigned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    Empty,
    Agent(Agent),
    /// More agents exist than keys; the last key shows how many are hidden.
    Overflow(usize),
}

/// Everything needed to draw a key; compared between frames to skip redundant USB writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyVisual {
    Blank,
    Agent {
        number: String,
        label: String,
        background: Rgb<u8>,
        foreground: Rgb<u8>,
    },
    Overflow {
        hidden: usize,
    },
}

pub const WORKING: Rgb<u8> = Rgb([0, 70, 180]);
pub const BLOCKED: Rgb<u8> = Rgb([230, 120, 0]);
pub const BLOCKED_DIM: Rgb<u8> = Rgb([60, 30, 0]);
pub const DONE: Rgb<u8> = Rgb([0, 140, 60]);
pub const IDLE: Rgb<u8> = Rgb([40, 40, 40]);
pub const UNKNOWN: Rgb<u8> = Rgb([90, 0, 90]);
pub const TEXT: Rgb<u8> = Rgb([255, 255, 255]);
pub const TEXT_DIM: Rgb<u8> = Rgb([150, 150, 150]);

/// Assign agents to keys in order, reserving the last key for an overflow count when needed.
pub fn layout(agents: &[Agent], key_count: usize) -> Vec<Slot> {
    if key_count == 0 {
        return Vec::new();
    }
    let overflowing = agents.len() > key_count;
    let shown = if overflowing {
        key_count - 1
    } else {
        agents.len()
    };

    let mut slots: Vec<Slot> = agents[..shown].iter().cloned().map(Slot::Agent).collect();
    if overflowing {
        slots.push(Slot::Overflow(agents.len() - shown));
    }
    slots.resize(key_count, Slot::Empty);
    slots
}

/// Visual for a slot; `blink_on` alternates so blocked agents flash.
pub fn visual(slot: &Slot, blink_on: bool) -> KeyVisual {
    match slot {
        Slot::Empty => KeyVisual::Blank,
        Slot::Overflow(hidden) => KeyVisual::Overflow { hidden: *hidden },
        Slot::Agent(agent) => {
            let (background, foreground) = colors(agent.status, blink_on);
            KeyVisual::Agent {
                number: agent
                    .workspace_number
                    .map_or_else(|| "?".to_owned(), |n| n.to_string()),
                label: agent.workspace_label.clone(),
                background,
                foreground,
            }
        }
    }
}

fn colors(status: AgentStatus, blink_on: bool) -> (Rgb<u8>, Rgb<u8>) {
    match status {
        AgentStatus::Working => (WORKING, TEXT),
        AgentStatus::Blocked if blink_on => (BLOCKED, TEXT),
        AgentStatus::Blocked => (BLOCKED_DIM, TEXT_DIM),
        AgentStatus::Done => (DONE, TEXT),
        AgentStatus::Idle => (IDLE, TEXT_DIM),
        AgentStatus::Unknown => (UNKNOWN, TEXT_DIM),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(pane: &str, status: AgentStatus) -> Agent {
        Agent {
            pane_id: pane.into(),
            tab_id: "w1:t1".into(),
            workspace_id: "w1".into(),
            workspace_number: Some(7),
            workspace_label: "mothership".into(),
            status,
            focused: false,
        }
    }

    #[test]
    fn fills_keys_in_order_and_pads_with_empty() {
        let agents = [agent("a", AgentStatus::Idle), agent("b", AgentStatus::Idle)];
        let slots = layout(&agents, 4);
        assert_eq!(slots.len(), 4);
        assert_eq!(slots[0], Slot::Agent(agents[0].clone()));
        assert_eq!(slots[1], Slot::Agent(agents[1].clone()));
        assert_eq!(slots[2], Slot::Empty);
        assert_eq!(slots[3], Slot::Empty);
    }

    #[test]
    fn exactly_key_count_agents_fit_without_overflow() {
        let agents: Vec<Agent> = (0..3)
            .map(|i| agent(&i.to_string(), AgentStatus::Idle))
            .collect();
        let slots = layout(&agents, 3);
        assert!(slots.iter().all(|s| matches!(s, Slot::Agent(_))));
    }

    #[test]
    fn last_key_counts_hidden_agents_when_overflowing() {
        let agents: Vec<Agent> = (0..5)
            .map(|i| agent(&i.to_string(), AgentStatus::Idle))
            .collect();
        let slots = layout(&agents, 3);
        assert_eq!(slots[0], Slot::Agent(agents[0].clone()));
        assert_eq!(slots[1], Slot::Agent(agents[1].clone()));
        assert_eq!(slots[2], Slot::Overflow(3));
    }

    #[test]
    fn status_picks_background_color() {
        let bg = |status| match visual(&Slot::Agent(agent("a", status)), true) {
            KeyVisual::Agent { background, .. } => background,
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(bg(AgentStatus::Working), WORKING);
        assert_eq!(bg(AgentStatus::Blocked), BLOCKED);
        assert_eq!(bg(AgentStatus::Done), DONE);
        assert_eq!(bg(AgentStatus::Idle), IDLE);
        assert_eq!(bg(AgentStatus::Unknown), UNKNOWN);
    }

    #[test]
    fn only_blocked_agents_blink() {
        let blocked = Slot::Agent(agent("a", AgentStatus::Blocked));
        assert_ne!(visual(&blocked, true), visual(&blocked, false));
        let working = Slot::Agent(agent("a", AgentStatus::Working));
        assert_eq!(visual(&working, true), visual(&working, false));
    }

    #[test]
    fn shows_workspace_number_and_label() {
        match visual(&Slot::Agent(agent("a", AgentStatus::Idle)), true) {
            KeyVisual::Agent { number, label, .. } => {
                assert_eq!(number, "7");
                assert_eq!(label, "mothership");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn missing_workspace_number_shows_question_mark() {
        let mut orphan = agent("a", AgentStatus::Idle);
        orphan.workspace_number = None;
        match visual(&Slot::Agent(orphan), true) {
            KeyVisual::Agent { number, .. } => assert_eq!(number, "?"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn empty_and_overflow_visuals() {
        assert_eq!(visual(&Slot::Empty, true), KeyVisual::Blank);
        assert_eq!(
            visual(&Slot::Overflow(4), true),
            KeyVisual::Overflow { hidden: 4 }
        );
    }
}
