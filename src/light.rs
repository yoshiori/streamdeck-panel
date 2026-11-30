//! The state a key shows. Every key uses the same three, so a color means the
//! same thing wherever it appears (see "Icon guidelines" in the README).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    /// The data source answered and nothing needs attention.
    Clear,
    /// Something needs the user now.
    Attention,
    /// The last query failed, so the state is unknown.
    Unreachable,
}
