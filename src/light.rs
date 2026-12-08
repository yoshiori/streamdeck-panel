//! The state a key shows. Every key uses Clear / Attention / Unreachable, so a
//! color means the same thing wherever it appears (see "Icon guidelines" in the
//! README). Two keys are exceptions: the herdr agent key uses herdr's own status
//! colors so the key and the herdr sidebar agree, and the PR key uses GitHub's
//! review-pending yellow so it is not mistaken for the other orange keys. The
//! pedal key draws its own phase colors (see `crate::pedal`).

use image::Rgb;

use crate::icon::Shadow;

/// Neon background with a white icon, for a cyberpunk look.
pub const ATTENTION_COLOR: Rgb<u8> = Rgb([255, 106, 0]);
pub const ICON_COLOR: Rgb<u8> = Rgb([255, 255, 255]);
/// Keeps the white icon readable on the bright neon background.
pub const NEON_ICON_SHADOW: Shadow = Shadow {
    color: Rgb([0, 0, 0]),
    opacity: 0.45,
    offset: 2.0,
};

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
    /// Someone asks for my review on a PR (GitHub's review-pending yellow).
    ReviewRequested,
    /// The last query failed, so the state is unknown.
    Unreachable,
}
