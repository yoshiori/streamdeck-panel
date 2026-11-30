# streamdeck-panel

Turn an Elgato Stream Deck (tested with the MK.2) on Linux into a desk-side status and control panel.

## Goals

1. **herdr agent panel** (main goal): one key per [herdr](https://herdr.dev) agent, showing its status
   (working / blocked / done / idle). Blocked agents blink. Pressing a key focuses that agent's tab.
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

## License

MIT
