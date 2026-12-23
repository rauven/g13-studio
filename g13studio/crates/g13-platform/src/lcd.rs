//! The G13's 160×43 monochrome LCD: drawing text into its frame buffer.

use std::sync::OnceLock;

pub const WIDTH: usize = 160;
pub const HEIGHT: usize = 43;

/// A 160×43 1-bit image, one bool per pixel, row by row.
pub struct Canvas {
    px: Vec<bool>,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas { px: vec![false; WIDTH * HEIGHT] }
    }
}

impl Canvas {
    pub fn get(&self, x: usize, y: usize) -> bool {
        x < WIDTH && y < HEIGHT && self.px[y * WIDTH + x]
    }

    pub fn set(&mut self, x: i32, y: i32) {
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            self.px[y as usize * WIDTH + x as usize] = true;
        }
    }

    /// The device frame: each byte is a column of 8 vertical pixels (bit 0 at the
    /// top), 160 columns per band, 6 bands.
    pub fn pack(&self) -> [u8; 960] {
        let mut fb = [0u8; 960];
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                if self.px[y * WIDTH + x] {
                    fb[x + (y / 8) * WIDTH] |= 1 << (y % 8);
                }
            }
        }
        fb
    }

    /// Draw `text` with its top at `top`, horizontally centred at `cx`.
    fn text(&mut self, font: &fontdue::Font, text: &str, px: f32, cx: f32, top: f32) {
        let ascent = font.horizontal_line_metrics(px).map_or(px * 0.8, |m| m.ascent);
        let baseline = top + ascent;
        let mut x = cx - text_width(font, text, px) / 2.0;
        for ch in text.chars() {
            let (m, cov) = font.rasterize(ch, px);
            let gx = (x + m.xmin as f32).round() as i32;
            let gy = (baseline - (m.ymin as f32 + m.height as f32)).round() as i32;
            for row in 0..m.height {
                for col in 0..m.width {
                    if cov[row * m.width + col] >= 110 {
                        self.set(gx + col as i32, gy + row as i32);
                    }
                }
            }
            x += m.advance_width;
        }
    }
}

fn text_width(font: &fontdue::Font, text: &str, px: f32) -> f32 {
    text.chars().map(|c| font.metrics(c, px).advance_width).sum()
}

/// Font files to try for the LCD, best first.
fn font_files() -> Vec<String> {
    if cfg!(target_os = "macos") {
        let dir = "/System/Library/Fonts";
        return vec![format!("{dir}/Supplemental/Arial Bold.ttf"), format!("{dir}/Supplemental/Arial.ttf"), format!("{dir}/Helvetica.ttc")];
    }
    if cfg!(target_os = "android") {
        return ["Roboto-Bold.ttf", "Roboto-Regular.ttf", "DroidSans.ttf"].iter().map(|f| format!("/system/fonts/{f}")).collect();
    }
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    ["segoeuib.ttf", "arialbd.ttf", "segoeui.ttf", "arial.ttf"].iter().map(|f| format!("{dir}\\Fonts\\{f}")).collect()
}

/// A bold system font (Segoe UI, Arial or Roboto); None if none is found.
fn font() -> Option<&'static fontdue::Font> {
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        font_files().iter().find_map(|f| {
            let bytes = std::fs::read(f).ok()?;
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
        })
    })
    .as_ref()
}

/// The default screen: the profile name as large as fits (on two lines if needed)
/// and the bank in the bottom-right corner.
pub fn profile_screen(name: &str, bank: usize) -> Canvas {
    let mut c = Canvas::default();
    let Some(font) = font() else { return c };
    let bank_text = format!("M{}", bank + 1);
    let bank_px = 11.0;
    let ascent = font.horizontal_line_metrics(bank_px).map_or(bank_px * 0.8, |m| m.ascent);
    // Baseline on the last row.
    c.text(font, &bank_text, bank_px, WIDTH as f32 - 3.0 - text_width(font, &bank_text, bank_px) / 2.0,
           HEIGHT as f32 - 1.0 - ascent);
    let max_w = WIDTH as f32 - 6.0;
    let area_h = HEIGHT as f32 - 12.0;
    let name = name.trim();
    for px in [24.0, 21.0, 18.0, 16.0, 14.0] {
        if text_width(font, name, px) <= max_w {
            c.text(font, name, px, WIDTH as f32 / 2.0, (area_h - px) / 2.0);
            return c;
        }
    }
    // Two lines: split at the space that best balances the halves.
    let words: Vec<&str> = name.split_whitespace().collect();
    let px = 13.0;
    let (first, second) = (1..words.len())
        .map(|i| (words[..i].join(" "), words[i..].join(" ")))
        .min_by(|a, b| {
            let wa = text_width(font, &a.0, px).max(text_width(font, &a.1, px));
            let wb = text_width(font, &b.0, px).max(text_width(font, &b.1, px));
            wa.total_cmp(&wb)
        })
        .unwrap_or_else(|| (name.to_string(), String::new()));
    c.text(font, &first, px, WIDTH as f32 / 2.0, 1.0);
    c.text(font, &second, px, WIDTH as f32 / 2.0, 1.0 + px + 1.0);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_top_left_and_bottom_right() {
        let mut c = Canvas::default();
        c.set(0, 0);
        c.set(159, 42);
        let fb = c.pack();
        assert_eq!(fb[0], 1);
        assert_eq!(fb[159 + 5 * 160], 1 << 2);
    }

    #[test]
    fn draws_a_profile_name() {
        let c = profile_screen("World of Warcraft", 0);
        assert!(c.px.iter().filter(|p| **p).count() > 100);
    }
}
