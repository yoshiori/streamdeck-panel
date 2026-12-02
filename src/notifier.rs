//! Decide whether the notification key lights up and where a press should go.
use crate::cycle::next_after;
use crate::light::Light;
use crate::snapshot::{Agent, AgentStatus};

/// Agents waiting for the user, in sidebar order: blocked on a question or
/// permission prompt, or done with a turn the user has not looked at yet.
pub fn waiting(agents: &[Agent]) -> Vec<&Agent> {
    agents
        .iter()
        .filter(|a| matches!(a.status, AgentStatus::Blocked | AgentStatus::Done))
        .collect()
}

/// The waiting agent to jump to on the next press: the one after `last_focused`
/// (wrapping around), or the first one when `last_focused` is no longer waiting.
pub fn next_target<'a>(waiting: &[&'a Agent], last_focused: Option<&str>) -> Option<&'a Agent> {
    next_after(waiting, last_focused, |a| &a.pane_id)
}

/// Lit while at least one agent waits for the user, in the color herdr shows
/// for it. A blocked agent wins: it cannot go on until the user answers.
pub fn light(agents: &[Agent]) -> Light {
    let has = |status| agents.iter().any(|a| a.status == status);
    if has(AgentStatus::Blocked) {
        Light::AgentBlocked
    } else if has(AgentStatus::Done) {
        Light::AgentDone
    } else {
        Light::Clear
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
    fn blocked_and_done_agents_are_waiting() {
        let agents = [
            agent("a", AgentStatus::Working),
            agent("b", AgentStatus::Blocked),
            agent("c", AgentStatus::Done),
            agent("d", AgentStatus::Idle),
            agent("e", AgentStatus::Blocked),
            agent("f", AgentStatus::Unknown),
        ];
        assert_eq!(panes(&waiting(&agents)), ["b", "c", "e"]);
    }

    #[test]
    fn a_done_agent_alone_lights_the_key_in_herdr_done_color() {
        let done = [agent("a", AgentStatus::Done)];
        assert_eq!(light(&done), Light::AgentDone);
    }

    #[test]
    fn blocked_wins_over_done() {
        let both = [
            agent("a", AgentStatus::Done),
            agent("b", AgentStatus::Blocked),
        ];
        assert_eq!(light(&both), Light::AgentBlocked);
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
    fn light_reflects_waiting_agents() {
        let idle = [agent("a", AgentStatus::Idle)];
        let blocked = [
            agent("a", AgentStatus::Idle),
            agent("b", AgentStatus::Blocked),
        ];
        assert_eq!(light(&[]), Light::Clear);
        assert_eq!(light(&idle), Light::Clear);
        assert_eq!(light(&blocked), Light::AgentBlocked);
    }

    #[test]
    fn single_waiting_agent_is_always_the_target() {
        let a = agent("a", AgentStatus::Blocked);
        assert_eq!(next_target(&[&a], Some("a")).unwrap().pane_id, "a");
    }
}
