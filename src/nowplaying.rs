//! What is playing, read from playerctl (MPRIS), and the album art to show for it.
use std::io::Cursor;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, bail};
use image::imageops::{self, FilterType};
use image::{ImageReader, RgbImage};

/// Players the key ignores. Vivaldi plays YouTube, whose "art" is a video
/// thumbnail rather than a cover (pixoo-nowplaying excludes it too).
pub const EXCLUDED_PLAYERS: &[&str] = &["vivaldi"];
/// playerctl does not expand `\t` in a format, so the Rust literal passes a real tab.
const FORMAT: &str = "{{playerInstance}}\t{{status}}\t{{mpris:artUrl}}";
/// What playerctl prints on stderr (with a failing exit) when no player is on
/// the bus. That is a normal state, not an error.
const NO_PLAYERS_MESSAGE: &str = "No players found";
/// Album art is fetched only from these schemes: streaming services' CDNs
/// (https) and players' local caches (file).
const ART_SCHEMES: &[&str] = &["https://", "file://"];
const ART_FETCH_TIMEOUT: Duration = Duration::from_secs(10);
/// Covers are a few hundred KB; anything far larger is not a cover.
const ART_MAX_BYTES: &str = "10M";
/// Brightness kept while paused, so a paused cover reads as "stopped" at a glance.
const PAUSED_BRIGHTNESS: f32 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    /// The name `playerctl -p` takes, e.g. `spotify` or `chromium.instance123`.
    pub instance: String,
    pub status: Status,
    pub art_url: Option<String>,
}

/// Arguments for one `playerctl` snapshot of every player on the bus.
pub fn playerctl_args() -> Vec<String> {
    vec![
        format!("--ignore-player={}", EXCLUDED_PLAYERS.join(",")),
        "--all-players".to_string(),
        "metadata".to_string(),
        "--format".to_string(),
        FORMAT.to_string(),
    ]
}

/// The players in a playerctl snapshot; none when playerctl found no player.
pub fn players_from_output(
    success: bool,
    stdout: &str,
    stderr: &str,
) -> anyhow::Result<Vec<Player>> {
    if !success {
        if stderr.contains(NO_PLAYERS_MESSAGE) {
            return Ok(Vec::new());
        }
        bail!("playerctl failed: {}", stderr.trim());
    }
    parse_players(stdout)
}

fn parse_players(stdout: &str) -> anyhow::Result<Vec<Player>> {
    stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(parse_player)
        .collect()
}

fn parse_player(line: &str) -> anyhow::Result<Player> {
    let mut fields = line.split('\t');
    let (Some(instance), Some(status)) = (fields.next(), fields.next()) else {
        bail!("unexpected playerctl line (want instance, status, artUrl): {line:?}");
    };
    let status = match status {
        "Playing" => Status::Playing,
        "Paused" => Status::Paused,
        _ => Status::Stopped,
    };
    let art_url = fields
        .next()
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(String::from);
    Ok(Player {
        instance: instance.to_string(),
        status,
        art_url,
    })
}

/// The player the key shows: the first one playing, else the first one paused.
/// A playing player wins so that a paused browser tab never hides the music.
pub fn shown_player(players: &[Player]) -> Option<&Player> {
    players
        .iter()
        .find(|p| p.status == Status::Playing)
        .or_else(|| players.iter().find(|p| p.status == Status::Paused))
}

/// Whether the art URL uses a scheme the key fetches (an allow-list).
pub fn fetchable_art_url(url: &str) -> bool {
    ART_SCHEMES.iter().any(|scheme| url.starts_with(scheme))
}

/// Download (https) or read (file) the art with curl, which also decodes
/// percent-escapes in file URLs.
pub fn fetch_art(url: &str) -> anyhow::Result<Vec<u8>> {
    if !fetchable_art_url(url) {
        bail!("refusing to fetch album art from {url:?}: only https:// and file:// are allowed");
    }
    let output = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--proto",
            "=https,file",
        ])
        .args(["--max-time", &ART_FETCH_TIMEOUT.as_secs().to_string()])
        .args(["--max-filesize", ART_MAX_BYTES, "--"])
        .arg(url)
        .output()
        .context("failed to run curl: is it installed?")?;
    if !output.status.success() {
        bail!(
            "failed to fetch album art {url} ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

/// Decode a cover, crop it to a centered square and scale it to `size`.
pub fn art_image(bytes: &[u8], size: u32) -> anyhow::Result<RgbImage> {
    let decoded = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .context("failed to read album art")?
        .decode()
        .context("failed to decode album art (not a JPEG or PNG?)")?
        .to_rgb8();
    let side = decoded.width().min(decoded.height());
    let x = (decoded.width() - side) / 2;
    let y = (decoded.height() - side) / 2;
    let square = imageops::crop_imm(&decoded, x, y, side, side).to_image();
    Ok(imageops::resize(&square, size, size, FilterType::Triangle))
}

/// The cover as shown while paused.
pub fn paused_image(art: &RgbImage) -> RgbImage {
    let mut dimmed = art.clone();
    for pixel in dimmed.pixels_mut() {
        for channel in pixel.0.iter_mut() {
            *channel = (f32::from(*channel) * PAUSED_BRIGHTNESS).round() as u8;
        }
    }
    dimmed
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgb};

    use super::*;

    fn player(instance: &str, status: Status, art: Option<&str>) -> Player {
        Player {
            instance: instance.to_string(),
            status,
            art_url: art.map(String::from),
        }
    }

    #[test]
    fn args_ignore_excluded_players_and_ask_every_player() {
        let args = playerctl_args();
        assert_eq!(args[0], "--ignore-player=vivaldi");
        assert!(args.contains(&"--all-players".to_string()));
        assert!(args.last().unwrap().contains('\t'));
    }

    #[test]
    fn parses_one_player_per_line() {
        let stdout = "spotify\tPlaying\thttps://i.scdn.co/image/abc\n\
                      chromium.instance42\tPaused\t\n";
        assert_eq!(
            players_from_output(true, stdout, "").unwrap(),
            vec![
                player(
                    "spotify",
                    Status::Playing,
                    Some("https://i.scdn.co/image/abc")
                ),
                player("chromium.instance42", Status::Paused, None),
            ]
        );
    }

    #[test]
    fn a_missing_art_field_is_no_art() {
        let players = players_from_output(true, "mpv\tStopped\n", "").unwrap();
        assert_eq!(players, vec![player("mpv", Status::Stopped, None)]);
    }

    #[test]
    fn no_players_is_an_empty_list_not_an_error() {
        let players = players_from_output(false, "", "No players found\n").unwrap();
        assert!(players.is_empty());
    }

    #[test]
    fn other_failures_are_errors() {
        let err = players_from_output(false, "", "Could not connect to bus").unwrap_err();
        assert!(err.to_string().contains("Could not connect to bus"));
    }

    #[test]
    fn a_line_without_a_status_is_an_error() {
        assert!(players_from_output(true, "spotify\n", "").is_err());
    }

    #[test]
    fn shows_a_playing_player_over_an_earlier_paused_one() {
        let players = [
            player("chromium", Status::Paused, None),
            player("spotify", Status::Playing, Some("https://a")),
        ];
        assert_eq!(shown_player(&players).unwrap().instance, "spotify");
    }

    #[test]
    fn shows_a_paused_player_when_none_plays() {
        let players = [
            player("mpv", Status::Stopped, None),
            player("spotify", Status::Paused, Some("https://a")),
        ];
        assert_eq!(shown_player(&players).unwrap().instance, "spotify");
    }

    #[test]
    fn shows_nothing_when_every_player_is_stopped() {
        assert!(shown_player(&[player("mpv", Status::Stopped, None)]).is_none());
        assert!(shown_player(&[]).is_none());
    }

    #[test]
    fn fetches_only_https_and_file_art() {
        assert!(fetchable_art_url("https://i.scdn.co/image/abc"));
        assert!(fetchable_art_url("file:///tmp/cover.png"));
        assert!(!fetchable_art_url("http://example.com/a.jpg"));
        assert!(!fetchable_art_url("ftp://example.com/a.jpg"));
        assert!(!fetchable_art_url("-o/tmp/x"));
    }

    #[test]
    fn fetch_refuses_a_disallowed_url_without_running_curl() {
        assert!(fetch_art("http://example.com/a.jpg").is_err());
    }

    fn png(width: u32, height: u32, fill: impl Fn(u32, u32) -> Rgb<u8>) -> Vec<u8> {
        let img = RgbImage::from_fn(width, height, fill);
        let mut bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn art_is_cropped_to_a_centered_square_and_scaled() {
        // A wide cover: red bands on the left and right, blue in the middle square.
        let blue = Rgb([0, 0, 255]);
        let bytes = png(300, 100, |x, _| {
            if (100..200).contains(&x) {
                blue
            } else {
                Rgb([255, 0, 0])
            }
        });
        let art = art_image(&bytes, 72).unwrap();
        assert_eq!(art.dimensions(), (72, 72));
        assert_eq!(*art.get_pixel(0, 36), blue);
        assert_eq!(*art.get_pixel(71, 36), blue);
    }

    #[test]
    fn undecodable_art_is_an_error() {
        assert!(art_image(b"not an image", 72).is_err());
    }

    #[test]
    fn paused_art_is_darker() {
        let art = RgbImage::from_pixel(2, 2, Rgb([200, 100, 0]));
        assert_eq!(*paused_image(&art).get_pixel(0, 0), Rgb([80, 40, 0]));
    }
}
