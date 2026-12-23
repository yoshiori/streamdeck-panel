# streamdeck-panel

Turn an Elgato Stream Deck (tested with the MK.2) on Linux into a desk-side status and control panel.

## Goals

1. **herdr reply notifier** (main goal): while looking at something other than
   [herdr](https://herdr.dev) (e.g. a browser), one key lights up when an agent is waiting for
   a reply. Pressing it switches i3 to the herdr window and jumps to that agent's pane.
2. CPU temperature (k10temp Tctl).
3. Progress of long-running batch jobs.
4. Now playing (cover art, play/pause).
5. One-press actions (power profile, standing desk, ...).

## Requirements

- Linux with a Stream Deck connected over USB
- Read/write access to the device's `/dev/hidraw*` node (systemd's `uaccess` usually grants this to the logged-in user)
- Build-time: Rust toolchain and `libudev-dev`

```bash
sudo apt install libudev-dev
```

`libudev-dev` is required because `elgato-streamdeck` builds `hidapi` with its default
`linux-static-hidraw` backend, which needs `libudev.pc`. At runtime only `libudev.so.1` is needed.

## Usage

Check that the device can be opened, drawn on, and read:

```bash
cargo run --release --example probe
```

Every key is painted, pressed keys turn white, and key events are printed for 60 seconds.

Run the reply notifier (herdr must be running, `herdr` and `i3-msg` must be on `PATH`):

```bash
cargo run --release
```

Every key shows an icon; its background tells the state: black = nothing needs you,
orange = something does, gray = the key's data source cannot be reached. The herdr agent key
uses herdr's own colors instead of orange: red = an agent is blocked, pale teal = an agent is done.
Ctrl-C or SIGTERM clears the keys.

| Key | Icon | Orange when | Press |
| --- | --- | --- | --- |
| 0 (top-left) | robot | a herdr agent waits for you, in herdr's dracula colors: red when one is `blocked` on a question or permission prompt (this wins), pale teal when one is `done` with a turn you have not looked at yet | focuses the herdr window in i3 (X11 class `com.mitchellh.ghostty`) and runs `herdr agent focus` on a waiting agent; pressing again moves to the next one, in sidebar order |
| 1 | seat-passenger while the desk is down, human-male while it is up (`desk_up`), link-off on gray while stand-coach cannot read the desk's height (`desk_lost`) | stand-coach (my own sitting coach, from my dotfiles) says you have sat too long (`too_long` in `~/.config/stand-coach/stand-coach.py bar`) | moves the desk the other way at once (`stand-coach.py stand` / `sit`, no dialog). A press within 20 seconds of that stops it instead (`desk stop`, from [smart-standing-desk](https://github.com/yoshiori/smart-standing-desk), must be on `PATH`), and so do presses in the 3 seconds after a stop. Does nothing while stand-coach cannot tell where the desk is |
| 2 | calendar-outline | the next meeting starts within ten minutes (`"state": "imminent"` from the eww bar's `~/.config/eww/scripts/next-meeting.py`, from my dotfiles) | first moves the default audio output from the Nothing Headphone (1) to the display (HDMI) if the headphones are the default, then opens the meeting's Meet link (`"url"`, https only) with `xdg-open` (the link names the calendar account as `authuser`, so the default browser can route work meetings to a work profile), and brings the window titled `Meet - …` to the front in i3, waiting up to 15 seconds for it |
| 3 | source-pull | someone asks for my review on an open PR (any org, from `gh api graphql`: `user-review-requested:@me`, so direct requests only, not team ones). Drafts and PRs opened by bots (Renovate, Dependabot) never count | opens it in the browser with `xdg-open` and brings its window (titled `… · Pull Request #N · owner/repo`) to the front in i3, waiting up to 15 seconds; pressing again moves to the next one |
| 5 (second row, left) | music-note-outline | never: it shows the cover of what is playing (from `playerctl`, Vivaldi excluded) over the whole key, dimmed while paused, and the music note when nothing plays | runs `playerctl --player <that player> play-pause` |
| 6 (second row, below the stand key) | bike | never: it shows a pedal challenge from pedal-challenge (my own desk-bike coach, from my dotfiles: pedal for ten minutes, or a countdown and then a cover over the screen when the cadence drops). While one runs the background tells its phase (gray = waiting for the pedalling to start, green = running, orange = countdown, red = screen covered, bright green = done) and a bar along the bottom edge fills with its progress; with no challenge the key is the plain black icon | starts a challenge (`~/.config/pedal-challenge/pedal-challenge.py --start`) when none runs; holding the key for 2 seconds gives up the running one (`--give-up`) |

herdr is polled every second, stand-coach every 30 seconds and the next meeting every minute
(the last two as the eww bar does). For 30 seconds after a press of the stand key, stand-coach
is polled every 3 seconds, so the icon soon follows the desk. GitHub is asked every 2 minutes
on a background thread, with a 30-second timeout, so a slow API never delays key presses;
`gh` must be logged in.
pedal-challenge's status (`$XDG_RUNTIME_DIR/pedal-challenge/status.json`, ignored once it is
5 seconds old) is read every second. playerctl is asked every 2 seconds; covers (https or file
URLs only) are downloaded with `curl` on a background thread.
Key positions and colors are constants at the top of `src/main.rs`; each key lives in `src/keys/`.

## Autostart (systemd user unit)

```bash
cargo install --path .
cp systemd/streamdeck-panel.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now streamdeck-panel.service
journalctl --user -u streamdeck-panel -f   # logs, including key presses
```

The unit expects the binary at `~/.cargo/bin/streamdeck-panel` and `herdr` and `desk` in `~/.local/bin`
(adjust `ExecStart` / `Environment=PATH` otherwise). Only one program can open the Stream Deck,
so stop the service before running `cargo run` or the probe example.

## Icon guidelines

Keep every key looking like part of one set:

- Use [Material Design Icons](https://pictogrammers.com/library/mdi/) only, preferring the
  `-outline` variants. Do not mix in other icon sets or filled variants.
- Draw the glyph in white, at the same size and padding on every key. Add the drop shadow
  (black, 45% opacity, 2px) only on bright backgrounds.
- The background color means state, the same on every key: black = normal,
  orange = needs attention, gray = data source unreachable. Do not use it for categories.
- Exception: the herdr agent key uses herdr's status colors (red = blocked, pale teal = done,
  with a dark icon on the teal), so the key and the herdr sidebar agree. They are copied from
  herdr's dracula theme in `src/main.rs`; change them there if the herdr theme changes.
- Exception: the PR key lights in GitHub's review-pending yellow (#D29922) instead of orange,
  so a review request is told apart from the other keys at a glance.
- Store the SVG under `assets/` and render it with resvg (see `src/icon.rs`).
- Exception: a key that shows content itself (the now-playing cover) may fill the key with that
  picture. With nothing to show, it falls back to its MDI icon on the normal background.
- Exception: the pedal key colors its background by the challenge's phase and draws a progress
  bar along the bottom edge (see `src/pedal.rs`). With no challenge it is the normal black key.
  Its waiting gray is lighter than the unreachable gray and keeps the icon white.
  MDI has no `bike-outline`, so it uses the filled `bike`.
- Exception: the stand key uses the filled `seat-passenger` and `human-male`, which MDI has no
  outline versions of.

## License

MIT

The icons in `assets/` are from [Material Design Icons](https://github.com/Templarian/MaterialDesign)
by Pictogrammers, licensed under the Apache License 2.0.
