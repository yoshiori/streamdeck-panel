//! Parse `herdr api snapshot` output into the agents shown on the panel.
use std::collections::HashMap;

use anyhow::Context;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Working,
    Blocked,
    Done,
    Idle,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub pane_id: String,
    pub tab_id: String,
    pub workspace_id: String,
    /// Number shown in herdr's sidebar; `None` when the workspace is missing from the snapshot.
    pub workspace_number: Option<u32>,
    pub workspace_label: String,
    pub status: AgentStatus,
    pub focused: bool,
}

#[derive(Deserialize)]
struct Envelope {
    result: Option<EnvelopeResult>,
}

#[derive(Deserialize)]
struct EnvelopeResult {
    snapshot: RawSnapshot,
}

#[derive(Deserialize)]
struct RawSnapshot {
    agents: Vec<RawAgent>,
    workspaces: Vec<RawWorkspace>,
}

#[derive(Deserialize)]
struct RawAgent {
    pane_id: String,
    tab_id: String,
    workspace_id: String,
    agent_status: AgentStatus,
    #[serde(default)]
    focused: bool,
}

#[derive(Deserialize)]
struct RawWorkspace {
    workspace_id: String,
    number: u32,
    label: String,
}

const UNKNOWN_WORKSPACE_LABEL: &str = "?";

/// Parse the JSON printed by `herdr api snapshot` into agents ordered by
/// workspace number, then tab, then pane (the order herdr's sidebar uses).
pub fn parse_agents(json: &str) -> anyhow::Result<Vec<Agent>> {
    let envelope: Envelope = serde_json::from_str(json)
        .context("herdr api snapshot returned JSON in an unexpected shape")?;
    let snapshot = envelope
        .result
        .context("herdr api snapshot returned no snapshot (the server reported an error)")?
        .snapshot;

    let workspaces: HashMap<&str, &RawWorkspace> = snapshot
        .workspaces
        .iter()
        .map(|w| (w.workspace_id.as_str(), w))
        .collect();

    let mut agents: Vec<Agent> = snapshot
        .agents
        .iter()
        .map(|raw| {
            let workspace = workspaces.get(raw.workspace_id.as_str());
            Agent {
                pane_id: raw.pane_id.clone(),
                tab_id: raw.tab_id.clone(),
                workspace_id: raw.workspace_id.clone(),
                workspace_number: workspace.map(|w| w.number),
                workspace_label: workspace
                    .map_or(UNKNOWN_WORKSPACE_LABEL, |w| w.label.as_str())
                    .to_owned(),
                status: raw.agent_status,
                focused: raw.focused,
            }
        })
        .collect();
    // Agents without a known workspace sort last.
    agents.sort_by(|a, b| {
        (
            a.workspace_number.unwrap_or(u32::MAX),
            &a.tab_id,
            &a.pane_id,
        )
            .cmp(&(
                b.workspace_number.unwrap_or(u32::MAX),
                &b.tab_id,
                &b.pane_id,
            ))
    });
    Ok(agents)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/snapshot.json");

    #[test]
    fn orders_agents_by_workspace_number_then_tab() {
        let agents = parse_agents(FIXTURE).unwrap();
        let panes: Vec<&str> = agents.iter().map(|a| a.pane_id.as_str()).collect();
        assert_eq!(panes, ["w14:p1", "w14:p3", "w16:p1", "w99:p1"]);
    }

    #[test]
    fn joins_workspace_number_and_label() {
        let agents = parse_agents(FIXTURE).unwrap();
        assert_eq!(agents[0].workspace_number, Some(1));
        assert_eq!(agents[0].workspace_label, "mothership");
        assert_eq!(agents[2].workspace_number, Some(3));
        assert_eq!(agents[2].workspace_label, "cycling");
    }

    #[test]
    fn maps_statuses_and_falls_back_to_unknown() {
        let agents = parse_agents(FIXTURE).unwrap();
        let statuses: Vec<AgentStatus> = agents.iter().map(|a| a.status).collect();
        assert_eq!(
            statuses,
            [
                AgentStatus::Blocked,
                AgentStatus::Done,
                AgentStatus::Working,
                AgentStatus::Unknown
            ]
        );
    }

    #[test]
    fn agent_without_known_workspace_has_no_number() {
        let agents = parse_agents(FIXTURE).unwrap();
        let orphan = agents.iter().find(|a| a.pane_id == "w99:p1").unwrap();
        assert_eq!(orphan.workspace_number, None);
        assert_eq!(orphan.workspace_label, "?");
    }

    #[test]
    fn rejects_output_without_snapshot() {
        let err = parse_agents(r#"{"id":"x","error":{"message":"boom"}}"#).unwrap_err();
        assert!(err.to_string().contains("snapshot"), "{err}");
    }
}
