//! Ultra-cheap album-art accent extractor for the SekaiPop UI.
//!
//! Samples at most ~1024 strided pixels from a raw RGBA buffer, buckets
//! chromatic hues into 12 weighted bins and resolves the dominant hue into a
//! harmonious three-stop plate pair (`top` / `bot` / `glow`).

use iced::Color;

use crate::sekai::SekaiPalette;

const MAX_SAMPLES: usize = 1024;
const HUE_BINS: usize = 12;
/// Total chromatic weight below this means the cover is effectively monochrome.
const CHROMA_WEIGHT_FLOOR: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlbumAccent {
    pub top: Color,
    pub bot: Color,
    pub glow: Color,
}

/// Extract a harmonious accent from a raw RGBA buffer.
///
/// Returns `None` when the buffer is empty or too desaturated (grayscale art).
pub fn extract_album_accent_rgba(rgba: &[u8], width: u32, height: u32) -> Option<AlbumAccent> {
    if width == 0 || height == 0 || rgba.is_empty() {
        return None;
    }
    let total = width as usize * height as usize;
    let step = total.div_ceil(MAX_SAMPLES).max(1);

    let mut sin = [0.0f64; HUE_BINS];
    let mut cos = [0.0f64; HUE_BINS];
    let mut sat = [0.0f64; HUE_BINS];
    let mut weight = [0.0f64; HUE_BINS];
    let mut chroma = 0.0f64;

    for i in (0..total).step_by(step) {
        let p = i * 4;
        if p + 3 >= rgba.len() {
            break;
        }
        let a = rgba[p + 3];
        if a < 128 {
            continue;
        }
        let r = rgba[p] as f32 / 255.0;
        let g = rgba[p + 1] as f32 / 255.0;
        let b = rgba[p + 2] as f32 / 255.0;
        let l = luminance(r, g, b);
        if !(0.12..=0.90).contains(&l) {
            continue; // near-black / near-white carry no hue signal
        }
        let s = saturation(r, g, b);
        if s < 0.08 {
            continue;
        }
        let w = (s as f64).powf(1.6) * (1.0 - (l as f64 - 0.5).abs() * 1.4).max(0.15);
        let h_deg = hue_degrees(r, g, b);
        let rad = hue_radians(h_deg);
        let bin = hue_bin(h_deg);
        sin[bin] += (rad as f64).sin() * w;
        cos[bin] += (rad as f64).cos() * w;
        sat[bin] += s as f64 * w;
        weight[bin] += w;
        chroma += w;
    }

    if chroma < CHROMA_WEIGHT_FLOOR as f64 {
        return None; // grayscale / monochrome cover
    }

    // Dominant weighted bin, then the circular mean hue inside it.
    let best = weight
        .iter()
        .enumerate()
        .max_by(|(_, wx), (_, wy)| wx.total_cmp(wy))
        .map(|(i, _)| i)
        .unwrap_or(0);
    if weight[best] <= 0.0 {
        return None;
    }
    let deg = (sin[best].atan2(cos[best])).to_degrees().rem_euclid(360.0) as f32;
    let avg_sat = (sat[best] / weight[best]) as f32;
    Some(AlbumAccent {
        top: hsl(deg, avg_sat.clamp(0.42, 0.72), 0.72),
        bot: hsl(deg, avg_sat.clamp(0.48, 0.78), 0.54),
        glow: hsl(deg, avg_sat.clamp(0.55, 0.85), 0.62),
    })
}

/// Load an image file and extract its accent, downscaled to at most 48x48.
pub fn extract_album_accent_path(path: &str) -> Option<AlbumAccent> {
    let decoded = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let tw = decoded.width().clamp(1, 48);
    let th = decoded.height().clamp(1, 48);
    let thumb = image::imageops::resize(&decoded, tw, th, image::imageops::FilterType::Nearest);
    extract_album_accent_rgba(thumb.as_raw(), tw, th)
}

/// Resolve the plate stops for a media card, with monochrome and Spotify overrides.
pub fn media_plate_colors(
    accent: Option<AlbumAccent>,
    is_mono: bool,
    is_spotify: bool,
    c: SekaiPalette,
) -> (Color, Color, Color) {
    if is_mono {
        (c.surface_hover, c.chip_fill, c.accent_mint)
    } else if let Some(a) = accent {
        (a.top, a.bot, a.glow)
    } else if is_spotify {
        (c.peach_top, c.peach_bot, c.peach_top)
    } else {
        (c.accent_mint, c.accent_cyan, c.accent_mint)
    }
}

fn luminance(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn saturation(r: f32, g: f32, b: f32) -> f32 {
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    let delta = hi - lo;
    if delta <= 1e-5 {
        return 0.0;
    }
    let l = (hi + lo) * 0.5;
    let denom = if l <= 0.5 { hi + lo } else { 2.0 - hi - lo };
    if denom <= 1e-5 {
        0.0
    } else {
        (delta / denom).clamp(0.0, 1.0)
    }
}

fn hue_degrees(r: f32, g: f32, b: f32) -> f32 {
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    if hi == lo {
        0.0
    } else if hi == r {
        60.0 * (g - b) / (hi - lo)
    } else if hi == g {
        120.0 + 60.0 * (b - r) / (hi - lo)
    } else {
        240.0 + 60.0 * (r - g) / (hi - lo)
    }
}

fn hue_bin(deg: f32) -> usize {
    (deg.rem_euclid(360.0) as usize) / 30 % HUE_BINS
}

fn hue_radians(deg: f32) -> f32 {
    deg * std::f32::consts::PI / 180.0
}

/// HSL -> RGB, standard branchless sector math.
fn hsl(h: f32, s: f32, l: f32) -> Color {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    Color::from_rgb(r + m, g + m, b + m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        rgba.iter().copied().cycle().take((w * h * 4) as usize).collect()
    }

    fn test_palette() -> SekaiPalette {
        let c = Color::from_rgb(0.1, 0.1, 0.12);
        SekaiPalette {
            surface: c,
            surface_hover: c,
            surface_tile: c,
            surface_divider: c,
            line: c,
            line_shadow: c,
            ring_white: c,
            chip_fill: c,
            accent_mint: c,
            accent_cyan: c,
            accent_alt: c,
            secondary: c,
            ink: c,
            ink_sub: c,
            number_fill: c,
            on_accent: c,
            pink: c,
            yellow: c,
            green: c,
            coral: c,
            lavender: c,
            peach_top: c,
            peach_bot: c,
        }
    }

    #[test]
    fn warm_crimson_cover() {
        let rgba = fill(64, 64, [232, 80, 92, 255]);
        let a = extract_album_accent_rgba(&rgba, 64, 64).expect("crimson is chromatic");
        assert!(a.top.r > a.top.g);
        assert!(a.bot.r > a.bot.b);
        // Pastel top is brighter than the rich bottom stop.
        assert!(luminance(a.top.r, a.top.g, a.top.b) > luminance(a.bot.r, a.bot.g, a.bot.b));
    }

    #[test]
    fn cool_cyan_cover() {
        let rgba = fill(64, 64, [80, 200, 220, 255]);
        let a = extract_album_accent_rgba(&rgba, 64, 64).expect("cyan is chromatic");
        assert!(a.bot.b >= a.bot.r);
        assert!(a.glow.g > a.glow.r);
    }

    #[test]
    fn grayscale_cover_returns_none() {
        let rgba = fill(64, 64, [128, 128, 128, 255]);
        assert_eq!(extract_album_accent_rgba(&rgba, 64, 64), None);
    }

    #[test]
    fn empty_buffer_returns_none() {
        assert_eq!(extract_album_accent_rgba(&[], 0, 0), None);
        assert_eq!(extract_album_accent_rgba(&[], 4, 4), None);
        assert_eq!(extract_album_accent_rgba(&[255, 0, 0, 255], 0, 10), None);
    }

    #[test]
    fn media_plate_colors_overrides() {
        let p = test_palette();
        let ac = AlbumAccent {
            top: Color::from_rgb(1.0, 0.0, 0.0),
            bot: Color::from_rgb(0.5, 0.0, 0.0),
            glow: Color::from_rgb(0.8, 0.0, 0.0),
        };
        let accent = Some(ac);
        // is_mono wins over every accent.
        assert_eq!(media_plate_colors(accent, true, true, p), (p.surface_hover, p.chip_fill, p.accent_mint));
        // Real accent wins over Spotify/fallback.
        let a = media_plate_colors(accent, false, true, p);
        assert_eq!(a, (ac.top, ac.bot, ac.glow));
        // Spotify fallback uses the peach plate.
        let s = media_plate_colors(None, false, true, p);
        assert_eq!(s, (p.peach_top, p.peach_bot, p.peach_top));
        // Plain fallback uses mint -> cyan.
        let f = media_plate_colors(None, false, false, p);
        assert_eq!(f, (p.accent_mint, p.accent_cyan, p.accent_mint));
    }
}
