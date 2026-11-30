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

- The top-left key always shows a robot icon; its background tells the state:
  - black: no agent needs you
  - orange: an agent is waiting for you — `blocked` on a question or permission prompt,
    or `done` with a turn you have not looked at yet
  - gray: herdr cannot be reached
- Pressing it focuses the herdr terminal window in i3 (X11 class `com.mitchellh.ghostty`) and
  runs `herdr agent focus` on a waiting agent. Pressing again moves to the next waiting agent,
  in sidebar order. With nobody waiting, it only switches to the herdr window.
- The state is refreshed every second; Ctrl-C or SIGTERM clears the key.

The key, color and window class are constants at the top of `src/main.rs`.

## Autostart (systemd user unit)

```bash
cargo install --path .
cp systemd/streamdeck-panel.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now streamdeck-panel.service
journalctl --user -u streamdeck-panel -f   # logs, including key presses
```

The unit expects the binary at `~/.cargo/bin/streamdeck-panel` and `herdr` in `~/.local/bin`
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
- Store the SVG under `assets/` and render it with resvg (see `src/icon.rs`).

## License

MIT

`assets/robot-outline.svg` is from [Material Design Icons](https://github.com/Templarian/MaterialDesign)
by Pictogrammers, licensed under the Apache License 2.0.
