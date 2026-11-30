//! Probe: open the Stream Deck, paint keys, and log key presses for a while.
use std::sync::Arc;
use std::time::{Duration, Instant};

use elgato_streamdeck::{DeviceStateUpdate, StreamDeck, list_devices, new_hidapi};
use image::{DynamicImage, Rgb, RgbImage};

const LISTEN: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(100);
const BRIGHTNESS: u8 = 60;
const PRESSED: Rgb<u8> = Rgb([255, 255, 255]);

fn idle_color(key: u8) -> Rgb<u8> {
    const PALETTE: [[u8; 3]; 3] = [[0, 0, 160], [0, 120, 0], [160, 0, 0]];
    Rgb(PALETTE[key as usize % PALETTE.len()])
}

fn solid(deck: &StreamDeck, color: Rgb<u8>) -> DynamicImage {
    let (w, h) = deck.kind().key_image_format().size;
    DynamicImage::ImageRgb8(RgbImage::from_pixel(w as u32, h as u32, color))
}

fn paint(deck: &StreamDeck, key: u8, color: Rgb<u8>) -> Result<(), Box<dyn std::error::Error>> {
    deck.set_button_image(key, solid(deck, color))?;
    deck.flush()?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let hid = new_hidapi()?;
    let devices = list_devices(&hid);
    println!("found {} deck(s)", devices.len());
    let (kind, serial) = devices
        .into_iter()
        .next()
        .ok_or("No Stream Deck found: check USB and /dev/hidraw* permissions")?;
    // `get_reader` takes `self: &Arc<Self>`, so the Arc is required even though
    // the deck is only used from this thread.
    #[allow(clippy::arc_with_non_send_sync)]
    let deck = Arc::new(StreamDeck::connect(&hid, kind, &serial)?);
    println!(
        "kind={kind:?} serial={} fw={} keys={}",
        deck.serial_number()?,
        deck.firmware_version()?,
        kind.key_count()
    );

    deck.reset()?;
    deck.set_brightness(BRIGHTNESS)?;
    for key in 0..kind.key_count() {
        deck.set_button_image(key, solid(&deck, idle_color(key)))?;
    }
    deck.flush()?;

    let reader = deck.get_reader();
    println!("press keys within {}s...", LISTEN.as_secs());
    let started = Instant::now();
    while started.elapsed() < LISTEN {
        for update in reader.read(Some(POLL))? {
            match update {
                DeviceStateUpdate::ButtonDown(key) => {
                    println!("key {key} down");
                    paint(&deck, key, PRESSED)?;
                }
                DeviceStateUpdate::ButtonUp(key) => {
                    println!("key {key} up");
                    paint(&deck, key, idle_color(key))?;
                }
                _ => {}
            }
        }
    }
    deck.reset()?;
    println!("closed");
    Ok(())
}
