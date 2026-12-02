//! The state a key shows. Every key uses Clear / Attention / Unreachable, so a
//! color means the same thing wherever it appears (see "Icon guidelines" in the
//! README). The herdr agent key is the exception: it uses herdr's own status
//! colors so the key and the herdr sidebar agree.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    /// The data source answered and nothing needs attention.
    Clear,
    /// Something needs the user now.
    Attention,
    /// A herdr agent is blocked on a question or permission prompt (herdr's red).
    AgentBlocked,
    /// A herdr agent finished a turn the user has not looked at yet (herdr's teal).
    AgentDone,
    /// The last query failed, so the state is unknown.
    Unreachable,
}
