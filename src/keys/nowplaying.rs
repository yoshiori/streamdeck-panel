//! The now-playing key: the cover of what is playing fills the key (dimmed
//! while paused), and a press toggles play/pause on that player. With nothing
//! playing it shows a music note.
//!
//! Covers are downloaded on their own thread, so a slow CDN never blocks the
//! deck's input loop; until one arrives the key shows the music note.
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use anyhow::{Context, bail};
use image::RgbImage;

use super::{Key, Picture, spawn_detached};
use crate::icon;
use crate::light::Light;
use crate::nowplaying::{
    Player, Status, art_image, fetch_art, fetchable_art_url, paused_image, playerctl_args,
    players_from_output, shown_player,
};

/// Fast enough that a track change or a pause shows almost at once; one
/// playerctl run costs a few milliseconds.
const INTERVAL: Duration = Duration::from_secs(2);
/// Upper bound on one `playerctl` run (a hung player can stall D-Bus calls),
/// enforced with coreutils' `timeout`.
const PLAYERCTL_TIMEOUT_SECS: &str = "3";
/// `timeout` exits with this when it had to kill playerctl.
const TIMED_OUT: i32 = 124;

/// A cover, ready to draw in both states.
struct Art {
    url: String,
    playing: Arc<RgbImage>,
    paused: Arc<RgbImage>,
}

/// A cover download in flight.
struct Fetch {
    url: String,
    result: Receiver<anyhow::Result<RgbImage>>,
}

pub struct NowPlayingKey {
    /// Side of a key in pixels; covers are scaled to it once, when they arrive.
    size: u32,
    shown: Option<Player>,
    art: Option<Art>,
    fetch: Option<Fetch>,
    /// A cover that failed, so the same URL is not retried every poll.
    failed_url: Option<String>,
}

impl NowPlayingKey {
    pub fn new(size: u32) -> Self {
        Self {
            size,
            shown: None,
            art: None,
            fetch: None,
            failed_url: None,
        }
    }

    fn collect_fetch(&mut self) {
        let Some(fetch) = &self.fetch else { return };
        let outcome = match fetch.result.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("the cover download thread stopped"))
            }
        };
        let url = fetch.url.clone();
        self.fetch = None;
        match outcome {
            Ok(image) => {
                self.art = Some(Art {
                    paused: Arc::new(paused_image(&image)),
                    playing: Arc::new(image),
                    url,
                });
            }
            Err(err) => {
                eprintln!("streamdeck-panel: nowplaying: {err:#}");
                self.failed_url = Some(url);
            }
        }
    }

    fn start_fetch_if_needed(&mut self) {
        let Some(url) = cover_to_fetch(
            self.shown.as_ref(),
            self.art.as_ref().map(|a| a.url.as_str()),
            self.fetch.as_ref().map(|f| f.url.as_str()),
            self.failed_url.as_deref(),
        ) else {
            return;
        };
        let url = url.to_string();
        let size = self.size;
        let (tx, rx) = channel();
        {
            let url = url.clone();
            std::thread::spawn(move || tx.send(fetch_art(&url).and_then(|b| art_image(&b, size))));
        }
        self.fetch = Some(Fetch { url, result: rx });
    }
}

/// The cover URL to download now, if any: the shown player's, when it is
/// fetchable and not already shown, downloading, or known to fail.
fn cover_to_fetch<'a>(
    shown: Option<&'a Player>,
    art_url: Option<&str>,
    fetching_url: Option<&str>,
    failed_url: Option<&str>,
) -> Option<&'a str> {
    let url = shown?.art_url.as_deref()?;
    let known = [art_url, fetching_url, failed_url].contains(&Some(url));
    (fetchable_art_url(url) && !known).then_some(url)
}

/// The cover to draw for the shown player, once it has been downloaded.
fn cover_for(shown: Option<&Player>, art: Option<&Art>) -> Option<Picture> {
    let (player, art) = (shown?, art?);
    if player.art_url.as_deref() != Some(art.url.as_str()) {
        return None;
    }
    let paused = player.status == Status::Paused;
    Some(Picture {
        id: format!("{} paused={paused}", art.url),
        image: Arc::clone(if paused { &art.paused } else { &art.playing }),
    })
}

fn snapshot() -> anyhow::Result<Vec<Player>> {
    let output = Command::new("timeout")
        .arg(PLAYERCTL_TIMEOUT_SECS)
        .arg("playerctl")
        .args(playerctl_args())
        .output()
        .context("failed to run playerctl: is it installed (apt install playerctl)?")?;
    if output.status.code() == Some(TIMED_OUT) {
        bail!("playerctl did not answer within {PLAYERCTL_TIMEOUT_SECS}s: is a player hung?");
    }
    players_from_output(
        output.status.success(),
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

impl Key for NowPlayingKey {
    fn name(&self) -> &'static str {
        "nowplaying"
    }

    fn icon(&self) -> &'static str {
        icon::MUSIC
    }

    fn interval(&self) -> Duration {
        INTERVAL
    }

    fn refresh(&mut self) -> anyhow::Result<()> {
        let players = snapshot()?;
        self.shown = shown_player(&players).cloned();
        self.collect_fetch();
        self.start_fetch_if_needed();
        Ok(())
    }

    fn light(&self) -> Light {
        Light::Clear
    }

    fn picture(&self) -> Option<Picture> {
        cover_for(self.shown.as_ref(), self.art.as_ref())
    }

    fn press(&mut self) {
        let Some(player) = &self.shown else {
            eprintln!("streamdeck-panel: nowplaying: key pressed, nothing to play or pause");
            return;
        };
        let mut command = Command::new("playerctl");
        command.args(["--player", &player.instance, "play-pause"]);
        match spawn_detached(&mut command) {
            Ok(()) => eprintln!(
                "streamdeck-panel: nowplaying: key pressed, play-pause on {}",
                player.instance
            ),
            Err(err) => eprintln!("streamdeck-panel: nowplaying: failed to run playerctl: {err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COVER: &str = "https://i.scdn.co/image/abc";

    fn player(status: Status, art: Option<&str>) -> Player {
        Player {
            instance: "spotify".to_string(),
            status,
            art_url: art.map(String::from),
        }
    }

    fn art(url: &str) -> Art {
        Art {
            url: url.to_string(),
            playing: Arc::new(RgbImage::new(1, 1)),
            paused: Arc::new(RgbImage::new(2, 2)),
        }
    }

    #[test]
    fn fetches_a_new_cover() {
        let shown = player(Status::Playing, Some(COVER));
        assert_eq!(cover_to_fetch(Some(&shown), None, None, None), Some(COVER));
        assert_eq!(
            cover_to_fetch(Some(&shown), Some("https://old"), None, None),
            Some(COVER)
        );
    }

    #[test]
    fn does_not_fetch_a_cover_it_has_is_fetching_or_failed_on() {
        let shown = player(Status::Playing, Some(COVER));
        assert_eq!(cover_to_fetch(Some(&shown), Some(COVER), None, None), None);
        assert_eq!(cover_to_fetch(Some(&shown), None, Some(COVER), None), None);
        assert_eq!(cover_to_fetch(Some(&shown), None, None, Some(COVER)), None);
    }

    #[test]
    fn does_not_fetch_without_a_fetchable_url() {
        assert_eq!(cover_to_fetch(None, None, None, None), None);
        let no_art = player(Status::Playing, None);
        assert_eq!(cover_to_fetch(Some(&no_art), None, None, None), None);
        let http = player(Status::Playing, Some("http://example.com/a.jpg"));
        assert_eq!(cover_to_fetch(Some(&http), None, None, None), None);
    }

    #[test]
    fn shows_the_cover_while_playing_and_the_dim_one_while_paused() {
        let art = art(COVER);
        let playing = cover_for(Some(&player(Status::Playing, Some(COVER))), Some(&art)).unwrap();
        assert_eq!(playing.image.dimensions(), (1, 1));
        let paused = cover_for(Some(&player(Status::Paused, Some(COVER))), Some(&art)).unwrap();
        assert_eq!(paused.image.dimensions(), (2, 2));
        assert_ne!(playing, paused);
    }

    #[test]
    fn shows_no_cover_until_the_current_one_arrives() {
        let shown = player(Status::Playing, Some(COVER));
        assert!(cover_for(Some(&shown), None).is_none());
        assert!(cover_for(Some(&shown), Some(&art("https://previous-track"))).is_none());
    }

    #[test]
    fn shows_no_cover_with_nothing_playing() {
        assert!(cover_for(None, Some(&art(COVER))).is_none());
    }
}
