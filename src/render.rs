//! Draw a [`KeyVisual`] into a key-sized image using the built-in 8x8 bitmap font,
//! so the binary needs no font files at runtime.
use font8x8::{BASIC_FONTS, UnicodeFonts};
use image::{Rgb, RgbImage};

use crate::panel::{KeyVisual, TEXT_DIM};

const GLYPH: u32 = 8;
const BLACK: Rgb<u8> = Rgb([0, 0, 0]);
const NUMBER_MAX_SCALE: u32 = 4;
const OVERFLOW_MAX_SCALE: u32 = 3;
const LABEL_SCALE: u32 = 1;
const MARGIN: u32 = 4;
/// font8x8's basic set only covers ASCII; anything else is drawn as this.
const PLACEHOLDER: char = '?';

pub fn render(visual: &KeyVisual, width: u32, height: u32) -> RgbImage {
    match visual {
        KeyVisual::Blank => RgbImage::from_pixel(width, height, BLACK),
        KeyVisual::Agent {
            number,
            label,
            background,
            foreground,
        } => {
            let mut img = RgbImage::from_pixel(width, height, *background);
            let scale = fit_scale(number, width, NUMBER_MAX_SCALE);
            draw_centered(&mut img, number, height / 8, scale, *foreground);
            let label = truncate(label, ((width - MARGIN) / (GLYPH * LABEL_SCALE)) as usize);
            let label_y = height - GLYPH * LABEL_SCALE - height / 8;
            draw_centered(&mut img, &label, label_y, LABEL_SCALE, *foreground);
            img
        }
        KeyVisual::Overflow { hidden } => {
            let mut img = RgbImage::from_pixel(width, height, BLACK);
            let text = format!("+{hidden}");
            let scale = fit_scale(&text, width, OVERFLOW_MAX_SCALE);
            let y = height.saturating_sub(GLYPH * scale) / 2;
            draw_centered(&mut img, &text, y, scale, TEXT_DIM);
            img
        }
    }
}

/// Largest scale (up to `max`) at which `text` fits horizontally inside the margins.
fn fit_scale(text: &str, width: u32, max: u32) -> u32 {
    let chars = text.chars().count().max(1) as u32;
    (width.saturating_sub(MARGIN) / (chars * GLYPH)).clamp(1, max)
}

fn truncate(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

fn draw_centered(img: &mut RgbImage, text: &str, y: u32, scale: u32, color: Rgb<u8>) {
    let text_width = text.chars().count() as u32 * GLYPH * scale;
    let x = img.width().saturating_sub(text_width) / 2;
    for (i, ch) in text.chars().enumerate() {
        draw_glyph(img, ch, x + i as u32 * GLYPH * scale, y, scale, color);
    }
}

fn draw_glyph(img: &mut RgbImage, ch: char, x0: u32, y0: u32, scale: u32, color: Rgb<u8>) {
    let Some(rows) = BASIC_FONTS.get(ch).or_else(|| BASIC_FONTS.get(PLACEHOLDER)) else {
        return;
    };
    for (row, bits) in rows.iter().enumerate() {
        for col in 0..GLYPH {
            // font8x8 stores the leftmost pixel in the least significant bit.
            if bits & (1 << col) == 0 {
                continue;
            }
            for dy in 0..scale {
                for dx in 0..scale {
                    let (x, y) = (x0 + col * scale + dx, y0 + row as u32 * scale + dy);
                    if x < img.width() && y < img.height() {
                        img.put_pixel(x, y, color);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::{TEXT, WORKING};

    const SIZE: u32 = 72;

    fn agent_visual(number: &str, label: &str) -> KeyVisual {
        KeyVisual::Agent {
            number: number.into(),
            label: label.into(),
            background: WORKING,
            foreground: TEXT,
        }
    }

    fn count(img: &RgbImage, color: Rgb<u8>) -> usize {
        img.pixels().filter(|p| **p == color).count()
    }

    #[test]
    fn blank_is_all_black() {
        let img = render(&KeyVisual::Blank, SIZE, SIZE);
        assert_eq!(img.dimensions(), (SIZE, SIZE));
        assert_eq!(count(&img, Rgb([0, 0, 0])), (SIZE * SIZE) as usize);
    }

    #[test]
    fn agent_has_background_and_text() {
        let img = render(&agent_visual("3", "cycling"), SIZE, SIZE);
        assert_eq!(*img.get_pixel(0, 0), WORKING);
        assert!(count(&img, TEXT) > 0, "text pixels should be drawn");
    }

    #[test]
    fn long_labels_do_not_panic_or_overflow() {
        let img = render(
            &agent_visual("123", "a-very-long-workspace-name"),
            SIZE,
            SIZE,
        );
        assert_eq!(img.dimensions(), (SIZE, SIZE));
        assert_eq!(*img.get_pixel(SIZE - 1, SIZE - 1), WORKING);
    }

    #[test]
    fn non_ascii_labels_are_drawn_with_placeholder() {
        let img = render(&agent_visual("1", "日本語"), SIZE, SIZE);
        assert!(count(&img, TEXT) > 0);
    }

    #[test]
    fn overflow_draws_count() {
        let img = render(&KeyVisual::Overflow { hidden: 4 }, SIZE, SIZE);
        assert!(img.pixels().any(|p| *p != Rgb([0, 0, 0])));
    }
}
