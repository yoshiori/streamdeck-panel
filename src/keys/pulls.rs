//! The PR key: lit while one of my open PRs needs me (CI failed, changes
//! requested, or ready to merge). A press opens it in the browser and brings
//! that window to the front; further presses cycle through them.
//!
//! GitHub can be slow, so the query runs on its own thread with a timeout and
//! the key only checks for its result, never blocking the deck's input loop.
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail};

use super::{Key, spawn_detached};
use crate::cycle::next_after;
use crate::i3::{focus_when_it_appears, focus_window_by_title_part};
use crate::icon;
use crate::light::Light;
use crate::pulls::{Pull, QUERY, light, needs_me, parse_pulls, window_title_part};

/// How often the key looks for a finished query.
const POLL: Duration = Duration::from_secs(5);
/// How often GitHub is asked; well inside the API rate limit.
const FETCH_EVERY: Duration = Duration::from_secs(120);
/// Upper bound on one `gh` run, enforced with coreutils' `timeout`.
const FETCH_TIMEOUT_SECS: &str = "30";
/// `timeout` exits with this when it had to kill `gh`.
const TIMED_OUT: i32 = 124;

#[derive(Default)]
pub struct PullsKey {
    pulls: Vec<Pull>,
    /// The query in flight, if any.
    fetch: Option<Receiver<anyhow::Result<String>>>,
    last_started: Option<Instant>,
    /// The outcome of the last finished query, reported until the next one
    /// finishes so the key stays gray while a retry is in flight.
    last_error: Option<String>,
    last_opened: Option<String>,
}

impl Key for PullsKey {
    fn name(&self) -> &'static str {
        "pulls"
    }

    fn icon(&self) -> &'static str {
        icon::PULL
    }

    fn interval(&self) -> Duration {
        POLL
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        if let Some(fetch) = &self.fetch {
            match fetch.try_recv() {
                Ok(result) => {
                    self.fetch = None;
                    match result.and_then(|json| parse_pulls(&json)) {
                        Ok(pulls) => {
                            self.pulls = pulls;
                            self.last_error = None;
                        }
                        Err(err) => self.last_error = Some(format!("{err:#}")),
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.fetch = None;
                    self.last_error = Some("the GitHub query thread stopped unexpectedly".into());
                }
            }
        }
        let due = self.last_started.is_none_or(|t| t.elapsed() >= FETCH_EVERY);
        if self.fetch.is_none() && due {
            self.last_started = Some(Instant::now());
            let (tx, rx) = channel();
            std::thread::spawn(move || tx.send(fetch_pulls()));
            self.fetch = Some(rx);
        }
        match &self.last_error {
            Some(message) => Err(anyhow!("{message}")),
            None => Ok(()),
        }
    }

    fn light(&self) -> Light {
        light(&self.pulls)
    }

    fn press(&mut self) {
        let waiting: Vec<&Pull> = self.pulls.iter().filter(|p| needs_me(p)).collect();
        let Some(target) = next_after(&waiting, self.last_opened.as_deref(), |p| &p.url) else {
            eprintln!("streamdeck-panel: pulls: key pressed, no PR needs you");
            return;
        };
        // The URL comes from GitHub's API and goes to the browser; only
        // GitHub's own https pages are opened.
        if !target.url.starts_with("https://github.com/") {
            eprintln!("streamdeck-panel: pulls: refusing to open a non-GitHub URL");
            return;
        }
        eprintln!(
            "streamdeck-panel: pulls: key pressed, opening {}",
            target.url
        );
        match spawn_detached(Command::new("xdg-open").arg(&target.url)) {
            Ok(()) => {
                self.last_opened = Some(target.url.clone());
                // By title, like the meeting key, so either browser works.
                if let Some(title) = window_title_part(&target.url) {
                    std::thread::spawn(move || {
                        focus_when_it_appears("PR", || focus_window_by_title_part(&title))
                    });
                }
            }
            Err(err) => eprintln!("streamdeck-panel: pulls: failed to run xdg-open: {err}"),
        }
    }
}

/// Raw JSON for QUERY from `gh api graphql`, killed after FETCH_TIMEOUT_SECS.
fn fetch_pulls() -> anyhow::Result<String> {
    let output = Command::new("timeout")
        .args([FETCH_TIMEOUT_SECS, "gh", "api", "graphql", "-f"])
        .arg(format!("query={QUERY}"))
        .output()
        .context("failed to run `timeout gh api graphql`: are coreutils and gh on PATH?")?;
    if output.status.code() == Some(TIMED_OUT) {
        bail!("gh api graphql took over {FETCH_TIMEOUT_SECS}s: is GitHub reachable?");
    }
    if !output.status.success() {
        bail!(
            "gh api graphql failed ({}): {} (is `gh auth status` logged in?)",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    String::from_utf8(output.stdout).context("gh api graphql printed non-UTF-8 output")
}
