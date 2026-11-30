//! Read stand-coach's bar status (`stand-coach.py --bar`, the JSON the eww bar
//! polls) and decide whether the stand key lights up.
use anyhow::Context;
use serde::Deserialize;

use crate::light::Light;

/// The fields of `stand-coach.py --bar` this key needs; the rest is ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct StandBar {
    /// stand-coach prints `{"show": false}` when it has nothing to show.
    #[serde(default)]
    pub show: bool,
    /// Sitting longer than stand-coach allows: its stand nudge is due.
    #[serde(default)]
    pub too_long: bool,
}

pub fn parse_bar(json: &str) -> anyhow::Result<StandBar> {
    serde_json::from_str(json).context("stand-coach --bar printed unexpected output")
}

pub fn light(bar: &StandBar) -> Light {
    if bar.show && bar.too_long {
        Light::Attention
    } else {
        Light::Clear
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real `--bar` line, sitting for 55 minutes.
    const SITTING_TOO_LONG: &str = r#"{"show": true, "mode": "sitting", "elapsed": 55, "too_long": true, "stands": 1, "minutes": 12, "goal_stands": 5, "goal_minutes": 30, "done": false, "passed": false, "core": "todo", "bike_goal": 30, "bike_cadence": 80, "bike_cadence_min": 70, "next_stand": 0}"#;

    #[test]
    fn parses_the_fields_it_needs_and_ignores_the_rest() {
        let bar = parse_bar(SITTING_TOO_LONG).unwrap();
        assert_eq!(
            bar,
            StandBar {
                show: true,
                too_long: true
            }
        );
    }

    #[test]
    fn hidden_status_has_defaults() {
        assert_eq!(parse_bar(r#"{"show":false}"#).unwrap(), StandBar::default());
    }

    #[test]
    fn broken_output_is_an_error() {
        let err = parse_bar("Traceback (most recent call last)").unwrap_err();
        assert!(format!("{err:#}").contains("stand-coach"), "{err:#}");
    }

    #[test]
    fn lights_only_when_sitting_too_long() {
        let due = StandBar {
            show: true,
            too_long: true,
        };
        let fine = StandBar {
            show: true,
            too_long: false,
        };
        assert_eq!(light(&due), Light::Attention);
        assert_eq!(light(&fine), Light::Clear);
    }

    #[test]
    fn hidden_status_never_lights() {
        let hidden = StandBar {
            show: false,
            too_long: true,
        };
        assert_eq!(light(&hidden), Light::Clear);
    }
}
