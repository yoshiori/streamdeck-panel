//! Read the eww bar's next-meeting payload (`next-meeting.py`, from my
//! dotfiles) and decide whether the meeting key lights up and what a press opens.
use anyhow::Context;
use serde::Deserialize;

use crate::light::Light;

/// The `state` next-meeting.py reports from ten minutes before the start.
const IMMINENT: &str = "imminent";

/// The fields of next-meeting.py's payload this key needs; the rest is ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct NextMeeting {
    /// `{"show": false}` when no meeting is left today.
    #[serde(default)]
    pub show: bool,
    /// `far`, `soon`, `imminent` or `ongoing`.
    #[serde(default)]
    pub state: String,
    /// The meeting's Meet link, "" when it has none.
    #[serde(default)]
    pub url: String,
}

pub fn parse_next_meeting(json: &str) -> anyhow::Result<NextMeeting> {
    serde_json::from_str(json).context("next-meeting.py printed unexpected output")
}

pub fn light(meeting: &NextMeeting) -> Light {
    if meeting.show && meeting.state == IMMINENT {
        Light::Attention
    } else {
        Light::Clear
    }
}

/// The link a press opens: the next meeting's https link, if it has one.
/// The script already drops other schemes; checking again here keeps the
/// browser from ever being handed anything else.
pub fn link(meeting: &NextMeeting) -> Option<&str> {
    (meeting.show && meeting.url.starts_with("https://")).then_some(meeting.url.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEET: &str = "https://meet.google.com/abc-defg-hij";

    fn meeting(show: bool, state: &str, url: &str) -> NextMeeting {
        NextMeeting {
            show,
            state: state.into(),
            url: url.into(),
        }
    }

    #[test]
    fn parses_the_bar_payload() {
        let json = r#"{"show": true, "state": "imminent", "when": "in 5m", "title": "1on1", "url": "https://meet.google.com/abc-defg-hij"}"#;
        assert_eq!(
            parse_next_meeting(json).unwrap(),
            meeting(true, "imminent", MEET)
        );
    }

    #[test]
    fn no_meeting_left_has_defaults() {
        assert_eq!(
            parse_next_meeting(r#"{"show": false}"#).unwrap(),
            NextMeeting::default()
        );
    }

    #[test]
    fn broken_output_is_an_error() {
        let err = parse_next_meeting("").unwrap_err();
        assert!(format!("{err:#}").contains("next-meeting"), "{err:#}");
    }

    #[test]
    fn lights_only_in_the_ten_minutes_before_the_start() {
        assert_eq!(light(&meeting(true, "imminent", MEET)), Light::Attention);
        for state in ["far", "soon", "ongoing"] {
            assert_eq!(light(&meeting(true, state, MEET)), Light::Clear, "{state}");
        }
        assert_eq!(light(&NextMeeting::default()), Light::Clear);
    }

    #[test]
    fn opens_the_meet_link() {
        assert_eq!(link(&meeting(true, "soon", MEET)), Some(MEET));
    }

    #[test]
    fn nothing_to_open_without_a_meeting_or_a_link() {
        assert_eq!(link(&meeting(true, "soon", "")), None);
        assert_eq!(link(&meeting(false, "", MEET)), None);
    }

    #[test]
    fn never_opens_anything_but_https() {
        for url in ["javascript:alert(1)", "file:///etc/passwd", "http://x"] {
            assert_eq!(link(&meeting(true, "soon", url)), None, "{url}");
        }
    }
}
