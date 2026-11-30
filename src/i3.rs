//! Bring a window to the front through i3's IPC (`i3-msg`).
use std::process::Command;

use anyhow::Context;
use serde::Deserialize;

#[derive(Deserialize)]
struct CommandResult {
    success: bool,
    #[serde(default)]
    error: Option<String>,
}

/// Focus the first window whose X11 class matches `class`.
pub fn focus_window_by_class(class: &str) -> anyhow::Result<()> {
    let criteria = format!("[class=\"^{}$\"] focus", regex_escape(class));
    let output = Command::new("i3-msg")
        .arg(&criteria)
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
    fn escapes_regex_metacharacters() {
        assert_eq!(
            regex_escape("com.mitchellh.ghostty"),
            r"com\.mitchellh\.ghostty"
        );
        assert_eq!(regex_escape("a+b(c)"), r"a\+b\(c\)");
        assert_eq!(regex_escape("plain"), "plain");
    }
}
