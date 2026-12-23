//! Read stand-coach's bar status (`stand-coach.py bar`, the JSON the eww bar
//! polls) and decide the stand key's icon and whether it lights up.
use anyhow::Context;
use serde::Deserialize;

use crate::icon::{LINK_OFF, SITTING, STANDING};
use crate::light::Light;

/// The fields of `stand-coach.py bar` this key needs; the rest is ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct StandBar {
    /// stand-coach prints `{"show": false}` when it has nothing to show.
    #[serde(default)]
    pub show: bool,
    /// Sitting longer than stand-coach allows: its stand nudge is due.
    #[serde(default)]
    pub too_long: bool,
    /// The desk is raised, by its measured height.
    #[serde(default)]
    pub desk_up: bool,
    /// stand-coach has not been able to read the desk's height for a while, so
    /// `desk_up` may be out of date.
    #[serde(default)]
    pub desk_lost: bool,
}

pub fn parse_bar(json: &str) -> anyhow::Result<StandBar> {
    serde_json::from_str(json).context("stand-coach bar printed unexpected output")
}

pub fn light(bar: &StandBar) -> Light {
    if bar.show && bar.too_long {
        Light::Attention
    } else if bar.desk_lost {
        Light::Unreachable
    } else {
        Light::Clear
    }
}

/// Follows the desk, not stand-coach's `mode`: that is "away" when I leave,
/// which does not say where the desk is.
pub fn icon(bar: &StandBar) -> &'static str {
    if bar.desk_lost {
        LINK_OFF
    } else if bar.desk_up {
        STANDING
    } else {
        SITTING
    }
}

/// Where a press sends the desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeskMove {
    Stand,
    Sit,
}

impl DeskMove {
    /// The stand-coach command that moves the desk there, without a dialog.
    pub fn command(self) -> &'static str {
        match self {
            Self::Stand => "stand",
            Self::Sit => "sit",
        }
    }
}

/// The way a press moves the desk, or `None` while its place is unknown: it
/// could then go the wrong way.
pub fn desk_move(bar: &StandBar) -> Option<DeskMove> {
    if !bar.show || bar.desk_lost {
        None
    } else if bar.desk_up {
        Some(DeskMove::Sit)
    } else {
        Some(DeskMove::Stand)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `bar` line with the desk down, sitting for 55 minutes.
    const SITTING_TOO_LONG: &str = r#"{"show": true, "mode": "sitting", "desk_up": false, "desk_lost": false, "elapsed": 55, "paused": false, "too_long": true, "stands": 1, "minutes": 12, "goal_stands": 5, "goal_minutes": 30, "done": false, "passed": false, "core": "todo", "bike_goal": 30, "bike_cadence": 80, "bike_cadence_min": 70}"#;

    #[test]
    fn parses_the_fields_it_needs_and_ignores_the_rest() {
        let bar = parse_bar(SITTING_TOO_LONG).unwrap();
        assert_eq!(
            bar,
            StandBar {
                show: true,
                too_long: true,
                desk_up: false,
                desk_lost: false,
            }
        );
    }

    #[test]
    fn missing_fields_have_defaults() {
        assert_eq!(parse_bar(r#"{"show":false}"#).unwrap(), StandBar::default());
    }

    #[test]
    fn broken_output_is_an_error() {
        let err = parse_bar("Traceback (most recent call last)").unwrap_err();
        assert!(format!("{err:#}").contains("stand-coach bar"), "{err:#}");
    }

    #[test]
    fn lights_only_when_sitting_too_long() {
        let due = StandBar {
            show: true,
            too_long: true,
            ..StandBar::default()
        };
        let fine = StandBar {
            show: true,
            ..StandBar::default()
        };
        assert_eq!(light(&due), Light::Attention);
        assert_eq!(light(&fine), Light::Clear);
    }

    #[test]
    fn hidden_status_never_lights() {
        let hidden = StandBar {
            too_long: true,
            ..StandBar::default()
        };
        assert_eq!(light(&hidden), Light::Clear);
    }

    #[test]
    fn the_icon_follows_the_desk() {
        let down = StandBar::default();
        let up = StandBar {
            desk_up: true,
            ..StandBar::default()
        };
        assert_eq!(icon(&down), SITTING);
        assert_eq!(icon(&up), STANDING);
    }

    #[test]
    fn a_press_moves_the_desk_the_other_way() {
        let down = StandBar {
            show: true,
            ..StandBar::default()
        };
        let up = StandBar {
            desk_up: true,
            ..down.clone()
        };
        assert_eq!(desk_move(&down), Some(DeskMove::Stand));
        assert_eq!(desk_move(&up), Some(DeskMove::Sit));
    }

    #[test]
    fn a_desk_whose_place_is_unknown_does_not_move() {
        let lost = StandBar {
            show: true,
            desk_lost: true,
            ..StandBar::default()
        };
        assert_eq!(desk_move(&lost), None);
        assert_eq!(desk_move(&StandBar::default()), None, "nothing to show");
    }

    #[test]
    fn being_away_does_not_hide_where_the_desk_is() {
        let away = parse_bar(r#"{"show": true, "mode": "away", "desk_up": true}"#).unwrap();
        assert_eq!(icon(&away), STANDING);
    }

    #[test]
    fn a_lost_desk_is_gray_with_a_broken_link_wherever_it_was_last() {
        for desk_up in [false, true] {
            let lost = StandBar {
                show: true,
                desk_up,
                desk_lost: true,
                ..StandBar::default()
            };
            assert_eq!(icon(&lost), LINK_OFF);
            assert_eq!(light(&lost), Light::Unreachable);
        }
    }
}
