use anyhow::Result;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use wibu_proto::ThemePalette;

fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
}

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
}

fn hex_to_rgb(h: &str) -> (f64, f64, f64) {
    let s = h.trim_start_matches('#');
    if s.len() < 6 {
        return (0.5, 0.5, 0.5);
    }
    let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(128) as f64 / 255.0;
    let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(128) as f64 / 255.0;
    let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(128) as f64 / 255.0;
    (r, g, b)
}

fn rgb_to_hex(r: f64, g: f64, b: f64) -> String {
    let clamp = |v: f64| -> u8 { (v * 255.0).round().clamp(0.0, 255.0) as u8 };
    format!("#{:02x}{:02x}{:02x}", clamp(r), clamp(g), clamp(b))
}

pub fn mix(c1: &str, c2: &str, t: f64) -> String {
    let (r1, g1, b1) = hex_to_rgb(c1);
    let (r2, g2, b2) = hex_to_rgb(c2);
    rgb_to_hex(r1 + (r2 - r1) * t, g1 + (g2 - g1) * t, b1 + (b2 - b1) * t)
}

fn rgb_to_hls(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (min + max) / 2.0;
    if (max - min).abs() < 1e-9 {
        return (0.0, l, 0.0);
    }
    let s = if l <= 0.5 {
        (max - min) / (max + min)
    } else {
        (max - min) / (2.0 - max - min)
    };
    let rc = (max - r) / (max - min);
    let gc = (max - g) / (max - min);
    let bc = (max - b) / (max - min);
    let mut h = if (r - max).abs() < 1e-9 {
        bc - gc
    } else if (g - max).abs() < 1e-9 {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    h = (h / 6.0).rem_euclid(1.0);
    (h, l, s)
}

fn hue_to_rgb(m1: f64, m2: f64, mut hue: f64) -> f64 {
    hue = hue.rem_euclid(1.0);
    if hue < 1.0 / 6.0 {
        m1 + (m2 - m1) * hue * 6.0
    } else if hue < 0.5 {
        m2
    } else if hue < 2.0 / 3.0 {
        m1 + (m2 - m1) * (2.0 / 3.0 - hue) * 6.0
    } else {
        m1
    }
}

fn hls_to_rgb(h: f64, l: f64, s: f64) -> (f64, f64, f64) {
    if s.abs() < 1e-9 {
        return (l, l, l);
    }
    let m2 = if l <= 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let m1 = 2.0 * l - m2;
    (
        hue_to_rgb(m1, m2, h + 1.0 / 3.0),
        hue_to_rgb(m1, m2, h),
        hue_to_rgb(m1, m2, h - 1.0 / 3.0),
    )
}

pub fn harmonize(base_hex: &str, hue_deg: f64, sat: f64, light: f64) -> String {
    let (r, g, b) = hex_to_rgb(base_hex);
    let (bh, _, _) = rgb_to_hls(r, g, b);
    let th = (hue_deg / 360.0).rem_euclid(1.0);
    let diff = (bh - th + 0.5).rem_euclid(1.0) - 0.5;
    let nh = (th + diff * 0.18).rem_euclid(1.0);
    let (nr, ng, nb) = hls_to_rgb(nh, light, sat);
    rgb_to_hex(nr, ng, nb)
}

pub fn load_palette_from(path: &Path) -> ThemePalette {
    let Ok(raw) = fs::read_to_string(path) else {
        return ThemePalette::default();
    };
    let Ok(data) = serde_json::from_str::<Value>(&raw) else {
        return ThemePalette::default();
    };
    let d = data.get("dark").unwrap_or(&Value::Null);
    let get = |k: &str, fb: &str| -> String {
        d.get(k).and_then(|v| v.as_str()).unwrap_or(fb).to_string()
    };
    let primary = get("primary", "#80d5d3");
    let secondary = get("secondary", "#b0ccca");
    let tertiary = get("tertiary", "#b2c8e8");
    let surface = get("surface", "#0e1514");
    let surface_low = get("surface_container_lowest", "#090f0f");
    let surface_mid = get("surface_container", "#1a2120");
    let surface_high = get("surface_container_high", "#252b2b");
    let outline = get("outline", "#889392");
    let outline_var = get("outline_variant", "#3f4948");
    let on_primary = get("on_primary", "#003736");
    let primary_cont = get("primary_container", "#00504f");
    let secondary_cont = get("secondary_container", "#324b4a");

    let fg = mix("#f1f6f6", &secondary, 0.10);
    let muted_hi = mix(&fg, &outline, 0.38);
    let red = harmonize(&primary, 355.0, 0.72, 0.74);
    let green = harmonize(&primary, 140.0, 0.56, 0.74);
    let yellow = harmonize(&primary, 42.0, 0.68, 0.76);
    let magenta = harmonize(&primary, 305.0, 0.56, 0.77);

    ThemePalette {
        bg: surface_low,
        surface,
        surface_mid,
        surface_high,
        fg,
        muted: outline,
        muted_hi,
        border: outline_var,
        primary: primary.clone(),
        on_primary,
        primary_cont,
        secondary,
        secondary_cont,
        tertiary: tertiary.clone(),
        red,
        green,
        yellow,
        blue: tertiary,
        magenta,
        cyan: primary,
    }
}

pub fn load_palette() -> ThemePalette {
    load_palette_from(&cache_dir().join("sekaipop/matugen/colors.json"))
}

fn atomic_write(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn sync_apps() -> Result<ThemePalette> {
    let p = load_palette();
    let cfg = config_dir();

    // Fast atomic sync for Alacritty & btop (matching SekaiPop's existing includes).
    let alacritty = format!(
        "# Generated by Wibu-Shell (wibud)\n\
[colors.primary]\n\
background = \"{}\"\n\
foreground = \"{}\"\n\
dim_foreground = \"{}\"\n\
bright_foreground = \"#ffffff\"\n\n\
[colors.cursor]\n\
text = \"{}\"\n\
cursor = \"{}\"\n\n\
[colors.selection]\n\
text = \"{}\"\n\
background = \"{}\"\n\n\
[colors.normal]\n\
black = \"{}\"\n\
red = \"{}\"\n\
green = \"{}\"\n\
yellow = \"{}\"\n\
blue = \"{}\"\n\
magenta = \"{}\"\n\
cyan = \"{}\"\n\
white = \"{}\"\n",
        p.bg,
        p.fg,
        p.muted_hi,
        p.on_primary,
        p.primary,
        p.fg,
        p.secondary_cont,
        mix(&p.surface_high, &p.muted, 0.45),
        p.red,
        p.green,
        p.yellow,
        p.blue,
        p.magenta,
        p.cyan,
        p.fg
    );
    let _ = atomic_write(&cfg.join("alacritty/sekaipop-colors.toml"), &alacritty);

    let btop = format!(
        "# Generated by Wibu-Shell (wibud)\n\
theme[main_bg]=\"{}\"\n\
theme[main_fg]=\"{}\"\n\
theme[title]=\"{}\"\n\
theme[hi_fg]=\"{}\"\n\
theme[selected_bg]=\"{}\"\n\
theme[selected_fg]=\"{}\"\n\
theme[inactive_fg]=\"{}\"\n\
theme[graph_text]=\"{}\"\n\
theme[meter_bg]=\"{}\"\n\
theme[proc_misc]=\"{}\"\n\
theme[cpu_box]=\"{}\"\n\
theme[mem_box]=\"{}\"\n\
theme[net_box]=\"{}\"\n\
theme[proc_box]=\"{}\"\n\
theme[div_line]=\"{}\"\n\
theme[temp_start]=\"{}\"\n\
theme[temp_mid]=\"{}\"\n\
theme[temp_end]=\"{}\"\n",
        p.bg,
        p.fg,
        p.primary,
        p.tertiary,
        p.primary,
        p.on_primary,
        p.muted_hi,
        p.fg,
        mix(&p.border, &p.muted, 0.55),
        p.tertiary,
        p.primary,
        p.secondary,
        p.tertiary,
        p.muted_hi,
        p.muted,
        p.green,
        p.yellow,
        p.red,
    );
    let _ = atomic_write(&cfg.join("btop/themes/sekaipop.theme"), &btop);
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_mix_and_harmonize() {
        assert_eq!(mix("#000000", "#ffffff", 0.5), "#808080");
        let g = harmonize("#80d5d3", 140.0, 0.56, 0.74);
        assert!(g.starts_with('#') && g.len() == 7);
    }
}
