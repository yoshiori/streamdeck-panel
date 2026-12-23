//! Key icons: Material Design Icons glyphs (the same ones the eww bar uses),
//! embedded as SVG and rasterised with resvg so they stay smooth at key size and
//! need no files at runtime.
use anyhow::Context;
use image::{Rgb, RgbImage};
use resvg::{tiny_skia, usvg};

/// `robot-outline`, the eww bar's AI-time glyph.
pub const ROBOT: &str = include_str!("../assets/robot-outline.svg");
/// `seat-passenger`, for the stand key while the desk is down.
pub const SITTING: &str = include_str!("../assets/seat-passenger.svg");
/// `human-male`, for the stand key while the desk is up.
pub const STANDING: &str = include_str!("../assets/human-male.svg");
/// `link-off`, for the stand key while stand-coach cannot reach the desk.
pub const LINK_OFF: &str = include_str!("../assets/link-off.svg");
/// `calendar-outline`, the eww bar's next-meeting glyph.
pub const CALENDAR: &str = include_str!("../assets/calendar-outline.svg");
/// `source-pull`, for my pull requests (the bar has no PR glyph).
pub const PULL: &str = include_str!("../assets/source-pull.svg");
/// `music-note-outline`, shown by the now-playing key while nothing plays.
pub const MUSIC: &str = include_str!("../assets/music-note-outline.svg");
/// `bike`, for the pedal challenge (MDI has no `bike-outline`).
pub const BIKE: &str = include_str!("../assets/bike.svg");
/// Share of the key's shorter side the icon spans.
const ICON_SCALE: f32 = 0.78;
/// Sub-pixel offsets (added to the shadow offset) stamped to soften the shadow edge.
const SHADOW_STAMPS: [(f32, f32); 4] = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)];

/// A soft drop shadow drawn under the icon, offset down and to the right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub color: Rgb<u8>,
    /// Overall opacity of the shadow, 0.0..=1.0.
    pub opacity: f32,
    /// Offset in pixels.
    pub offset: f32,
}

pub fn render_icon(
    svg: &str,
    width: u32,
    height: u32,
    background: Rgb<u8>,
    foreground: Rgb<u8>,
    shadow: Option<Shadow>,
) -> anyhow::Result<RgbImage> {
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .with_context(|| format!("cannot allocate a {width}x{height} key image"))?;
    let Rgb([br, bg, bb]) = background;
    pixmap.fill(tiny_skia::Color::from_rgba8(br, bg, bb, 255));

    let icon = glyph(svg, foreground, 1.0)?;
    let size = icon.size();
    let scale = width.min(height) as f32 * ICON_SCALE / size.width().max(size.height());
    let dx = (width as f32 - size.width() * scale) / 2.0;
    let dy = (height as f32 - size.height() * scale) / 2.0;
    let place = |ox: f32, oy: f32| {
        tiny_skia::Transform::from_scale(scale, scale).post_translate(dx + ox, dy + oy)
    };

    if let Some(shadow) = shadow {
        // Stamp the shadow at a few sub-offsets so its edge looks blurred rather
        // than like a hard duplicate. Each stamp's opacity is chosen so the
        // overlapping stamps add up to `shadow.opacity`.
        let stamp_opacity = 1.0 - (1.0 - shadow.opacity).powf(1.0 / SHADOW_STAMPS.len() as f32);
        let stamp = glyph(svg, shadow.color, stamp_opacity)?;
        for (sx, sy) in SHADOW_STAMPS {
            let transform = place(shadow.offset + sx, shadow.offset + sy);
            resvg::render(&stamp, transform, &mut pixmap.as_mut());
        }
    }
    resvg::render(&icon, place(0.0, 0.0), &mut pixmap.as_mut());

    // The background is opaque, so the premultiplied RGBA bytes are plain RGB.
    let rgb: Vec<u8> = pixmap
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|px| [px[0], px[1], px[2]])
        .collect();
    RgbImage::from_raw(width, height, rgb).context("key image buffer has the wrong size")
}

/// `svg` filled with `color` at `opacity`.
fn glyph(svg: &str, color: Rgb<u8>, opacity: f32) -> anyhow::Result<usvg::Tree> {
    let Rgb([r, g, b]) = color;
    // The path has no fill of its own, so a root fill colors the whole glyph.
    let svg = svg.replacen(
        "<svg ",
        &format!("<svg fill=\"#{r:02x}{g:02x}{b:02x}\" fill-opacity=\"{opacity}\" "),
        1,
    );
    usvg::Tree::from_str(&svg, &usvg::Options::default())
        .context("embedded icon SVG failed to parse")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u32 = 72;
    const BG: Rgb<u8> = Rgb([0, 255, 160]);
    const FG: Rgb<u8> = Rgb([10, 20, 30]);

    #[test]
    fn has_key_size_and_background_corners() {
        let img = render_icon(ROBOT, SIZE, SIZE, BG, FG, None).unwrap();
        assert_eq!(img.dimensions(), (SIZE, SIZE));
        for (x, y) in [(0, 0), (SIZE - 1, 0), (0, SIZE - 1), (SIZE - 1, SIZE - 1)] {
            assert_eq!(*img.get_pixel(x, y), BG, "corner ({x},{y})");
        }
    }

    #[test]
    fn draws_the_robot_in_foreground() {
        let img = render_icon(ROBOT, SIZE, SIZE, BG, FG, None).unwrap();
        let fg = img.pixels().filter(|p| **p == FG).count();
        assert!(fg > 300, "robot outline should be drawn: {fg} pixels");
    }

    #[test]
    fn foreground_color_is_applied() {
        let red = Rgb([255, 0, 0]);
        let img = render_icon(ROBOT, SIZE, SIZE, BG, red, None).unwrap();
        assert!(img.pixels().any(|p| *p == red));
        assert!(
            !img.pixels().any(|p| *p == Rgb([0, 0, 0])),
            "default black fill leaked"
        );
    }

    const SHADOW: Shadow = Shadow {
        color: Rgb([0, 0, 0]),
        opacity: 0.5,
        offset: 2.0,
    };

    fn luma(p: &Rgb<u8>) -> u32 {
        p.0.iter().map(|c| u32::from(*c)).sum()
    }

    /// With a white icon on green, only a dark shadow can make pixels darker than the background.
    fn darker_than_background(img: &RgbImage, bg: Rgb<u8>) -> usize {
        img.pixels().filter(|p| luma(p) < luma(&bg)).count()
    }

    #[test]
    fn shadow_darkens_pixels_next_to_the_robot() {
        let (bg, white) = (Rgb([57, 255, 20]), Rgb([255, 255, 255]));
        let plain = render_icon(ROBOT, SIZE, SIZE, bg, white, None).unwrap();
        let shaded = render_icon(ROBOT, SIZE, SIZE, bg, white, Some(SHADOW)).unwrap();
        assert_eq!(darker_than_background(&plain, bg), 0);
        assert!(darker_than_background(&shaded, bg) > 50);
    }

    #[test]
    fn shadow_keeps_corners_and_icon_color() {
        let (bg, white) = (Rgb([57, 255, 20]), Rgb([255, 255, 255]));
        let img = render_icon(ROBOT, SIZE, SIZE, bg, white, Some(SHADOW)).unwrap();
        assert_eq!(*img.get_pixel(0, 0), bg);
        assert_eq!(*img.get_pixel(SIZE - 1, SIZE - 1), bg);
        assert!(img.pixels().filter(|p| **p == white).count() > 300);
    }

    #[test]
    fn small_keys_still_render() {
        let img = render_icon(ROBOT, 10, 10, BG, FG, None).unwrap();
        assert_eq!(img.dimensions(), (10, 10));
    }

    #[test]
    fn every_embedded_icon_renders() {
        for svg in [
            ROBOT, SITTING, STANDING, LINK_OFF, CALENDAR, PULL, MUSIC, BIKE,
        ] {
            let img = render_icon(svg, SIZE, SIZE, BG, FG, None).unwrap();
            assert!(img.pixels().filter(|p| **p == FG).count() > 100);
        }
    }

    #[test]
    fn different_icons_draw_different_shapes() {
        let sitting = render_icon(SITTING, SIZE, SIZE, BG, FG, None).unwrap();
        let standing = render_icon(STANDING, SIZE, SIZE, BG, FG, None).unwrap();
        assert_ne!(sitting, standing);
    }
}
