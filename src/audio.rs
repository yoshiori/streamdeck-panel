//! Move the default audio output off the headphones before a meeting, so the
//! call plays on the display's speakers (PipeWire, through wpctl / pw-metadata).
use std::process::Command;

use anyhow::{Context, bail};

/// The Nothing Headphone (1) over USB. The node name carries the device's
/// serial, so it does not depend on the USB port; only the prefix is matched.
const HEADPHONE_SINK_PREFIX: &str = "alsa_output.usb-Nothing_Tech_Nothing_Headphone";
/// The DELL S3422DWG's speakers over HDMI (the GPU's audio controller).
pub const DISPLAY_SINK: &str = "alsa_output.pci-0000_03_00.1.hdmi-stereo";
/// The PipeWire metadata key WirePlumber follows for the default sink; streams
/// without a fixed target move along when it changes, as with `wpctl set-default`.
const DEFAULT_SINK_KEY: &str = "default.configured.audio.sink";

/// The `node.name` in `wpctl inspect` output (`  * node.name = "..."`).
fn node_name(inspect: &str) -> Option<&str> {
    inspect.lines().find_map(|line| {
        let rest = line
            .trim_start_matches([' ', '*'])
            .strip_prefix("node.name = ")?;
        rest.strip_prefix('"')?.strip_suffix('"')
    })
}

fn is_headphone(sink: &str) -> bool {
    sink.starts_with(HEADPHONE_SINK_PREFIX)
}

/// The value `pw-metadata` takes for a default sink, as JSON.
fn default_sink_value(sink: &str) -> String {
    serde_json::json!({ "name": sink }).to_string()
}

fn default_sink() -> anyhow::Result<String> {
    let output = Command::new("wpctl")
        .args(["inspect", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .context("failed to run wpctl: is PipeWire (wireplumber) installed?")?;
    if !output.status.success() {
        bail!(
            "wpctl inspect failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    node_name(&stdout)
        .map(String::from)
        .context("wpctl inspect printed no node.name for the default sink")
}

fn set_default_sink(sink: &str) -> anyhow::Result<()> {
    // Captured, not inherited: pw-metadata reports even a success on stdout.
    let output = Command::new("pw-metadata")
        .args([
            "0",
            DEFAULT_SINK_KEY,
            &default_sink_value(sink),
            "Spa:String:JSON",
        ])
        .output()
        .context("failed to run pw-metadata: is PipeWire installed?")?;
    if !output.status.success() {
        bail!(
            "pw-metadata could not set the default sink to {sink} ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// Switch the default output to the display when it is the headphones.
/// Returns whether it switched.
pub fn move_off_headphones() -> anyhow::Result<bool> {
    let current = default_sink()?;
    if !is_headphone(&current) {
        return Ok(false);
    }
    set_default_sink(DISPLAY_SINK)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADPHONE: &str =
        "alsa_output.usb-Nothing_Tech_Nothing_Headphone__1__M346062602000892-00.analog-stereo";

    #[test]
    fn reads_the_node_name_from_wpctl_inspect() {
        let inspect = "id 69, type PipeWire:Interface:Node\n    \
                       alsa.card = \"1\"\n  \
                       * node.description = \"Navi 21/23 HDMI/DP Audio Controller\"\n  \
                       * node.name = \"alsa_output.pci-0000_03_00.1.hdmi-stereo\"\n  \
                       * node.nick = \"DELL S3422DWG\"\n";
        assert_eq!(node_name(inspect), Some(DISPLAY_SINK));
    }

    #[test]
    fn no_node_name_is_none() {
        assert_eq!(node_name("id 69\n  * node.nick = \"x\"\n"), None);
    }

    #[test]
    fn recognises_the_headphones_whatever_the_serial() {
        assert!(is_headphone(HEADPHONE));
        assert!(is_headphone(
            "alsa_output.usb-Nothing_Tech_Nothing_Headphone__1__OTHER-00.analog-stereo"
        ));
        assert!(!is_headphone(DISPLAY_SINK));
    }

    #[test]
    fn default_sink_value_is_json_with_the_name() {
        assert_eq!(
            default_sink_value(DISPLAY_SINK),
            r#"{"name":"alsa_output.pci-0000_03_00.1.hdmi-stereo"}"#
        );
    }
}
