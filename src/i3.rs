//! Bring a window to the front through i3's IPC (`i3-msg`).
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::Context;
use serde::Deserialize;

/// How long to look for a window: the browser may need to start first.
const FOCUS_WAIT: Duration = Duration::from_secs(15);
const FOCUS_RETRY: Duration = Duration::from_millis(500);

#[derive(Deserialize)]
struct CommandResult {
    success: bool,
    #[serde(default)]
    error: Option<String>,
}

/// Focus the first window whose X11 class matches `class`.
pub fn focus_window_by_class(class: &str) -> anyhow::Result<()> {
    run_focus(&format!("[class=\"^{}$\"] focus", regex_escape(class)))
}

/// Focus a window whose title starts with `prefix`.
pub fn focus_window_by_title_prefix(prefix: &str) -> anyhow::Result<()> {
    run_focus(&title_prefix_criteria(prefix))
}

/// Focus a window whose title contains `text`, followed by a space or the end
/// (so "#12" does not match "#123").
pub fn focus_window_by_title_part(text: &str) -> anyhow::Result<()> {
    run_focus(&title_part_criteria(text))
}

fn title_prefix_criteria(prefix: &str) -> String {
    format!("[title=\"^{}\"] focus", regex_escape(prefix))
}

fn title_part_criteria(text: &str) -> String {
    format!("[title=\"{}( |$)\"] focus", regex_escape(text))
}

/// Keep trying `focus` until it succeeds or `FOCUS_WAIT` passes: a window
/// opened through the browser takes a moment to appear and get its title.
/// Blocks, so callers run it on its own thread.
pub fn focus_when_it_appears(what: &str, focus: impl Fn() -> anyhow::Result<()>) {
    let deadline = Instant::now() + FOCUS_WAIT;
    loop {
        match focus() {
            Ok(()) => return,
            Err(err) if Instant::now() >= deadline => {
                eprintln!(
                    "streamdeck-panel: no {what} window to focus after {FOCUS_WAIT:?}: {err:#}"
                );
                return;
            }
            Err(_) => std::thread::sleep(FOCUS_RETRY),
        }
    }
}

fn run_focus(criteria: &str) -> anyhow::Result<()> {
    let output = Command::new("i3-msg")
        .arg(criteria)
        .output()
        .context("failed to run i3-msg: is i3 installed and DISPLAY set?")?;
    check_reply(&String::from_utf8_lossy(&output.stdout))
        .with_context(|| format!("i3-msg '{criteria}' failed"))
}

/// i3 reports per-command results as `[{"success": bool, "error": ...}]`.
fn check_reply(reply: &str) -> anyhow::Result<()> {
    let results: Vec<CommandResult> =
        serde_json::from_str(reply).context("i3-msg printed an unexpected reply")?;
    let first = results
        .first()
        .context("i3-msg returned no command result")?;
    if !first.success {
        anyhow::bail!(
            "{}",
            first
                .error
                .as_deref()
                .unwrap_or("i3 reported failure without a message")
        );
    }
    Ok(())
}

/// i3 criteria values are PCRE regexes; escape the dots in names like `com.mitchellh.ghostty`.
fn regex_escape(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            let escape = r"\.^$*+?()[]{}|".contains(c);
            escape.then_some('\\').into_iter().chain([c])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_reply_is_ok() {
        assert!(check_reply(r#"[{"success":true}]"#).is_ok());
    }

    #[test]
    fn failed_reply_carries_i3_error() {
        let err = check_reply(r#"[{"success":false,"error":"No window matches given criteria"}]"#)
            .unwrap_err();
        assert!(err.to_string().contains("No window matches"), "{err}");
    }

    #[test]
    fn unparsable_reply_is_an_error() {
        assert!(check_reply("").is_err());
        assert!(check_reply("[]").is_err());
    }

    #[test]
    fn title_criteria_anchor_the_escaped_prefix() {
        assert_eq!(
            title_prefix_criteria("Meet - "),
            r#"[title="^Meet - "] focus"#
        );
        assert_eq!(title_prefix_criteria("a.b"), r#"[title="^a\.b"] focus"#);
    }

    #[test]
    fn title_part_criteria_end_at_a_space_or_the_end() {
        assert_eq!(
            title_part_criteria("Pull Request #12 · o/r.s"),
            r#"[title="Pull Request #12 · o/r\.s( |$)"] focus"#
        );
    }

    #[test]
    fn escapes_regex_metacharacters() {
        assert_eq!(
            regex_escape("com.mitchellh.ghostty"),
            r"com\.mitchellh\.ghostty"
        );
        assert_eq!(regex_escape("a+b(c)"), r"a\+b\(c\)");
        assert_eq!(regex_escape("plain"), "plain");
    }
}
