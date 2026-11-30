//! Decide whether the notification key lights up and where a press should go.
use crate::snapshot::{Agent, AgentStatus};

/// Agents waiting for the user's reply, in sidebar order.
pub fn waiting(agents: &[Agent]) -> Vec<&Agent> {
    agents
        .iter()
        .filter(|a| a.status == AgentStatus::Blocked)
        .collect()
}

/// The waiting agent to jump to on the next press: the one after `last_focused`
/// (wrapping around), or the first one when `last_focused` is no longer waiting.
pub fn next_target<'a>(waiting: &[&'a Agent], last_focused: Option<&str>) -> Option<&'a Agent> {
    let after_last = last_focused
        .and_then(|pane| waiting.iter().position(|a| a.pane_id == pane))
        .map_or(0, |i| i + 1);
    waiting.get(after_last % waiting.len().max(1)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(pane: &str, status: AgentStatus) -> Agent {
        Agent {
            pane_id: pane.into(),
            tab_id: "w1:t1".into(),
            workspace_id: "w1".into(),
            workspace_number: Some(1),
            workspace_label: "ws".into(),
            status,
            focused: false,
        }
    }

    fn panes<'a>(agents: &[&'a Agent]) -> Vec<&'a str> {
        agents.iter().map(|a| a.pane_id.as_str()).collect()
    }

    #[test]
    fn only_blocked_agents_are_waiting() {
        let agents = [
            agent("a", AgentStatus::Working),
            agent("b", AgentStatus::Blocked),
            agent("c", AgentStatus::Done),
            agent("d", AgentStatus::Idle),
            agent("e", AgentStatus::Blocked),
            agent("f", AgentStatus::Unknown),
        ];
        assert_eq!(panes(&waiting(&agents)), ["b", "e"]);
    }

    #[test]
    fn nothing_waiting_means_no_target() {
        assert!(next_target(&[], None).is_none());
        assert!(next_target(&[], Some("a")).is_none());
    }

    #[test]
    fn first_press_goes_to_first_waiting() {
        let (a, b) = (
            agent("a", AgentStatus::Blocked),
            agent("b", AgentStatus::Blocked),
        );
        assert_eq!(next_target(&[&a, &b], None).unwrap().pane_id, "a");
    }

    #[test]
    fn repeated_presses_cycle_and_wrap() {
        let (a, b, c) = (
            agent("a", AgentStatus::Blocked),
            agent("b", AgentStatus::Blocked),
            agent("c", AgentStatus::Blocked),
        );
        let list = [&a, &b, &c];
        assert_eq!(next_target(&list, Some("a")).unwrap().pane_id, "b");
        assert_eq!(next_target(&list, Some("b")).unwrap().pane_id, "c");
        assert_eq!(next_target(&list, Some("c")).unwrap().pane_id, "a");
    }

    #[test]
    fn restarts_from_first_when_last_is_no_longer_waiting() {
        let (a, b) = (
            agent("a", AgentStatus::Blocked),
            agent("b", AgentStatus::Blocked),
        );
        assert_eq!(next_target(&[&a, &b], Some("gone")).unwrap().pane_id, "a");
    }

    #[test]
    fn single_waiting_agent_is_always_the_target() {
        let a = agent("a", AgentStatus::Blocked);
        assert_eq!(next_target(&[&a], Some("a")).unwrap().pane_id, "a");
    }
}
