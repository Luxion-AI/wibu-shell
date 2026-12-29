use anyhow::Result;
use serde_json::{Value, json};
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
    let l = data.get("light").unwrap_or(&Value::Null);
    let get = |k: &str, fb: &str| -> String {
        d.get(k).and_then(|v| v.as_str()).unwrap_or(fb).to_string()
    };
    let get_l = |k: &str, fb: &str| -> String {
        l.get(k).and_then(|v| v.as_str()).unwrap_or(fb).to_string()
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

    let light_surface = get_l("surface_container_lowest", "#ffffff");
    let light_surface_var = get_l("surface_variant", "#dae5e3");
    let light_accent = get_l("primary_container", "#9cf1ef");
    let sticker_border = primary_cont.clone();
    let sticker_shadow = mix(&sticker_border, "#000000", 0.25);
    let deep = mix(&on_primary, "#000000", 0.18);

    let fg = mix("#f1f6f6", &secondary, 0.10);
    let muted_hi = mix(&fg, &outline, 0.38);
    let red = harmonize(&primary, 355.0, 0.72, 0.74);
    let green = harmonize(&primary, 140.0, 0.56, 0.74);
    let yellow = harmonize(&primary, 42.0, 0.68, 0.76);
    let magenta = harmonize(&primary, 305.0, 0.56, 0.77);

    let dark_flag = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"))
        .join("wibu-shell/dark");
    let is_dark = fs::read_to_string(dark_flag)
        .map(|s| s.trim().eq_ignore_ascii_case("on"))
        .unwrap_or(true);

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
        sticker_border,
        sticker_shadow,
        deep,
        light_surface,
        light_surface_var,
        light_accent,
        is_dark,
        theme_mode: if is_dark { "dark".into() } else { "light".into() },
        theme_preset: "matugen".into(),
    }
}

struct UnitDef {
    id: &'static str,
    border: &'static str,
    accent_a: &'static str,
    accent_b: &'static str,
    deep: &'static str,
    mono: bool,
}

const UNIT_DEFS: &[UnitDef] = &[
    UnitDef {
        id: "vs",
        border: "#555473",
        accent_a: "#04feee",
        accent_b: "#00ffcb",
        deep: "#232235",
        mono: false,
    },
    UnitDef {
        id: "leoneed",
        border: "#2d3775",
        accent_a: "#8ea3ff",
        accent_b: "#9fd8ff",
        deep: "#181e3f",
        mono: false,
    },
    UnitDef {
        id: "mmj",
        border: "#39662d",
        accent_a: "#a4ee55",
        accent_b: "#7fe9a8",
        deep: "#223c1b",
        mono: false,
    },
    UnitDef {
        id: "vbs",
        border: "#561938",
        accent_a: "#ff5c9a",
        accent_b: "#ff96c0",
        deep: "#43142c",
        mono: false,
    },
    UnitDef {
        id: "wxs",
        border: "#6a3c11",
        accent_a: "#ffa51f",
        accent_b: "#ffd54a",
        deep: "#4b2a0c",
        mono: false,
    },
    UnitDef {
        id: "nightcord",
        border: "#43285f",
        accent_a: "#c08cf2",
        accent_b: "#e2b5ff",
        deep: "#2b1a3d",
        mono: false,
    },
    UnitDef {
        id: "titanium",
        border: "#485261",
        accent_a: "#b8d0eb",
        accent_b: "#7eb6f7",
        deep: "#181d26",
        mono: false,
    },
    UnitDef {
        id: "catppuccin",
        border: "#45475a",
        accent_a: "#cba6f7",
        accent_b: "#89b4fa",
        deep: "#181825",
        mono: false,
    },
    UnitDef {
        id: "tokyo",
        border: "#3b4261",
        accent_a: "#7dcfff",
        accent_b: "#7aa2f7",
        deep: "#1a1b26",
        mono: false,
    },
    UnitDef {
        id: "sakura",
        border: "#5e334a",
        accent_a: "#ffb7d5",
        accent_b: "#ff85b3",
        deep: "#24141d",
        mono: false,
    },
    UnitDef {
        id: "rose",
        border: "#403d52",
        accent_a: "#ebbcba",
        accent_b: "#9ccfd8",
        deep: "#191724",
        mono: false,
    },
    UnitDef {
        id: "mono",
        border: "#444444",
        accent_a: "#f0f0f0",
        accent_b: "#bdbdbd",
        deep: "#1a1a1a",
        mono: true,
    },
    // SekaiPop Atelier Collection (Page 2)
    UnitDef {
        id: "matcha",
        border: "#3f5241",
        accent_a: "#9ed9a4",
        accent_b: "#d8e8b8",
        deep: "#1c241d",
        mono: false,
    },
    UnitDef {
        id: "nord",
        border: "#3b4658",
        accent_a: "#88c0d0",
        accent_b: "#81a1c1",
        deep: "#1d222b",
        mono: false,
    },
    UnitDef {
        id: "espresso",
        border: "#594539",
        accent_a: "#e0b084",
        accent_b: "#f0cfa8",
        deep: "#231a15",
        mono: false,
    },
    UnitDef {
        id: "gruvbox",
        border: "#544636",
        accent_a: "#fabd2f",
        accent_b: "#b8bb26",
        deep: "#221e1a",
        mono: false,
    },
    UnitDef {
        id: "blueprint",
        border: "#2e4570",
        accent_a: "#8ec5ff",
        accent_b: "#e2f0ff",
        deep: "#142038",
        mono: false,
    },
    UnitDef {
        id: "sunset",
        border: "#5c3747",
        accent_a: "#ff9a76",
        accent_b: "#ffd18a",
        deep: "#24161e",
        mono: false,
    },
];

#[allow(clippy::too_many_arguments)]
fn build_palette_from_tokens(
    preset: &str,
    mode: &str,
    border: &str,
    accent_a: &str,
    accent_b: &str,
    tertiary_opt: Option<&str>,
    deep_hex: &str,
    mono: bool,
) -> ThemePalette {
    let is_light = mode == "light";
    let is_darker = mode == "darker";
    let primary = accent_b.to_string();
    let tertiary = tertiary_opt.unwrap_or(accent_a).to_string();
    let secondary = mix(accent_a, "#d8e0e4", 0.45);
    let deep = if is_darker {
        mix(deep_hex, "#000000", 0.42)
    } else {
        deep_hex.to_string()
    };
    let bg = if is_light {
        mix("#ffffff", accent_b, 0.05)
    } else if is_darker {
        mix(deep_hex, "#000000", 0.58)
    } else {
        mix(deep_hex, "#000000", 0.30)
    };
    let surface = if is_light {
        "#ffffff".to_string()
    } else if is_darker {
        mix(deep_hex, "#000000", 0.36)
    } else {
        mix(deep_hex, border, 0.14)
    };
    let surface_mid = if is_light {
        mix("#ffffff", border, 0.08)
    } else {
        mix(&surface, border, 0.24)
    };
    let surface_high = if is_light {
        mix("#ffffff", border, 0.14)
    } else {
        mix(&surface, border, 0.42)
    };
    let fg = if is_light {
        border.to_string()
    } else {
        mix("#f4f7f8", accent_b, 0.08)
    };
    let muted = if is_light {
        mix(border, "#ffffff", 0.45)
    } else {
        mix(&fg, &surface, 0.48)
    };
    let muted_hi = mix(&fg, &muted, 0.35);
    let (red, green, yellow, magenta) = if mono {
        if is_light {
            ("#3a3a3a".into(), "#4c4c4c".into(), "#2c2c2c".into(), "#5a5a5a".into())
        } else {
            ("#d4d4d4".into(), "#bcbcbc".into(), "#e2e2e2".into(), "#a8a8a8".into())
        }
    } else if is_light {
        (
            harmonize(&primary, 355.0, 0.72, 0.38),
            harmonize(&primary, 140.0, 0.58, 0.34),
            harmonize(&primary, 38.0, 0.74, 0.36),
            harmonize(&primary, 305.0, 0.56, 0.40),
        )
    } else {
        (
            harmonize(&primary, 355.0, 0.72, 0.74),
            harmonize(&primary, 140.0, 0.56, 0.74),
            harmonize(&primary, 42.0, 0.68, 0.76),
            harmonize(&primary, 305.0, 0.56, 0.77),
        )
    };
    let light_accent = mix(accent_a, "#ffffff", 0.22);
    let sticker_border = if is_darker {
        mix(border, "#000000", 0.22)
    } else {
        border.to_string()
    };
    let sticker_shadow = mix(&sticker_border, "#000000", if is_darker { 0.45 } else { 0.26 });

    let border_col = mix(border, &surface_high, 0.35);
    ThemePalette {
        bg,
        surface,
        surface_mid,
        surface_high,
        fg,
        muted,
        muted_hi,
        border: border_col,
        primary: primary.clone(),
        on_primary: deep_hex.to_string(),
        primary_cont: border.to_string(),
        secondary,
        secondary_cont: mix(border, deep_hex, 0.45),
        tertiary: tertiary.clone(),
        red,
        green,
        yellow,
        blue: tertiary,
        magenta,
        cyan: primary,
        sticker_border,
        sticker_shadow,
        deep,
        light_surface: "#ffffff".into(),
        light_surface_var: mix("#ffffff", border, 0.14),
        light_accent,
        is_dark: !is_light,
        theme_mode: mode.to_string(),
        theme_preset: preset.to_string(),
    }
}

pub fn load_palette_for_config(cfg: &wibu_proto::ShellConfig) -> ThemePalette {
    let mode = match cfg.theme_mode.to_ascii_lowercase().as_str() {
        "darker" => "darker",
        "light" => "light",
        _ => "dark",
    };
    let preset = cfg.theme_preset.to_ascii_lowercase();

    if preset == "custom" && cfg.custom_palette.len() >= 5 {
        return build_palette_from_tokens(
            "custom",
            mode,
            &cfg.custom_palette[0],
            &cfg.custom_palette[1],
            &cfg.custom_palette[2],
            Some(&cfg.custom_palette[3]),
            &cfg.custom_palette[4],
            false,
        );
    }

    if let Some(u) = UNIT_DEFS.iter().find(|d| d.id == preset.as_str()) {
        return build_palette_from_tokens(
            u.id,
            mode,
            u.border,
            u.accent_a,
            u.accent_b,
            None,
            u.deep,
            u.mono,
        );
    }

    let mut p = load_palette_from(&cache_dir().join("wibu-shell/matugen/colors.json"));
    p.theme_preset = "matugen".into();
    p.theme_mode = mode.into();
    p.is_dark = mode != "light";
    if mode == "darker" {
        p.deep = mix(&p.deep, "#000000", 0.40);
        p.bg = mix(&p.bg, "#000000", 0.45);
        p.surface = mix(&p.surface, "#000000", 0.35);
    } else if mode == "light" {
        p.bg = p.light_surface.clone();
        p.surface = p.light_surface.clone();
        p.fg = p.sticker_border.clone();
    }
    p
}

#[allow(dead_code)]
pub fn load_palette() -> ThemePalette {
    let cfg = crate::config::load_config();
    load_palette_for_config(&cfg)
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

fn write_alacritty(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let bright_fg = if p.is_dark {
        mix(&p.fg, "#ffffff", 0.35)
    } else {
        mix(&p.fg, "#000000", 0.18)
    };
    let n_black = if p.is_dark {
        mix(&p.surface_high, &p.muted, 0.45)
    } else {
        mix(&p.bg, &p.sticker_border, 0.12)
    };
    let n_blue = if p.is_dark {
        p.blue.clone()
    } else {
        mix(&p.blue, &p.sticker_border, 0.48)
    };
    let n_cyan = if p.is_dark {
        p.cyan.clone()
    } else {
        mix(&p.cyan, &p.sticker_border, 0.48)
    };
    let bright_tint = if p.is_dark { "#ffffff" } else { "#000000" };
    let sel_fg = if p.is_dark { &p.fg } else { &p.bg };
    let sel_bg = if p.is_dark {
        &p.secondary_cont
    } else {
        &p.sticker_border
    };
    let content = format!(
        "# Generated by Wibu-Shell (wibud). Re-written automatically with wallpaper/theme.\n\
[colors.primary]\n\
background = \"{}\"\n\
foreground = \"{}\"\n\
dim_foreground = \"{}\"\n\
bright_foreground = \"{}\"\n\n\
[colors.cursor]\n\
text = \"{}\"\n\
cursor = \"{}\"\n\n\
[colors.vi_mode_cursor]\n\
text = \"{}\"\n\
cursor = \"{}\"\n\n\
[colors.selection]\n\
text = \"{}\"\n\
background = \"{}\"\n\n\
[colors.search.matches]\n\
foreground = \"{}\"\n\
background = \"{}\"\n\n\
[colors.search.focused_match]\n\
foreground = \"{}\"\n\
background = \"{}\"\n\n\
[colors.normal]\n\
black = \"{}\"\n\
red = \"{}\"\n\
green = \"{}\"\n\
yellow = \"{}\"\n\
blue = \"{}\"\n\
magenta = \"{}\"\n\
cyan = \"{}\"\n\
white = \"{}\"\n\n\
[colors.bright]\n\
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
        bright_fg,
        p.on_primary,
        p.primary,
        p.on_primary,
        p.tertiary,
        sel_fg,
        sel_bg,
        p.on_primary,
        p.secondary,
        p.on_primary,
        p.primary,
        n_black,
        p.red,
        p.green,
        p.yellow,
        n_blue,
        p.magenta,
        n_cyan,
        p.fg,
        p.muted_hi,
        mix(&p.red, bright_tint, 0.18),
        mix(&p.green, bright_tint, 0.18),
        mix(&p.yellow, bright_tint, 0.18),
        mix(&n_blue, bright_tint, 0.18),
        mix(&p.magenta, bright_tint, 0.18),
        mix(&n_cyan, bright_tint, 0.18),
        bright_fg,
    );
    atomic_write(&cfg.join("alacritty/wibu-colors.toml"), &content)
}

fn write_btop(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let soft_pri = mix(&p.fg, &p.primary, 0.42);
    let soft_sec = mix(&p.fg, &p.secondary, 0.45);
    let soft_ter = mix(&p.fg, &p.tertiary, 0.45);
    let meter_track = mix(&p.border, &p.muted, 0.55);
    let content = format!(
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
theme[temp_end]=\"{}\"\n\
theme[cpu_start]=\"{}\"\n\
theme[cpu_mid]=\"{}\"\n\
theme[cpu_end]=\"{}\"\n\
theme[free_start]=\"{}\"\n\
theme[free_mid]=\"{}\"\n\
theme[free_end]=\"{}\"\n\
theme[cached_start]=\"{}\"\n\
theme[cached_mid]=\"{}\"\n\
theme[cached_end]=\"{}\"\n\
theme[available_start]=\"{}\"\n\
theme[available_mid]=\"{}\"\n\
theme[available_end]=\"{}\"\n\
theme[used_start]=\"{}\"\n\
theme[used_mid]=\"{}\"\n\
theme[used_end]=\"{}\"\n\
theme[download_start]=\"{}\"\n\
theme[download_mid]=\"{}\"\n\
theme[download_end]=\"{}\"\n\
theme[upload_start]=\"{}\"\n\
theme[upload_mid]=\"{}\"\n\
theme[upload_end]=\"{}\"\n\
theme[process_start]=\"{}\"\n\
theme[process_mid]=\"{}\"\n\
theme[process_end]=\"{}\"\n",
        p.bg,
        p.fg,
        p.primary,
        p.tertiary,
        p.primary,
        p.on_primary,
        p.muted_hi,
        p.fg,
        meter_track,
        p.tertiary,
        p.primary,
        p.secondary,
        p.tertiary,
        p.muted_hi,
        p.muted,
        p.green,
        p.yellow,
        p.red,
        soft_pri,
        p.primary,
        p.tertiary,
        soft_sec,
        p.secondary,
        p.primary,
        soft_ter,
        p.tertiary,
        p.primary,
        soft_sec,
        p.secondary,
        p.primary,
        p.green,
        p.yellow,
        p.red,
        soft_ter,
        p.tertiary,
        p.primary,
        soft_pri,
        p.magenta,
        p.primary,
        p.fg,
        p.primary,
        p.tertiary,
    );
    atomic_write(&cfg.join("btop/themes/wibu.theme"), &content)
}

fn write_fastfetch(cfg: &Path, p: &ThemePalette, preset_name: &str) -> Result<()> {
    let badge = if preset_name.trim().is_empty() {
        "matugen"
    } else {
        preset_name.trim()
    };
    let ff = json!({
        "$schema": "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json_schema.json",
        "logo": {
            "source": "CachyOS_small",
            "color": { "1": p.primary, "2": p.tertiary, "3": p.secondary },
            "padding": { "top": 2, "left": 1, "right": 3 }
        },
        "display": {
            "separator": "  ",
            "color": { "keys": p.muted, "title": p.primary, "output": p.fg },
            "bar": {
                "char": { "elapsed": "━", "total": "─" },
                "border": { "left": "", "right": "" },
                "color": { "elapsed": p.primary, "total": p.muted },
                "width": 10
            },
            "percent": {
                "type": 3,
                "color": { "green": p.green, "yellow": p.yellow, "red": p.red }
            }
        },
        "modules": [
            { "type": "title", "key": format!("{{#{}}}╭─── SYSTEM ───╮", p.primary), "format": format!("{{#1}}{{#{}}}{{user-name}}{{#{}}}@{{#{}}}{{host-name}}{{#}}", p.primary, p.muted, p.tertiary) },
            { "type": "os", "key": format!("{{#{}}}│ 󰣇 OS         │", p.primary), "format": "{pretty-name} {arch}" },
            { "type": "kernel", "key": format!("{{#{}}}│  Kernel     │", p.tertiary), "format": "{release}" },
            { "type": "wm", "key": format!("{{#{}}}│  WM         │", p.secondary), "format": "{pretty-name} {version} ({protocol-name})" },
            { "type": "custom", "key": format!("{{#{}}}│ 󰀻 Shell UI   │", p.primary), "format": format!("Wibu-Shell {{#{}}}({{#{}}}{badge}{{#{}}})", p.muted, p.primary, p.muted) },
            { "type": "shell", "key": format!("{{#{}}}│  Shell      │", p.tertiary), "format": "{pretty-name} {version}" },
            { "type": "terminal", "key": format!("{{#{}}}│  Terminal   │", p.secondary), "format": "{pretty-name}" },
            { "type": "packages", "key": format!("{{#{}}}│ 󰏖 Packages   │", p.primary) },
            { "type": "uptime", "key": format!("{{#{}}}│ 󰅐 Uptime     │", p.tertiary) },
            { "type": "custom", "key": format!("{{#{}}}├─── HARDWARE ─┤", p.primary), "format": format!("{{#{}}}────────────────────────────────────────", p.muted) },
            { "type": "cpu", "key": format!("{{#{}}}│ 󰍛 CPU        │", p.green), "showPeCoreCount": true, "format": "{name} ({core-types}) @ {freq-max}" },
            { "type": "gpu", "key": format!("{{#{}}}│ 󰢮 GPU        │", p.yellow), "hideType": "integrated", "format": "{vendor} {name}" },
            { "type": "display", "key": format!("{{#{}}}│ 󰍹 Display    │", p.magenta), "format": "{width}x{height} @ {refresh-rate} Hz" },
            { "type": "memory", "key": format!("{{#{}}}│ 󰘚 Memory     │", p.green), "format": "{percentage-bar}  {used} / {total} ({percentage})" },
            { "type": "disk", "key": format!("{{#{}}}│ 󰋊 Disk /     │", p.yellow), "folders": "/", "format": "{size-percentage-bar}  {size-used} / {size-total} ({size-percentage})" },
            { "type": "battery", "key": format!("{{#{}}}│ 󰁹 Battery    │", p.red), "format": "{capacity-bar}  {capacity} ({status})" },
            { "type": "custom", "key": format!("{{#{}}}├─── PALETTE ──┤", p.primary), "format": format!("{{#{}}}────────────────────────────────────────", p.muted) },
            { "type": "colors", "key": format!("{{#{}}}│ 󰏘 Colors     │", p.magenta), "symbol": "circle", "paddingLeft": 0 },
            { "type": "custom", "key": format!("{{#{}}}╰──────────────╯", p.primary), "format": "" }
        ]
    });
    let text = serde_json::to_string_pretty(&ff)? + "\n";
    atomic_write(&cfg.join("fastfetch/config.jsonc"), &text)
}

fn write_zed(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let syntax = json!({
        "attribute": { "color": p.tertiary },
        "boolean": { "color": p.yellow },
        "comment": { "color": p.muted_hi, "font_style": "italic" },
        "comment.doc": { "color": p.muted_hi, "font_style": "italic" },
        "constant": { "color": p.yellow },
        "constructor": { "color": p.primary },
        "embedded": { "color": p.fg },
        "emphasis": { "color": p.magenta, "font_style": "italic" },
        "emphasis.strong": { "color": p.primary, "font_weight": 700 },
        "enum": { "color": p.tertiary },
        "function": { "color": p.primary },
        "hint": { "color": p.muted },
        "keyword": { "color": p.magenta },
        "label": { "color": p.tertiary },
        "link_text": { "color": p.primary, "font_style": "underline" },
        "link_uri": { "color": p.tertiary },
        "number": { "color": p.yellow },
        "operator": { "color": p.secondary },
        "predictive": { "color": p.muted },
        "preproc": { "color": p.magenta },
        "primary": { "color": p.primary },
        "property": { "color": p.secondary },
        "punctuation": { "color": p.muted },
        "punctuation.bracket": { "color": p.secondary },
        "punctuation.delimiter": { "color": p.muted },
        "punctuation.list_marker": { "color": p.primary },
        "punctuation.special": { "color": p.tertiary },
        "string": { "color": p.green },
        "string.escape": { "color": p.yellow },
        "string.regex": { "color": p.yellow },
        "string.special": { "color": p.tertiary },
        "string.special.symbol": { "color": p.primary },
        "tag": { "color": p.primary },
        "text.literal": { "color": p.green },
        "title": { "color": p.primary, "font_weight": 700 },
        "type": { "color": p.tertiary },
        "variable": { "color": p.fg },
        "variable.special": { "color": p.red },
        "variant": { "color": p.tertiary }
    });
    let mut style = serde_json::Map::new();
    let mut put = |k: &str, v: Value| {
        style.insert(k.to_string(), v);
    };
    put("border", json!(p.border));
    put("border.variant", json!(p.border));
    put("border.focused", json!(p.primary));
    put("border.selected", json!(p.primary));
    put("border.transparent", json!("#00000000"));
    put("border.disabled", json!(p.surface_high));
    put("elevated_surface.background", json!(p.surface_mid));
    put("surface.background", json!(p.surface));
    put("background", json!(p.bg));
    put("element.background", json!(p.surface_mid));
    put("element.hover", json!(p.surface_high));
    put("element.active", json!(p.secondary_cont));
    put("element.selected", json!(p.primary_cont));
    put("element.disabled", json!(p.surface));
    put("drop_target.background", json!(format!("{}55", p.primary_cont)));
    put("ghost_element.background", json!("#00000000"));
    put("ghost_element.hover", json!(p.surface_high));
    put("ghost_element.active", json!(p.secondary_cont));
    put("ghost_element.selected", json!(p.primary_cont));
    put("ghost_element.disabled", json!(p.surface));
    put("text", json!(p.fg));
    put("text.muted", json!(p.muted_hi));
    put("text.placeholder", json!(p.muted_hi));
    put("text.disabled", json!(p.muted));
    put("text.accent", json!(p.primary));
    put("icon", json!(p.fg));
    put("icon.muted", json!(p.muted));
    put("icon.disabled", json!(p.border));
    put("icon.accent", json!(p.primary));
    put("status_bar.background", json!(p.bg));
    put("title_bar.background", json!(p.bg));
    put("toolbar.background", json!(p.surface));
    put("tab_bar.background", json!(p.bg));
    put("tab.inactive_background", json!(p.bg));
    put("tab.active_background", json!(p.surface));
    put("search.match_background", json!(format!("{}88", p.primary_cont)));
    put("panel.background", json!(p.surface));
    put("panel.focused_border", json!(p.primary));
    put("pane.focused_border", json!(p.primary));
    put("scrollbar.thumb.background", json!(format!("{}88", p.border)));
    put("scrollbar.thumb.hover_background", json!(format!("{}aa", p.primary)));
    put("scrollbar.thumb.border", json!("#00000000"));
    put("scrollbar.track.background", json!("#00000000"));
    put("scrollbar.track.border", json!("#00000000"));
    put("editor.foreground", json!(p.fg));
    put("editor.background", json!(p.bg));
    put("editor.gutter.background", json!(p.bg));
    put("editor.subheader.background", json!(p.surface_mid));
    put("editor.active_line.background", json!(format!("{}88", p.surface_mid)));
    put("editor.highlighted_line.background", json!(p.surface_mid));
    put("editor.line_number", json!(p.muted_hi));
    put("editor.active_line_number", json!(p.primary));
    put("editor.invisible", json!(p.border));
    put("editor.wrap_guide", json!(format!("{}44", p.border)));
    put("editor.active_wrap_guide", json!(p.border));
    put("editor.document_highlight.read_background", json!(format!("{}55", p.secondary_cont)));
    put("editor.document_highlight.write_background", json!(format!("{}66", p.primary_cont)));
    put("terminal.background", json!(p.bg));
    put("terminal.foreground", json!(p.fg));
    put("terminal.bright_foreground", json!("#ffffff"));
    put("terminal.dim_foreground", json!(p.muted));
    put("terminal.ansi.black", json!(mix(&p.surface_high, &p.muted, 0.45)));
    put("terminal.ansi.red", json!(p.red));
    put("terminal.ansi.green", json!(p.green));
    put("terminal.ansi.yellow", json!(p.yellow));
    put("terminal.ansi.blue", json!(p.blue));
    put("terminal.ansi.magenta", json!(p.magenta));
    put("terminal.ansi.cyan", json!(p.cyan));
    put("terminal.ansi.white", json!(p.fg));
    put("terminal.ansi.bright_black", json!(p.muted_hi));
    put("terminal.ansi.bright_red", json!(mix(&p.red, "#ffffff", 0.18)));
    put("terminal.ansi.bright_green", json!(mix(&p.green, "#ffffff", 0.18)));
    put("terminal.ansi.bright_yellow", json!(mix(&p.yellow, "#ffffff", 0.18)));
    put("terminal.ansi.bright_blue", json!(mix(&p.blue, "#ffffff", 0.18)));
    put("terminal.ansi.bright_magenta", json!(mix(&p.magenta, "#ffffff", 0.18)));
    put("terminal.ansi.bright_cyan", json!(mix(&p.cyan, "#ffffff", 0.18)));
    put("terminal.ansi.bright_white", json!("#ffffff"));
    put("link_text.hover", json!(p.primary));
    put("conflict", json!(p.red));
    put("created", json!(p.green));
    put("deleted", json!(p.red));
    put("error", json!(p.red));
    put("error.background", json!(p.surface_mid));
    put("error.border", json!(p.red));
    put("hidden", json!(p.muted));
    put("hint", json!(p.tertiary));
    put("ignored", json!(p.muted));
    put("info", json!(p.tertiary));
    put("modified", json!(p.yellow));
    put("predictive", json!(p.muted));
    put("renamed", json!(p.cyan));
    put("success", json!(p.green));
    put("warning", json!(p.yellow));
    put("players", json!([{ "cursor": p.primary, "background": p.primary, "selection": format!("{}66", p.primary_cont) }]));
    put("syntax", syntax);

    let appearance = if p.is_dark { "dark" } else { "light" };
    let theme = json!({
        "$schema": "https://zed.dev/schema/themes/v0.2.0.json",
        "name": "Wibu Matugen",
        "author": "Wibu-Shell",
        "themes": [{
            "name": "Wibu Matugen",
            "appearance": appearance,
            "style": Value::Object(style)
        }]
    });
    let text = serde_json::to_string_pretty(&theme)? + "\n";
    let res = atomic_write(&cfg.join("zed/themes/wibu-matugen.json"), &text);

    // Sync Zed settings.json light/dark mode so switching Wibu-Shell theme updates Zed immediately
    let zed_settings = cfg.join("zed/settings.json");
    if let Ok(raw) = fs::read_to_string(&zed_settings)
        && let Ok(mut doc) = serde_json::from_str::<Value>(&raw)
        && let Some(obj) = doc.as_object_mut()
    {
        obj.insert(
            "theme".into(),
            json!({
                "mode": appearance,
                "light": "Wibu Matugen",
                "dark": "Wibu Matugen"
            }),
        );
        if let Ok(pretty) = serde_json::to_string_pretty(&doc) {
            let _ = atomic_write(&zed_settings, &(pretty + "\n"));
        }
    }
    res
}

fn write_yazi_theme(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let toml = format!(
        "# Generated by Wibu-Shell (wibud). Re-written automatically with wallpaper/theme.\n\
[mgr]\n\
cwd = {{ fg = \"{}\", bold = true }}\n\
hovered = {{ fg = \"{}\", bg = \"{}\", bold = true }}\n\
preview_hovered = {{ underline = true }}\n\
find_keyword = {{ fg = \"{}\", bold = true }}\n\
find_position = {{ fg = \"{}\", bg = \"reset\", bold = true }}\n\
marker_copied = {{ fg = \"{}\", bg = \"{}\" }}\n\
marker_cut = {{ fg = \"{}\", bg = \"{}\" }}\n\
marker_marked = {{ fg = \"{}\", bg = \"{}\" }}\n\
marker_selected = {{ fg = \"{}\", bg = \"{}\" }}\n\
count_copied = {{ fg = \"{}\", bg = \"{}\" }}\n\
count_cut = {{ fg = \"{}\", bg = \"{}\" }}\n\
count_selected = {{ fg = \"{}\", bg = \"{}\" }}\n\
border_symbol = \"│\"\n\
border_style = {{ fg = \"{}\" }}\n\n\
[tabs]\n\
active = {{ fg = \"{}\", bg = \"{}\", bold = true }}\n\
inactive = {{ fg = \"{}\", bg = \"{}\" }}\n\n\
[indicator]\n\
parent = {{ fg = \"{}\", bold = true }}\n\
current = {{ fg = \"{}\", bold = true }}\n\
preview = {{ fg = \"{}\", bold = true }}\n\n\
[mode]\n\
normal_main = {{ fg = \"{}\", bg = \"{}\", bold = true }}\n\
normal_alt = {{ fg = \"{}\", bg = \"{}\" }}\n\
select_main = {{ fg = \"{}\", bg = \"{}\", bold = true }}\n\
select_alt = {{ fg = \"{}\", bg = \"{}\" }}\n\
unset_main = {{ fg = \"{}\", bg = \"{}\", bold = true }}\n\
unset_alt = {{ fg = \"{}\", bg = \"{}\" }}\n\n\
[status]\n\
sep_left = {{ open = \"\", close = \"\" }}\n\
sep_right = {{ open = \"\", close = \"\" }}\n\
progress_label = {{ fg = \"{}\", bold = true }}\n\
progress_normal = {{ fg = \"{}\", bg = \"{}\" }}\n\
progress_error = {{ fg = \"{}\", bg = \"{}\" }}\n\n\
[input]\n\
border = {{ fg = \"{}\" }}\n\
title = {{ fg = \"{}\" }}\n\
value = {{ fg = \"{}\" }}\n\
selected = {{ reversed = true }}\n\n\
[pick]\n\
border = {{ fg = \"{}\" }}\n\
active = {{ fg = \"{}\", bg = \"{}\", bold = true }}\n\
inactive = {{ fg = \"{}\" }}\n\n\
[confirm]\n\
border = {{ fg = \"{}\" }}\n\
title = {{ fg = \"{}\" }}\n\
body = {{ fg = \"{}\" }}\n\
list = {{ fg = \"{}\" }}\n\
btn_yes = {{ fg = \"{}\", bg = \"{}\", bold = true }}\n\
btn_no = {{ fg = \"{}\", bg = \"{}\", bold = true }}\n\n\
[notify]\n\
title_info = {{ fg = \"{}\" }}\n\
title_warn = {{ fg = \"{}\" }}\n\
title_error = {{ fg = \"{}\" }}\n\n\
[help]\n\
on = {{ fg = \"{}\" }}\n\
run = {{ fg = \"{}\" }}\n\
desc = {{ fg = \"{}\" }}\n\
hovered = {{ reversed = true }}\n\
footer = {{ fg = \"{}\" }}\n\n\
[which]\n\
cols = 3\n\
mask = {{ bg = \"{}\" }}\n\
cand = {{ fg = \"{}\" }}\n\
rest = {{ fg = \"{}\" }}\n\
desc = {{ fg = \"{}\" }}\n\
separator = \" → \"\n\
separator_style = {{ fg = \"{}\" }}\n\n\
[tasks]\n\
border = {{ fg = \"{}\" }}\n\
title = {{ fg = \"{}\" }}\n\
hovered = {{ reversed = true }}\n\n\
[filetype]\n\
rules = [\n\
  {{ mime = \"image/*\", fg = \"{}\" }},\n\
  {{ mime = \"{{audio,video}}/*\", fg = \"{}\" }},\n\
  {{ mime = \"application/{{zip,rar,7z*,tar,gzip,xz,zstd,bzip*,lzma,compress,archive}}\", fg = \"{}\" }},\n\
  {{ url = \"*/\", fg = \"{}\", bold = true }},\n\
  {{ url = \"*\", fg = \"{}\" }}\n\
]\n",
        p.primary,
        p.on_primary, p.primary,
        p.yellow,
        p.magenta,
        p.green, p.green,
        p.red, p.red,
        p.tertiary, p.tertiary,
        p.primary, p.primary,
        p.on_primary, p.green,
        p.on_primary, p.red,
        p.on_primary, p.primary,
        p.border,
        p.on_primary, p.primary,
        p.muted_hi, p.surface_mid,
        p.tertiary, p.primary, p.border,
        p.on_primary, p.primary, p.primary, p.surface_mid,
        p.on_primary, p.tertiary, p.tertiary, p.surface_mid,
        p.on_primary, p.red, p.red, p.surface_mid,
        p.fg, p.primary, p.surface_mid, p.red, p.surface_mid,
        p.primary, p.primary, p.fg,
        p.primary, p.on_primary, p.primary, p.fg,
        p.primary, p.primary, p.fg, p.fg, p.on_primary, p.primary, p.on_primary, p.red,
        p.primary, p.yellow, p.red,
        p.primary, p.tertiary, p.fg, p.muted_hi,
        p.surface_mid, p.primary, p.muted_hi, p.fg, p.border,
        p.primary, p.primary,
        p.magenta, p.yellow, p.red, p.tertiary, p.fg,
    );
    atomic_write(&cfg.join("yazi/theme.toml"), &toml)
}

fn write_fish_palette(p: &ThemePalette) -> Result<()> {
    let pri = if p.is_dark {
        p.primary.clone()
    } else {
        mix(&p.primary, &p.sticker_border, 0.45)
    };
    let ter = if p.is_dark {
        p.tertiary.clone()
    } else {
        mix(&p.tertiary, &p.sticker_border, 0.45)
    };
    let content = format!(
        "# Generated by Wibu-Shell (wibud). Synced automatically with wallpaper/theme.\n\
set -g _sp_primary \"{}\"\n\
set -g _sp_tertiary \"{}\"\n\
set -g _sp_green \"{}\"\n\
set -g _sp_yellow \"{}\"\n\
set -g _sp_red \"{}\"\n\
set -g _sp_muted \"{}\"\n\
set -g fish_color_normal \"{}\"\n\
set -g fish_color_command \"{}\"\n\
set -g fish_color_param \"{}\"\n\
set -g fish_color_quote \"{}\"\n\
set -g fish_color_error \"{}\"\n\
set -g fish_color_comment \"{}\"\n\
set -g fish_color_autosuggestion \"{}\"\n",
        pri.trim_start_matches('#'),
        ter.trim_start_matches('#'),
        p.green.trim_start_matches('#'),
        p.yellow.trim_start_matches('#'),
        p.red.trim_start_matches('#'),
        p.muted.trim_start_matches('#'),
        p.fg.trim_start_matches('#'),
        pri.trim_start_matches('#'),
        ter.trim_start_matches('#'),
        p.green.trim_start_matches('#'),
        p.red.trim_start_matches('#'),
        p.muted_hi.trim_start_matches('#'),
        p.muted.trim_start_matches('#'),
    );
    atomic_write(&cache_dir().join("wibu-shell/matugen/fish-palette.fish"), &content)
}

fn write_vesktop_theme(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let css = format!(
        "/**\n\
         * @name Wibu-Shell Adaptive ({preset} / {mode})\n\
         * @description Auto-synced by Wibu-Shell (wibud) — SekaiPop Dark-Enamel palette.\n\
         * @author Wibu-Shell\n\
         * @version 1.0\n\
         */\n\
         :root, .theme-dark, .theme-light {{\n\
           --wibu-bg: {bg};\n\
           --wibu-surface: {surface};\n\
           --wibu-surface-mid: {surface_mid};\n\
           --wibu-surface-high: {surface_high};\n\
           --wibu-accent: {primary};\n\
           --wibu-accent-alt: {tertiary};\n\
           --wibu-fg: {fg};\n\
           --wibu-muted: {muted};\n\
           --background-primary: {surface} !important;\n\
           --background-secondary: {bg} !important;\n\
           --background-secondary-alt: {deep} !important;\n\
           --background-tertiary: {deep} !important;\n\
           --background-floating: {surface_mid} !important;\n\
           --channeltextarea-background: {surface_mid} !important;\n\
           --brand-500: {primary} !important;\n\
           --brand-560: {tertiary} !important;\n\
           --brand-experiment: {primary} !important;\n\
           --bg-4: {bg};\n\
           --bg-3: {surface};\n\
           --bg-2: {surface_mid};\n\
           --bg-1: {surface_high};\n\
           --accent-1: {primary};\n\
           --accent-2: {tertiary};\n\
           --accent-3: {light_accent};\n\
           --text-1: {fg};\n\
           --text-2: {fg};\n\
           --text-3: {muted_hi};\n\
           --text-4: {muted};\n\
         }}\n",
        preset = p.theme_preset,
        mode = p.theme_mode,
        bg = p.bg,
        surface = p.surface,
        surface_mid = p.surface_mid,
        surface_high = p.surface_high,
        deep = p.deep,
        primary = p.primary,
        tertiary = p.tertiary,
        light_accent = p.light_accent,
        fg = p.fg,
        muted = p.muted,
        muted_hi = p.muted_hi,
    );
    for dir in [cfg.join("vesktop/themes"), cfg.join("Vencord/themes")] {
        if dir.is_dir() {
            let _ = atomic_write(&dir.join("wibu-shell.theme.css"), &css);
            // Also keep sekaipop.theme.css in sync (active enabledTheme in Vesktop!)
            if dir.join("sekaipop.theme.css").is_file() {
                let _ = atomic_write(&dir.join("sekaipop.theme.css"), &css);
            }
        }
    }
    Ok(())
}

fn write_niri_layout_text(existing: &str, p: &ThemePalette) -> String {
    let mut out = String::with_capacity(existing.len() + 64);
    let mut section: u8 = 0; // 0=none, 1=focus-ring, 2=shadow, 3=insert-hint
    let inactive_ring = mix(&p.sticker_border, &p.surface, 0.30);
    // SekaiPop crisp hard-offset enamel ink shadow (no blurry neon glow)
    let shadow_active = format!("{}cc", p.deep);
    let shadow_inactive = format!("{}88", p.deep);
    let hint_fill = format!("{}44", p.primary);

    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.contains("wibu-shell:niri:focus-ring") {
            section = 1;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if trimmed.contains("wibu-shell:niri:shadow") {
            section = 2;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if trimmed.contains("wibu-shell:niri:insert-hint") {
            section = 3;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if section != 0 && trimmed == "}" {
            section = 0;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let indent = &line[..line.len().saturating_sub(line.trim_start().len())];
        match section {
            1 if trimmed.starts_with("active-gradient ") => {
                out.push_str(&format!(
                    "{indent}active-gradient from=\"{}\" to=\"{}\" angle=45\n",
                    p.primary, p.tertiary
                ));
            }
            1 if trimmed.starts_with("inactive-color ") => {
                out.push_str(&format!("{indent}inactive-color \"{inactive_ring}\"\n"));
            }
            2 if trimmed.starts_with("color ") => {
                out.push_str(&format!("{indent}color \"{shadow_active}\"\n"));
            }
            2 if trimmed.starts_with("inactive-color ") => {
                out.push_str(&format!("{indent}inactive-color \"{shadow_inactive}\"\n"));
            }
            3 if trimmed.starts_with("color ") => {
                out.push_str(&format!("{indent}color \"{hint_fill}\"\n"));
            }
            _ => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

fn render_niri_animation_kdl(style: &str) -> String {
    let body = match style.trim().to_ascii_lowercase().as_str() {
        "enamel" => {
            r#"        workspace-switch {
            spring damping-ratio=0.82 stiffness=980 epsilon=0.0001
        }
        window-open {
            duration-ms 240
            curve "ease-out-cubic"
            custom-shader r"
                vec4 open_color(vec3 coords_geo, vec3 size_geo) {
                    float p = niri_clamped_progress;
                    float s = 1.0 - pow(1.0 - p, 3.0);
                    float pop = mix(0.88, 1.0, s) + sin(p * 3.14159) * 0.025;
                    vec2 c = (coords_geo.xy - vec2(0.5)) / pop + vec2(0.5);
                    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > 1.0)
                        return vec4(0.0);
                    vec4 col = texture2D(niri_tex, (niri_geo_to_tex * vec3(c, 1.0)).st);
                    float diag = (c.x * 0.6 + c.y * 0.4) - mix(-0.4, 1.4, p);
                    float sheen = clamp(1.0 - abs(diag) * 5.5, 0.0, 1.0) * (1.0 - p) * 0.26;
                    col.rgb += sheen * col.a;
                    return col * s;
                }
            "
        }
        window-close {
            duration-ms 190
            curve "ease-out-cubic"
            custom-shader r"
                vec4 close_color(vec3 coords_geo, vec3 size_geo) {
                    float p = niri_clamped_progress;
                    float inv = 1.0 - p;
                    float sc = mix(1.0, 0.86, p * p);
                    vec2 c = (coords_geo.xy - vec2(0.5)) / sc + vec2(0.5);
                    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > 1.0)
                        return vec4(0.0);
                    vec4 col = texture2D(niri_tex, (niri_geo_to_tex * vec3(c, 1.0)).st);
                    return col * inv;
                }
            "
        }"#
        }
        "sticker" => {
            r#"        workspace-switch {
            spring damping-ratio=0.78 stiffness=1050 epsilon=0.0001
        }
        window-open {
            duration-ms 230
            curve "ease-out-cubic"
            custom-shader r"
                vec4 open_color(vec3 coords_geo, vec3 size_geo) {
                    float p = niri_clamped_progress;
                    float e = 1.0 - pow(1.0 - p, 3.0);
                    float ang = (1.0 - e) * -0.055;
                    float ca = cos(ang); float sa = sin(ang);
                    float sc = mix(0.84, 1.0, e);
                    vec2 d = (coords_geo.xy - vec2(0.5)) / sc;
                    vec2 c = vec2(d.x * ca - d.y * sa, d.x * sa + d.y * ca) + vec2(0.5);
                    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > 1.0)
                        return vec4(0.0);
                    vec4 col = texture2D(niri_tex, (niri_geo_to_tex * vec3(c, 1.0)).st);
                    return col * e;
                }
            "
        }
        window-close {
            duration-ms 190
            curve "ease-out-cubic"
            custom-shader r"
                vec4 close_color(vec3 coords_geo, vec3 size_geo) {
                    float p = niri_clamped_progress;
                    float inv = 1.0 - p;
                    float ang = p * 0.06;
                    float ca = cos(ang); float sa = sin(ang);
                    float sc = mix(1.0, 0.80, p * p);
                    vec2 d = (coords_geo.xy - vec2(0.5)) / sc;
                    vec2 c = vec2(d.x * ca - d.y * sa, d.x * sa + d.y * ca) + vec2(0.5);
                    if (c.x < 0.0 || c.x > 1.0 || c.y < 0.0 || c.y > 1.0)
                        return vec4(0.0);
                    vec4 col = texture2D(niri_tex, (niri_geo_to_tex * vec3(c, 1.0)).st);
                    return col * inv;
                }
            "
        }"#
        }
        "minimal" => {
            r#"        workspace-switch {
            spring damping-ratio=0.94 stiffness=1100 epsilon=0.0001
        }
        window-open {
            duration-ms 150
            curve "ease-out-cubic"
        }
        window-close {
            duration-ms 130
            curve "ease-out-cubic"
        }"#
        }
        _ => {
            r#"        workspace-switch {
            spring damping-ratio=0.88 stiffness=950 epsilon=0.0001
        }
        window-open {
            duration-ms 220
            curve "ease-out-cubic"
            custom-shader r"
                vec4 open_color(vec3 coords_geo, vec3 size_geo) {
                    float p = niri_clamped_progress;
                    float ease = 1.0 - pow(1.0 - p, 3.0);
                    float scale = mix(0.92, 1.0, ease);
                    vec2 centered = (coords_geo.xy - vec2(0.5)) / scale + vec2(0.5);
                    if (centered.x < 0.0 || centered.x > 1.0 || centered.y < 0.0 || centered.y > 1.0)
                        return vec4(0.0);
                    vec3 coords_tex = niri_geo_to_tex * vec3(centered, 1.0);
                    vec4 color = texture2D(niri_tex, coords_tex.st);
                    float sweep = clamp(1.0 - abs(centered.y - ease) * 7.0, 0.0, 1.0) * (1.0 - ease) * 0.22;
                    color.rgb += sweep * color.a;
                    return color * ease;
                }
            "
        }
        window-close {
            duration-ms 200
            curve "ease-out-cubic"
            custom-shader r"
                vec4 close_color(vec3 coords_geo, vec3 size_geo) {
                    float p = niri_clamped_progress;
                    float inv = 1.0 - p;
                    vec2 uv = coords_geo.xy;
                    vec2 scale = vec2(mix(1.0, 0.90, p * p), mix(1.0, 0.72, p * p));
                    vec2 scaled = (uv - vec2(0.5)) / scale + vec2(0.5);
                    if (scaled.x < 0.0 || scaled.x > 1.0 || scaled.y < 0.0 || scaled.y > 1.0)
                        return vec4(0.0);
                    vec3 coords_tex = niri_geo_to_tex * vec3(scaled, 1.0);
                    vec4 color = texture2D(niri_tex, coords_tex.st);
                    float crt = clamp(1.0 - abs(uv.y - 0.5) * 3.0, 0.0, 1.0) * p * 0.24;
                    color.rgb += crt * color.a;
                    return color * inv;
                }
            "
        }"#
        }
    };
    format!(
        "    animations {{\n\
        // Managed by Wibu-Shell (preset: {style})\n\
{body}\n\
        horizontal-view-movement {{\n\
            spring damping-ratio=0.92 stiffness=900 epsilon=0.0001\n\
        }}\n\
        window-movement {{\n\
            spring damping-ratio=0.90 stiffness=850 epsilon=0.0001\n\
        }}\n\
        window-resize {{\n\
            spring damping-ratio=0.95 stiffness=1000 epsilon=0.0001\n\
        }}\n\
        config-notification-open-close {{\n\
            spring damping-ratio=0.65 stiffness=1100 epsilon=0.001\n\
        }}\n\
        screenshot-ui-open {{\n\
            duration-ms 240\n\
            curve \"ease-out-quad\"\n\
        }}\n\
        overview-open-close {{\n\
            spring damping-ratio=0.90 stiffness=920 epsilon=0.0001\n\
        }}\n\
    }}\n"
    )
}

pub fn write_niri_animation(style: &str) -> Result<()> {
    let path = config_dir().join("niri/cfg/animation.kdl");
    let content = render_niri_animation_kdl(style);
    if fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
        atomic_write(&path, &content)?;
        let _ = std::process::Command::new("niri")
            .args(["msg", "action", "load-config-file"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    Ok(())
}

fn write_niri_layout(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let path = cfg.join("niri/cfg/layout.kdl");
    let Ok(existing) = fs::read_to_string(&path) else {
        return Ok(());
    };
    let updated = write_niri_layout_text(&existing, p);
    if updated != existing {
        atomic_write(&path, &updated)?;
        let _ = std::process::Command::new("niri")
            .args(["msg", "action", "load-config-file"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    Ok(())
}

fn render_gtk_css(p: &ThemePalette) -> String {
    let sidebar_bg = mix(&p.surface, &p.bg, 0.35);
    let destructive_fg = if p.is_dark { "#3b0914" } else { "#ffffff" };
    let unfocused_sel_fg = mix(&p.fg, &p.primary, 0.25);
    format!(
        "/* Generated by Wibu-Shell (wibud). Synced automatically with wallpaper/theme.\n\
   Imported from ~/.config/gtk-3.0/gtk.css and ~/.config/gtk-4.0/gtk.css. */\n\n\
/* libadwaita / adw-gtk3 named colours */\n\
@define-color accent_color {primary};\n\
@define-color accent_bg_color {primary};\n\
@define-color accent_fg_color {on_primary};\n\n\
@define-color destructive_color {red};\n\
@define-color destructive_bg_color {red};\n\
@define-color destructive_fg_color {destructive_fg};\n\
@define-color error_color {red};\n\
@define-color error_bg_color {red};\n\
@define-color error_fg_color {destructive_fg};\n\n\
@define-color window_bg_color {surface};\n\
@define-color window_fg_color {fg};\n\
@define-color view_bg_color {bg};\n\
@define-color view_fg_color {fg};\n\n\
@define-color headerbar_bg_color {surface_mid};\n\
@define-color headerbar_fg_color {fg};\n\
@define-color headerbar_border_color {border};\n\
@define-color headerbar_backdrop_color {surface};\n\n\
@define-color sidebar_bg_color {sidebar_bg};\n\
@define-color sidebar_fg_color {fg};\n\
@define-color sidebar_backdrop_color {surface};\n\n\
@define-color card_bg_color {surface_high};\n\
@define-color card_fg_color {fg};\n\
@define-color dialog_bg_color {surface_high};\n\
@define-color dialog_fg_color {fg};\n\
@define-color popover_bg_color {surface_high};\n\
@define-color popover_fg_color {fg};\n\
@define-color thumbnail_bg_color {surface_high};\n\
@define-color thumbnail_fg_color {fg};\n\
@define-color overview_bg_color {surface};\n\
@define-color overview_fg_color {fg};\n\n\
/* plain GTK3 themes (stock Adwaita etc.) read these older names */\n\
@define-color theme_bg_color {surface};\n\
@define-color theme_fg_color {fg};\n\
@define-color theme_base_color {bg};\n\
@define-color theme_text_color {fg};\n\
@define-color theme_selected_bg_color {primary};\n\
@define-color theme_selected_fg_color {on_primary};\n\
@define-color theme_unfocused_bg_color {surface};\n\
@define-color theme_unfocused_fg_color {muted_hi};\n\
@define-color theme_unfocused_base_color {bg};\n\
@define-color theme_unfocused_text_color {fg};\n\
@define-color theme_unfocused_selected_bg_color {secondary_cont};\n\
@define-color theme_unfocused_selected_fg_color {unfocused_sel_fg};\n\
@define-color insensitive_bg_color {surface_mid};\n\
@define-color insensitive_fg_color {muted};\n\
@define-color borders {border};\n\
@define-color unfocused_borders {border};\n\
@define-color link_color {primary};\n\
@define-color visited_link_color {tertiary};\n",
        primary = p.primary,
        on_primary = p.on_primary,
        red = p.red,
        destructive_fg = destructive_fg,
        surface = p.surface,
        fg = p.fg,
        bg = p.bg,
        surface_mid = p.surface_mid,
        border = p.border,
        sidebar_bg = sidebar_bg,
        surface_high = p.surface_high,
        muted_hi = p.muted_hi,
        secondary_cont = p.secondary_cont,
        unfocused_sel_fg = unfocused_sel_fg,
        muted = p.muted,
        tertiary = p.tertiary,
    )
}

fn preferred_icon_theme(is_dark: bool) -> &'static str {
    if is_dark {
        if Path::new("/usr/share/icons/Papirus-Dark").is_dir() {
            "Papirus-Dark"
        } else {
            "breeze-dark"
        }
    } else if Path::new("/usr/share/icons/Papirus-Light").is_dir() {
        "Papirus-Light"
    } else if Path::new("/usr/share/icons/Papirus").is_dir() {
        "Papirus"
    } else {
        "breeze"
    }
}

fn update_gtk_dark_pref(ini_path: &Path, is_dark: bool, is_gtk3: bool) {
    let Ok(raw) = fs::read_to_string(ini_path) else {
        return;
    };
    let val = if is_dark { "1" } else { "0" };
    let gtk_theme = if is_dark {
        "sekaipop-adw-gtk3-dark"
    } else {
        "adw-gtk3"
    };
    let icon_theme = preferred_icon_theme(is_dark);
    let mut found_dark = false;
    let mut found_icon = false;
    let mut out = String::with_capacity(raw.len() + 64);
    for line in raw.lines() {
        let tr = line.trim_start();
        if tr.starts_with("gtk-application-prefer-dark-theme") {
            out.push_str(&format!("gtk-application-prefer-dark-theme={val}\n"));
            found_dark = true;
        } else if is_gtk3 && tr.starts_with("gtk-theme-name=") {
            out.push_str(&format!("gtk-theme-name={gtk_theme}\n"));
        } else if tr.starts_with("gtk-icon-theme-name=") {
            out.push_str(&format!("gtk-icon-theme-name={icon_theme}\n"));
            found_icon = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !found_dark {
        out.push_str(&format!("gtk-application-prefer-dark-theme={val}\n"));
    }
    if !found_icon {
        out.push_str(&format!("gtk-icon-theme-name={icon_theme}\n"));
    }
    if out != raw {
        let _ = atomic_write(ini_path, &out);
    }
}

fn write_gtk_colors(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let css = render_gtk_css(p);
    for (sub, is_gtk3) in [("gtk-3.0", true), ("gtk-4.0", false)] {
        let dir = cfg.join(sub);
        if dir.is_dir() {
            let _ = atomic_write(&dir.join("sekaipop-colors.css"), &css);
            update_gtk_dark_pref(&dir.join("settings.ini"), p.is_dark, is_gtk3);
        }
    }
    let scheme = if p.is_dark {
        "prefer-dark"
    } else {
        "prefer-light"
    };
    let icon_theme = preferred_icon_theme(p.is_dark);
    let _ = std::process::Command::new("gsettings")
        .args(["set", "org.gnome.desktop.interface", "color-scheme", scheme])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let _ = std::process::Command::new("gsettings")
        .args(["set", "org.gnome.desktop.interface", "icon-theme", icon_theme])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    Ok(())
}

fn argb(alpha_hex: &str, hex: &str) -> String {
    format!("#{alpha_hex}{}", hex.trim_start_matches('#'))
}

fn render_qt6ct_palette(p: &ThemePalette) -> String {
    let light = mix(&p.surface_high, "#ffffff", 0.14);
    let alt_base = mix(&p.surface, &p.bg, 0.35);
    let tooltip_bg = mix(&p.surface_high, &p.surface_mid, 0.45);
    let unfocused_sel_fg = mix(&p.fg, &p.primary, 0.25);

    let active = [
        argb("ff", &p.fg),
        argb("ff", &p.surface_high),
        argb("ff", &light),
        argb("ff", &p.surface_high),
        argb("ff", &p.bg),
        argb("ff", &p.surface_mid),
        argb("ff", &p.fg),
        argb("ff", &p.fg),
        argb("ff", &p.fg),
        argb("ff", &p.bg),
        argb("ff", &p.surface),
        "#ff000000".to_string(),
        argb("ff", &p.primary),
        argb("ff", &p.on_primary),
        argb("ff", &p.primary),
        argb("ff", &p.tertiary),
        argb("ff", &alt_base),
        argb("ff", &p.surface),
        argb("ff", &p.fg),
        argb("ff", &tooltip_bg),
        argb("99", &p.muted_hi),
        argb("ff", &p.primary),
    ]
    .join(", ");

    let disabled = [
        argb("ff", &p.muted),
        argb("ff", &p.surface_mid),
        argb("ff", &light),
        argb("ff", &p.surface_high),
        argb("ff", &p.bg),
        argb("ff", &p.surface_mid),
        argb("ff", &p.muted),
        argb("ff", &p.muted),
        argb("ff", &p.muted),
        argb("ff", &alt_base),
        argb("ff", &p.surface),
        "#ff000000".to_string(),
        argb("ff", &p.border),
        argb("ff", &p.muted),
        argb("ff", &p.muted),
        argb("ff", &p.muted),
        argb("ff", &alt_base),
        argb("ff", &p.surface),
        argb("ff", &p.fg),
        argb("ff", &tooltip_bg),
        argb("66", &p.muted_hi),
        argb("ff", &p.muted),
    ]
    .join(", ");

    let inactive = [
        argb("ff", &p.fg),
        argb("ff", &p.surface_high),
        argb("ff", &light),
        argb("ff", &p.surface_high),
        argb("ff", &p.bg),
        argb("ff", &p.surface_mid),
        argb("ff", &p.fg),
        argb("ff", &p.fg),
        argb("ff", &p.fg),
        argb("ff", &p.bg),
        argb("ff", &p.surface),
        "#ff000000".to_string(),
        argb("ff", &p.secondary_cont),
        argb("ff", &unfocused_sel_fg),
        argb("ff", &p.primary),
        argb("ff", &p.tertiary),
        argb("ff", &alt_base),
        argb("ff", &p.surface),
        argb("ff", &p.fg),
        argb("ff", &tooltip_bg),
        argb("99", &p.muted_hi),
        argb("ff", &p.primary),
    ]
    .join(", ");

    format!(
        "[ColorScheme]\n\
active_colors={active}\n\
disabled_colors={disabled}\n\
inactive_colors={inactive}\n"
    )
}

fn write_qt6ct_colors(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let rendered = render_qt6ct_palette(p);
    for sub in ["qt6ct/colors", "qt5ct/colors"] {
        let dir = cfg.join(sub);
        if dir.is_dir() {
            let _ = atomic_write(&dir.join("sekaipop.conf"), &rendered);
        }
    }
    Ok(())
}

fn rgb_csv(hex: &str) -> String {
    let (r, g, b) = hex_to_rgb(hex);
    format!(
        "{},{},{}",
        (r * 255.0).round().clamp(0.0, 255.0) as u8,
        (g * 255.0).round().clamp(0.0, 255.0) as u8,
        (b * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn render_kdeglobals(p: &ThemePalette) -> String {
    let bg = rgb_csv(&p.bg);
    let surf = rgb_csv(&p.surface);
    let surf_alt = rgb_csv(&mix(&p.surface, &p.bg, 0.35));
    let surf_mid = rgb_csv(&p.surface_mid);
    let surf_high = rgb_csv(&p.surface_high);
    let fg = rgb_csv(&p.fg);
    let muted_hi = rgb_csv(&p.muted_hi);
    let pri = rgb_csv(&p.primary);
    let on_pri = rgb_csv(&p.on_primary);
    let ter = rgb_csv(&p.tertiary);
    let red = rgb_csv(&p.red);
    let green = rgb_csv(&p.green);
    let tt_bg = rgb_csv(&p.surface_high);
    let icon_theme = preferred_icon_theme(p.is_dark);

    format!(
        "[ColorEffects:Disabled]\n\
Color=56,56,56\n\
ColorAmount=0\n\
ColorEffect=0\n\
ContrastAmount=0.65\n\
ContrastEffect=1\n\
IntensityAmount=0.1\n\
IntensityEffect=2\n\n\
[ColorEffects:Inactive]\n\
ChangeSelectionColor=true\n\
Color=112,111,110\n\
ColorAmount=0.025\n\
ColorEffect=2\n\
ContrastAmount=0.1\n\
ContrastEffect=2\n\
Enable=false\n\
IntensityAmount=0\n\
IntensityEffect=0\n\n\
[Colors:Button]\n\
BackgroundAlternate={surf_mid}\n\
BackgroundNormal={surf_high}\n\
DecorationFocus={pri}\n\
DecorationHover={pri}\n\
ForegroundActive={pri}\n\
ForegroundInactive={muted_hi}\n\
ForegroundLink={pri}\n\
ForegroundNegative={red}\n\
ForegroundNeutral={ter}\n\
ForegroundNormal={fg}\n\
ForegroundPositive={green}\n\
ForegroundVisited={ter}\n\n\
[Colors:Complementary]\n\
BackgroundAlternate={surf_alt}\n\
BackgroundNormal={surf_mid}\n\
DecorationFocus={pri}\n\
DecorationHover={pri}\n\
ForegroundActive={pri}\n\
ForegroundInactive={muted_hi}\n\
ForegroundLink={pri}\n\
ForegroundNegative={red}\n\
ForegroundNeutral={ter}\n\
ForegroundNormal={fg}\n\
ForegroundPositive={green}\n\
ForegroundVisited={ter}\n\n\
[Colors:Header]\n\
BackgroundAlternate={surf_alt}\n\
BackgroundNormal={surf_mid}\n\
DecorationFocus={pri}\n\
DecorationHover={pri}\n\
ForegroundActive={pri}\n\
ForegroundInactive={muted_hi}\n\
ForegroundLink={pri}\n\
ForegroundNegative={red}\n\
ForegroundNeutral={ter}\n\
ForegroundNormal={fg}\n\
ForegroundPositive={green}\n\
ForegroundVisited={ter}\n\n\
[Colors:Selection]\n\
BackgroundAlternate={pri}\n\
BackgroundNormal={pri}\n\
DecorationFocus={pri}\n\
DecorationHover={pri}\n\
ForegroundActive={on_pri}\n\
ForegroundInactive={on_pri}\n\
ForegroundLink={on_pri}\n\
ForegroundNegative={red}\n\
ForegroundNeutral={ter}\n\
ForegroundNormal={on_pri}\n\
ForegroundPositive={green}\n\
ForegroundVisited={on_pri}\n\n\
[Colors:Tooltip]\n\
BackgroundAlternate={tt_bg}\n\
BackgroundNormal={tt_bg}\n\
DecorationFocus={pri}\n\
DecorationHover={pri}\n\
ForegroundActive={pri}\n\
ForegroundInactive={muted_hi}\n\
ForegroundLink={pri}\n\
ForegroundNegative={red}\n\
ForegroundNeutral={ter}\n\
ForegroundNormal={fg}\n\
ForegroundPositive={green}\n\
ForegroundVisited={ter}\n\n\
[Colors:View]\n\
BackgroundAlternate={surf_alt}\n\
BackgroundNormal={bg}\n\
DecorationFocus={pri}\n\
DecorationHover={pri}\n\
ForegroundActive={pri}\n\
ForegroundInactive={muted_hi}\n\
ForegroundLink={pri}\n\
ForegroundNegative={red}\n\
ForegroundNeutral={ter}\n\
ForegroundNormal={fg}\n\
ForegroundPositive={green}\n\
ForegroundVisited={ter}\n\n\
[Colors:Window]\n\
BackgroundAlternate={surf_alt}\n\
BackgroundNormal={surf}\n\
DecorationFocus={pri}\n\
DecorationHover={pri}\n\
ForegroundActive={pri}\n\
ForegroundInactive={muted_hi}\n\
ForegroundLink={pri}\n\
ForegroundNegative={red}\n\
ForegroundNeutral={ter}\n\
ForegroundNormal={fg}\n\
ForegroundPositive={green}\n\
ForegroundVisited={ter}\n\n\
[WM]\n\
activeBackground={surf_mid}\n\
activeBlend={fg}\n\
activeForeground={fg}\n\
inactiveBackground={surf}\n\
inactiveBlend={muted_hi}\n\
inactiveForeground={muted_hi}\n\n\
[General]\n\
ColorScheme=WibuSekai\n\n\
[Icons]\n\
Theme={icon_theme}\n"
    )
}

fn write_kdeglobals(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let path = cfg.join("kdeglobals");
    if path.is_file() {
        atomic_write(&path, &render_kdeglobals(p))?;
    }
    Ok(())
}

fn render_starship_toml(p: &ThemePalette) -> String {
    let ink_on_pri = &p.on_primary;
    let ink_on_ter = &p.on_primary;
    let chip_bg = &p.surface_high;
    let text_fg = &p.fg;
    let pri = &p.primary;
    let ter = &p.tertiary;
    let sec = &p.secondary;
    let err = &p.red;
    let ok = &p.green;
    let warn = &p.yellow;
    let muted = &p.muted_hi;
    format!(
        "# Generated by Wibu-Shell (wibud) — SekaiPop Dark Enamel Prompt\n\
add_newline = false\n\
command_timeout = 800\n\
format = \"\"\"\n\
[](fg:{pri})\
$os\
[](bg:{chip_bg} fg:{pri})\
$directory\
[](bg:{ter} fg:{chip_bg})\
$git_branch$git_status\
[](fg:{ter})\
  $rust$nodejs$python$cmd_duration\
$line_break\
$character\"\"\"\n\n\
[os]\n\
disabled = false\n\
style = \"bg:{pri} fg:{ink_on_pri} bold\"\n\
format = \"[$symbol ]($style)\"\n\n\
[os.symbols]\n\
Arch = \"󰣇\"\n\
CachyOS = \"󰣇\"\n\
Linux = \"\"\n\n\
[directory]\n\
style = \"bg:{chip_bg} fg:{text_fg} bold\"\n\
format = \"[ $path ]($style)\"\n\
truncation_length = 3\n\
truncation_symbol = \"…/\"\n\n\
[git_branch]\n\
symbol = \" \"\n\
style = \"bg:{ter} fg:{ink_on_ter} bold\"\n\
format = \"[ $symbol$branch ]($style)\"\n\n\
[git_status]\n\
style = \"bg:{ter} fg:{ink_on_ter}\"\n\
format = \"[$all_status$ahead_behind]($style)\"\n\n\
[rust]\n\
symbol = \" \"\n\
style = \"fg:{sec} bold\"\n\
format = \"[$symbol$version ]($style)\"\n\n\
[nodejs]\n\
symbol = \" \"\n\
style = \"fg:{ok} bold\"\n\
format = \"[$symbol$version ]($style)\"\n\n\
[python]\n\
symbol = \" \"\n\
style = \"fg:{warn} bold\"\n\
format = \"[$symbol$version ]($style)\"\n\n\
[cmd_duration]\n\
min_time = 1500\n\
style = \"fg:{muted}\"\n\
format = \"[󰔟 $duration ]($style)\"\n\n\
[character]\n\
success_symbol = \"[◆](fg:{pri} bold)\"\n\
error_symbol = \"[◆](fg:{err} bold)\"\n\
vimcmd_symbol = \"[◇](fg:{ter} bold)\"\n"
    )
}

fn write_starship(cfg: &Path, p: &ThemePalette) -> Result<()> {
    atomic_write(&cfg.join("starship.toml"), &render_starship_toml(p))
}

fn render_firefox_user_chrome(p: &ThemePalette) -> String {
    let tab_active = mix(&p.surface_high, &p.primary, 0.22);
    let url_bg = &p.surface_high;
    let bar_bg = &p.surface;
    let line = &p.sticker_border;
    let pri = &p.primary;
    let fg = &p.fg;
    let muted = &p.muted_hi;
    let on_pri = &p.on_primary;
    format!(
        "/* Generated by Wibu-Shell (wibud) — SekaiPop Dark Enamel Firefox Chrome */\n\
:root {{\n\
  --wibu-bg: {bg};\n\
  --wibu-bar: {bar_bg};\n\
  --wibu-surface: {url_bg};\n\
  --wibu-tab-active: {tab_active};\n\
  --wibu-line: {line};\n\
  --wibu-accent: {pri};\n\
  --wibu-on-accent: {on_pri};\n\
  --wibu-fg: {fg};\n\
  --wibu-muted: {muted};\n\
  --toolbar-bgcolor: var(--wibu-bar) !important;\n\
  --toolbar-color: var(--wibu-fg) !important;\n\
  --lwt-accent-color: var(--wibu-bg) !important;\n\
  --lwt-text-color: var(--wibu-fg) !important;\n\
  --toolbar-field-background-color: var(--wibu-surface) !important;\n\
  --toolbar-field-color: var(--wibu-fg) !important;\n\
  --toolbar-field-border-color: var(--wibu-line) !important;\n\
  --toolbar-field-focus-background-color: var(--wibu-bg) !important;\n\
  --toolbar-field-focus-border-color: var(--wibu-accent) !important;\n\
  --arrowpanel-background: var(--wibu-bar) !important;\n\
  --arrowpanel-color: var(--wibu-fg) !important;\n\
  --arrowpanel-border-color: var(--wibu-line) !important;\n\
  --chrome-content-separator-color: transparent !important;\n\
}}\n\n\
#navigator-toolbox {{\n\
  background-color: var(--wibu-bg) !important;\n\
  border-bottom: 1.5px solid var(--wibu-line) !important;\n\
}}\n\n\
#TabsToolbar {{\n\
  padding: 4px 6px 2px 6px !important;\n\
  background-color: var(--wibu-bg) !important;\n\
}}\n\n\
.tab-background {{\n\
  border-radius: 11px !important;\n\
  margin-block: 3px !important;\n\
  border: 1.2px solid transparent !important;\n\
  transition: background-color 140ms ease, border-color 140ms ease !important;\n\
}}\n\n\
.tab-background[selected=\"true\"] {{\n\
  background-color: var(--wibu-tab-active) !important;\n\
  border-color: var(--wibu-accent) !important;\n\
  box-shadow: 0 2px 0 var(--wibu-line) !important;\n\
}}\n\n\
.tabbrowser-tab:hover > .tab-stack > .tab-background:not([selected=\"true\"]) {{\n\
  background-color: var(--wibu-surface) !important;\n\
}}\n\n\
#nav-bar {{\n\
  background-color: var(--wibu-bar) !important;\n\
  border-top: none !important;\n\
  padding: 2px 6px !important;\n\
}}\n\n\
#urlbar-background {{\n\
  background-color: var(--wibu-surface) !important;\n\
  border-radius: 12px !important;\n\
  border: 1.4px solid var(--wibu-line) !important;\n\
}}\n\n\
#urlbar[focused=\"true\"] > #urlbar-background {{\n\
  background-color: var(--wibu-bg) !important;\n\
  border-color: var(--wibu-accent) !important;\n\
  box-shadow: 0 2px 0 var(--wibu-accent) !important;\n\
}}\n\n\
#PersonalToolbar {{\n\
  background-color: var(--wibu-bar) !important;\n\
  border-bottom: none !important;\n\
}}\n\n\
.tab-close-button {{\n\
  border-radius: 999px !important;\n\
}}\n\n\
#tabbrowser-tabs .tab-label {{\n\
  font-family: \"Google Sans Flex\", sans-serif !important;\n\
  font-weight: 600 !important;\n\
}}\n",
        bg = p.bg
    )
}

fn render_firefox_user_content(p: &ThemePalette) -> String {
    format!(
        "/* Generated by Wibu-Shell (wibud) — SekaiPop Firefox Internal Pages */\n\
@-moz-document url(\"about:home\"), url(\"about:newtab\"), url(\"about:blank\"), url(\"about:preferences\") {{\n\
  :root, body {{\n\
    background-color: {bg} !important;\n\
    color: {fg} !important;\n\
    --newtab-background-color: {bg} !important;\n\
    --newtab-background-color-secondary: {surf} !important;\n\
    --newtab-text-primary-color: {fg} !important;\n\
    --newtab-primary-action-background: {pri} !important;\n\
    --newtab-primary-action-background-dimmed: {sec_cont} !important;\n\
    --in-content-page-background: {bg} !important;\n\
    --in-content-box-background: {surf} !important;\n\
    --in-content-primary-button-background: {pri} !important;\n\
    --in-content-primary-button-text-color: {on_pri} !important;\n\
  }}\n\
  .top-site-outer .tile, .search-handoff-button {{\n\
    background-color: {surf_hi} !important;\n\
    border: 1.5px solid {line} !important;\n\
    border-radius: 16px !important;\n\
    box-shadow: 0 3px 0 {deep} !important;\n\
  }}\n\
}}\n",
        bg = p.bg,
        fg = p.fg,
        surf = p.surface,
        surf_hi = p.surface_high,
        line = p.sticker_border,
        deep = p.deep,
        pri = p.primary,
        on_pri = p.on_primary,
        sec_cont = p.secondary_cont,
    )
}

fn write_firefox_theme(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let mut roots = vec![cfg.join("mozilla/firefox")];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join(".mozilla/firefox"));
    }
    let user_chrome = render_firefox_user_chrome(p);
    let user_content = render_firefox_user_content(p);
    for root in roots {
        let Ok(rd) = fs::read_dir(&root) else {
            continue;
        };
        for ent in rd.flatten() {
            let prof = ent.path();
            if prof.is_dir() && prof.join("prefs.js").is_file() {
                let chrome = prof.join("chrome");
                let _ = atomic_write(&chrome.join("userChrome.css"), &user_chrome);
                let _ = atomic_write(&chrome.join("userContent.css"), &user_content);
            }
        }
    }
    Ok(())
}

fn render_mpv_configs(p: &ThemePalette) -> (String, String) {
    let mpv_conf = format!(
        "# Generated by Wibu-Shell (wibud) — SekaiPop MPV\n\
hwdec=auto-safe\n\
vo=gpu-next\n\
gpu-context=wayland\n\
keep-open=yes\n\
autofit-larger=85%x85%\n\
save-position-on-quit=yes\n\
osd-font=\"Google Sans Flex\"\n\
osd-font-size=28\n\
osd-color=\"{fg}\"\n\
osd-outline-color=\"{deep}\"\n\
osd-outline-size=2.0\n\
osd-back-color=\"#d8{bg_raw}\"\n\
osd-bar-align-y=0.92\n\
osd-bar-h=1.6\n\
osd-bar-w=52\n\
osd-bar-outline-size=1.2\n\
osd-border-style=outline-and-shadow\n\
sub-font=\"Google Sans Flex\"\n\
sub-color=\"{fg}\"\n\
sub-border-color=\"{deep}\"\n\
sub-border-size=2.2\n",
        fg = p.fg,
        deep = p.deep,
        bg_raw = p.bg.trim_start_matches('#'),
    );
    let osc_conf = format!(
        "# Generated by Wibu-Shell (wibud) — SekaiPop OSC\n\
layout=bottombar\n\
seekbarstyle=bar\n\
seekbarhandlesize=0.8\n\
timetotal=yes\n\
hidetimeout=1500\n\
fadeduration=200\n\
deadzonesize=0.8\n\
scalefullscreen=1.0\n\
background_color={bg_col}\n\
timecode_color={fg_col}\n\
title_color={pri_col}\n",
        bg_col = p.surface,
        fg_col = p.fg,
        pri_col = p.primary,
    );
    (mpv_conf, osc_conf)
}

fn write_mpv_theme(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let dir = cfg.join("mpv");
    let (mpv_conf, osc_conf) = render_mpv_configs(p);
    let _ = atomic_write(&dir.join("mpv.conf"), &mpv_conf);
    let _ = atomic_write(&dir.join("script-opts/osc.conf"), &osc_conf);
    Ok(())
}

fn write_cava_theme(cfg: &Path, p: &ThemePalette) -> Result<()> {
    let dir = cfg.join("cava/themes");
    if !dir.is_dir() {
        return Ok(());
    }
    let content = format!(
        "[color]\n\
background = '{}'\n\
foreground = '{}'\n\n\
gradient = 1\n\
gradient_count = 4\n\
gradient_color_1 = '{}'\n\
gradient_color_2 = '{}'\n\
gradient_color_3 = '{}'\n\
gradient_color_4 = '{}'\n",
        p.bg, p.primary, p.sticker_border, p.primary, p.tertiary, p.light_accent
    );
    atomic_write(&dir.join("wibu-sekai"), &content)
}

fn set_world_readable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o644));
}

fn atomic_write_readable(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text)?;
    set_world_readable(&tmp);
    fs::rename(&tmp, path)?;
    set_world_readable(path);
    Ok(())
}

fn detect_avatar_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let dir = home.join(".local/share/wibu-shell");
    let rd = fs::read_dir(&dir).ok()?;
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with("avatar")
            && (name.ends_with(".jpg") || name.ends_with(".png") || name.ends_with(".webp"))
        {
            return Some(ent.path());
        }
    }
    None
}

fn sync_asset_to_dir(src: &Path, dest_dir: &Path, stem: &str, extract_video: bool) -> Option<String> {
    let meta = fs::metadata(src).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let src_str = src.to_string_lossy();
    let is_vid = extract_video && is_video_ext(&src_str);
    let ext = if is_vid {
        "png".to_string()
    } else {
        src.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp"))
            .unwrap_or_else(|| "png".into())
    };
    let filename = format!("{stem}.{ext}");
    let dest = dest_dir.join(&filename);
    let stamp_path = dest_dir.join(format!("{stem}.meta"));
    let stamp = format!("{src_str}|{}|{mtime}|{filename}", meta.len());

    if dest.is_file()
        && fs::read_to_string(&stamp_path)
            .map(|s| s.trim() == stamp)
            .unwrap_or(false)
    {
        return Some(filename);
    }

    // Remove stale extensions for the same stem
    for old_ext in ["png", "jpg", "jpeg", "webp"] {
        if old_ext != ext {
            let _ = fs::remove_file(dest_dir.join(format!("{stem}.{old_ext}")));
        }
    }

    let tmp = dest_dir.join(format!(".{filename}.tmp"));
    let ok = if is_vid {
        std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-ss",
                "00:00:01",
                "-i",
                &src_str,
                "-frames:v",
                "1",
            ])
            .arg(&tmp)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        fs::copy(src, &tmp).is_ok()
    };

    if ok && tmp.is_file() {
        set_world_readable(&tmp);
        if fs::rename(&tmp, &dest).is_ok() {
            set_world_readable(&dest);
            let _ = atomic_write_readable(&stamp_path, &stamp);
            return Some(filename);
        }
    }
    let _ = fs::remove_file(&tmp);
    None
}

fn build_sddm_theme_json(
    p: &ThemePalette,
    shell_cfg: &wibu_proto::ShellConfig,
    wallpaper_file: Option<&str>,
    avatar_file: Option<&str>,
) -> Value {
    let is_mono = p.theme_preset.eq_ignore_ascii_case("mono");
    let mode = p.theme_mode.as_str();
    let (surface, surface_hover, surface_tile, surface_divider, line, line_shadow, ring_white, chip_fill, ink, ink_sub, number_fill, on_accent) =
        if mode == "light" {
            let surf = mix(&p.light_surface, &p.light_accent, 0.05);
            (
                surf,
                mix(&p.light_surface, &p.sticker_border, 0.09),
                mix(&p.light_surface, &p.light_accent, 0.14),
                mix(&p.light_surface, &p.sticker_border, 0.24),
                mix(&p.light_surface, &p.sticker_border, 0.72),
                mix(&p.sticker_border, "#000000", 0.35),
                p.light_surface.clone(),
                mix(&p.deep, &p.sticker_border, 0.45),
                p.sticker_border.clone(),
                mix(&p.sticker_border, &p.light_surface, 0.30),
                mix(&p.deep, &p.sticker_border, 0.30),
                mix(&p.deep, &p.sticker_border, 0.35),
            )
        } else if mode == "darker" {
            let surf = mix(&p.deep, "#000000", 0.40);
            (
                surf.clone(),
                mix(&surf, &p.primary_cont, 0.30),
                mix(&surf, &p.primary_cont, 0.22),
                mix(&surf, &p.light_accent, 0.24),
                mix(&p.sticker_border, "#000000", 0.32),
                mix(&p.deep, "#000000", 0.72),
                mix(&surf, &p.light_surface, 0.48),
                mix(&p.deep, "#000000", 0.50),
                p.fg.clone(),
                mix(&p.fg, &surf, 0.34),
                mix(&p.deep, "#000000", 0.55),
                mix(&p.deep, &p.sticker_border, 0.30),
            )
        } else {
            let surf = mix(&p.deep, &p.primary_cont, 0.20);
            (
                surf.clone(),
                mix(&surf, &p.primary_cont, 0.42),
                mix(&surf, &p.primary_cont, 0.30),
                mix(&surf, &p.light_accent, 0.28),
                p.sticker_border.clone(),
                mix(&p.deep, "#000000", 0.48),
                mix(&p.light_surface, &p.sticker_border, 0.04),
                mix(&p.deep, &p.sticker_border, 0.48),
                p.fg.clone(),
                mix(&p.fg, &surf, 0.32),
                mix(&p.deep, "#000000", 0.36),
                mix(&p.deep, &p.sticker_border, 0.26),
            )
        };

    let (coral, yellow, green, pink, lavender) = if is_mono {
        ("#b2b2b2", "#e8e8e8", "#c0c0c0", "#dadada", "#cccccc")
    } else {
        ("#f46c8a", "#ffe066", p.green.as_str(), "#ff92c0", "#b8a0e8")
    };

    let username = std::env::var("USER").unwrap_or_else(|_| "user".into());
    let updated_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    json!({
        "bg": p.bg,
        "deep": p.deep,
        "surface": surface,
        "surfaceHover": surface_hover,
        "surfaceTile": surface_tile,
        "surfaceDivider": surface_divider,
        "line": line,
        "lineShadow": line_shadow,
        "ringWhite": ring_white,
        "chipFill": chip_fill,
        "accentMint": p.light_accent,
        "accentCyan": p.primary,
        "accentAlt": p.tertiary,
        "secondary": p.secondary,
        "ink": ink,
        "inkSub": ink_sub,
        "numberFill": number_fill,
        "onAccent": on_accent,
        "coral": coral,
        "yellow": yellow,
        "green": green,
        "pink": pink,
        "lavender": lavender,
        "themePreset": p.theme_preset,
        "themeMode": p.theme_mode,
        "isDark": p.is_dark,
        "isMono": is_mono,
        "lockStyle": shell_cfg.lock_style,
        "clock24h": shell_cfg.clock_24h,
        "transitionStyle": shell_cfg.transition_style,
        "username": username,
        "wallpaperFile": wallpaper_file.unwrap_or(""),
        "avatarFile": avatar_file.unwrap_or(""),
        "updatedUnix": updated_unix
    })
}

fn write_sddm_sync(p: &ThemePalette, shell_cfg: &wibu_proto::ShellConfig) -> Result<()> {
    let wall_src = detect_current_wallpaper();
    let avatar_src = detect_avatar_path();

    let sys_dir = Path::new("/var/lib/wibu-shell/sddm-sync");
    let mut wall_file: Option<String> = None;
    let mut avatar_file: Option<String> = None;

    if sys_dir.is_dir() {
        if !wall_src.is_empty() {
            wall_file = sync_asset_to_dir(Path::new(&wall_src), sys_dir, "wallpaper", true);
        }
        if let Some(av) = &avatar_src {
            avatar_file = sync_asset_to_dir(av, sys_dir, "avatar", false);
        }
        let val = build_sddm_theme_json(p, shell_cfg, wall_file.as_deref(), avatar_file.as_deref());
        if let Ok(text) = serde_json::to_string_pretty(&val) {
            let _ = atomic_write_readable(&sys_dir.join("theme.json"), &(text + "\n"));
        }
    }

    // Always write user-cache mirror for diagnostics & test mode
    let mirror = build_sddm_theme_json(
        p,
        shell_cfg,
        if wall_src.is_empty() { None } else { Some(wall_src.as_str()) },
        avatar_src.as_deref().and_then(|a| a.to_str()),
    );
    if let Ok(text) = serde_json::to_string_pretty(&mirror) {
        let _ = atomic_write(&cache_dir().join("wibu-shell/sddm-theme.json"), &(text + "\n"));
    }
    Ok(())
}

pub fn sync_apps() -> Result<ThemePalette> {
    let cfg = crate::config::load_config();
    let p = load_palette_for_config(&cfg);
    sync_apps_with_cfg(&p, &cfg)?;
    Ok(p)
}

pub fn sync_apps_with(p: &ThemePalette) -> Result<()> {
    let shell_cfg = crate::config::load_config();
    sync_apps_with_cfg(p, &shell_cfg)
}

pub fn sync_apps_with_cfg(p: &ThemePalette, shell_cfg: &wibu_proto::ShellConfig) -> Result<()> {
    let cfg = config_dir();
    let _ = write_alacritty(&cfg, p);
    let _ = write_btop(&cfg, p);
    let _ = write_fastfetch(&cfg, p, &shell_cfg.theme_preset);
    let _ = write_starship(&cfg, p);
    let _ = write_zed(&cfg, p);
    let _ = write_yazi_theme(&cfg, p);
    let _ = write_fish_palette(p);
    let _ = write_vesktop_theme(&cfg, p);
    let _ = write_firefox_theme(&cfg, p);
    let _ = write_mpv_theme(&cfg, p);
    let _ = write_niri_layout(&cfg, p);
    let _ = write_gtk_colors(&cfg, p);
    let _ = write_qt6ct_colors(&cfg, p);
    let _ = write_kdeglobals(&cfg, p);
    let _ = write_cava_theme(&cfg, p);
    let _ = write_sddm_sync(p, shell_cfg);
    Ok(())
}

/// Lightweight background watcher for external wallpaper updates (e.g. `skwd-helm` CLI)
/// so SDDM sync and desktop colors stay connected automatically.
pub async fn run_wallpaper_sync_watcher(
    config: std::sync::Arc<tokio::sync::RwLock<wibu_proto::ShellConfig>>,
) {
    use std::time::Duration;
    let watch_path = cache_dir().join("skwd-wall-v2/last-wallpaper.json");
    let mut last_sig: Option<(u64, u64)> = None;

    loop {
        if let Ok(meta) = fs::metadata(&watch_path) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let sig = (meta.len(), mtime);
            if last_sig.is_some() && last_sig != Some(sig) {
                let cfg = config.read().await.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    let p = load_palette_for_config(&cfg);
                    let _ = sync_apps_with_cfg(&p, &cfg);
                })
                .await;
            }
            last_sig = Some(sig);
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

// ---------------------------------------------------------------------------
// Native Wallpaper & Matugen Scheme Studio Backend
// ---------------------------------------------------------------------------

pub fn detect_current_wallpaper() -> String {
    let skwd = cache_dir().join("skwd-wall-v2/last-wallpaper.json");
    if let Ok(raw) = fs::read_to_string(&skwd)
        && let Ok(v) = serde_json::from_str::<Value>(&raw)
        && let Some(p) = v.get("path").and_then(|x| x.as_str())
        && Path::new(p).is_file()
    {
        return p.to_string();
    }
    let wibu_last = cache_dir().join("wibu-shell/last-wallpaper.txt");
    if let Ok(raw) = fs::read_to_string(&wibu_last) {
        let p = raw.trim();
        if !p.is_empty() && Path::new(p).is_file() {
            return p.to_string();
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    for cand in [
        home.join("Pictures/Wallpapers/ibuki.jpg"),
        home.join("Pictures/Wallpapers/wallpaper.jpg"),
    ] {
        if cand.is_file() {
            return cand.to_string_lossy().to_string();
        }
    }
    let wdir = home.join("Pictures/Wallpapers");
    if let Ok(rd) = fs::read_dir(&wdir) {
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let ps = p.to_string_lossy().to_string();
            if p.is_file() && is_image_ext(&ps) {
                return ps;
            }
        }
    }
    String::new()
}

fn fnv_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn is_video_ext(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    [".mp4", ".mkv", ".webm", ".mov", ".avi", ".m4v", ".gif"]
        .iter()
        .any(|ext| low.ends_with(ext))
}

fn is_image_ext(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".bmp"]
        .iter()
        .any(|ext| low.ends_with(ext))
}

fn ensure_wall_thumb(src: &str) -> Option<String> {
    let p = Path::new(src);
    if !p.is_file() {
        return None;
    }
    let dir = cache_dir().join("wibu-shell/wall-thumbs");
    let _ = fs::create_dir_all(&dir);
    let dest = dir.join(format!("{}.png", fnv_hex(src)));
    if dest.is_file() && dest.metadata().map(|m| m.len() > 256).unwrap_or(false) {
        return Some(dest.to_string_lossy().to_string());
    }
    // Generate crisp 384px-wide PNG thumbnail once via ffmpeg (handles jpg/png/webp/mp4/gif!)
    let mut args: Vec<&str> = vec!["-y", "-loglevel", "error"];
    if is_video_ext(src) {
        args.extend(["-ss", "00:00:01"]);
    }
    args.extend([
        "-i",
        src,
        "-vf",
        "scale=384:-1:force_original_aspect_ratio=decrease",
        "-frames:v",
        "1",
    ]);
    let ok = std::process::Command::new("ffmpeg")
        .args(&args)
        .arg(&dest)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok && dest.is_file() {
        return Some(dest.to_string_lossy().to_string());
    }
    if src.to_ascii_lowercase().ends_with(".png") {
        return Some(src.to_string());
    }
    None
}

pub fn list_wallpapers(cfg: &wibu_proto::ShellConfig) -> wibu_proto::WallpaperStudioSnapshot {
    let current = detect_current_wallpaper();
    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::new();

    // 1. Query skwd-helm library if available
    if let Ok(out) = std::process::Command::new("skwd-helm")
        .args(["list", "--json"])
        .output()
        && out.status.success()
        && let Ok(val) = serde_json::from_slice::<Value>(&out.stdout)
        && let Some(arr) = val
            .as_array()
            .or_else(|| val.get("wallpapers").and_then(|v| v.as_array()))
            .or_else(|| val.get("items").and_then(|v| v.as_array()))
    {
        for ent in arr.iter().take(48) {
            let path = ent
                .get("path")
                .or_else(|| ent.get("file"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if path.is_empty() || !Path::new(&path).is_file() || !seen.insert(path.clone()) {
                continue;
            }
            let name = ent
                .get("name")
                .and_then(|v| v.as_str())
                .map(String::from)
                .unwrap_or_else(|| {
                    Path::new(&path)
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Wallpaper".into())
                });
            let kind = if is_video_ext(&path) { "video" } else { "static" }.to_string();
            let thumb_path = ent
                .get("thumb")
                .and_then(|v| v.as_str())
                .filter(|t| t.to_ascii_lowercase().ends_with(".png") && Path::new(t).is_file())
                .map(String::from)
                .or_else(|| ensure_wall_thumb(&path));
            items.push(wibu_proto::WallpaperEntry {
                active: path == current,
                path,
                name,
                kind,
                thumb_path,
            });
        }
    }

    // 2. Scan ~/Pictures/Wallpapers directly
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let wdir = home.join("Pictures/Wallpapers");
    if let Ok(rd) = fs::read_dir(&wdir) {
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if !p.is_file() {
                continue;
            }
            let ps = p.to_string_lossy().to_string();
            if !(is_image_ext(&ps) || is_video_ext(&ps)) || !seen.insert(ps.clone()) {
                continue;
            }
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Wallpaper".into());
            let kind = if is_video_ext(&ps) { "video" } else { "static" }.to_string();
            let thumb_path = ensure_wall_thumb(&ps);
            items.push(wibu_proto::WallpaperEntry {
                active: ps == current,
                path: ps,
                name,
                kind,
                thumb_path,
            });
        }
    }

    wibu_proto::WallpaperStudioSnapshot {
        items,
        current_path: current,
        scheme: cfg.matugen_scheme.clone(),
        contrast: cfg.matugen_contrast,
        rgb_sync_wallpaper: cfg.rgb_sync_wallpaper,
        shader: normalize_wallpaper_shader(&cfg.wallpaper_shader),
        duration_ms: cfg.wallpaper_duration_ms.clamp(300, 2400),
    }
}

pub fn normalize_wallpaper_shader(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "chromatic-bloom" | "chromatic" | "bloom" => "chromatic-bloom".into(),
        "ink-splash" | "ink" => "ink-splash".into(),
        "sand-galaxy" | "galaxy" | "sand" => "sand-galaxy".into(),
        "zoom-blur-pull" | "zoom" | "zoom-pull" => "zoom-blur-pull".into(),
        "soft-warp-fade" | "soft-warp" | "warp" => "soft-warp-fade".into(),
        "voronoi-shatter" | "voronoi" | "crystal" | "shatter" => "voronoi-shatter".into(),
        "plasma-flow" | "plasma" => "plasma-flow".into(),
        "sunlit-arcade" | "arcade" => "sunlit-arcade".into(),
        "crosswarp" => "crosswarp".into(),
        "random" | "mix" | "auto" => "random".into(),
        _ => "chromatic-bloom".into(),
    }
}

fn patch_skwd_transition_json(existing: &str, shader: &str, duration_ms: u32) -> String {
    let mut root: Value = serde_json::from_str(existing).unwrap_or_else(|_| json!({}));
    if !root.is_object() {
        root = json!({});
    }
    let clean_shader = normalize_wallpaper_shader(shader);
    let clean_ms = duration_ms.clamp(300, 2400);
    if let Some(obj) = root.as_object_mut() {
        let entry = obj.entry("transition").or_insert_with(|| json!({}));
        if !entry.is_object() {
            *entry = json!({});
        }
        if let Some(t) = entry.as_object_mut() {
            t.insert("enabled".into(), Value::Bool(true));
            t.insert("shader".into(), Value::String(clean_shader));
            t.insert("durationMs".into(), Value::from(clean_ms));
            t.insert("fps".into(), Value::from(144));
            t.insert("sandFps".into(), Value::from(144));
            t.insert("sandQuality".into(), Value::String("high".into()));
            t.insert("preview".into(), Value::Bool(true));
            t.insert("previewFps".into(), Value::from(144));
        }
    }
    serde_json::to_string_pretty(&root).unwrap_or_else(|_| "{}".into())
}

/// Syncs 144Hz GPU Vulkan transition settings into `~/.config/skwd-wall-v2/config.json`
/// so `skwd-walld` / `skwd-wall-vk` picks up shader & speed live with zero restart.
pub fn write_skwd_transition_config(shader: &str, duration_ms: u32) -> Result<()> {
    let path = config_dir().join("skwd-wall-v2/config.json");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let updated = patch_skwd_transition_json(&existing, shader, duration_ms);
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&tmp, format!("{updated}\n"))?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn run_matugen_on(src: &str, scheme: &str, contrast: f32) -> Result<ThemePalette> {
    if src.is_empty() || !Path::new(src).is_file() {
        return sync_apps();
    }
    let cache = cache_dir().join("wibu-shell");
    let matugen_dir = cache.join("matugen");
    fs::create_dir_all(&matugen_dir)?;

    let img_path = if is_video_ext(src) {
        let frame = cache.join("video-frame.png");
        let ok = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-ss", "00:00:01", "-i", src, "-frames:v", "1"])
            .arg(&frame)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            || std::process::Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-i", src, "-frames:v", "1"])
                .arg(&frame)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        if ok && frame.is_file() {
            frame
        } else {
            PathBuf::from(src)
        }
    } else {
        PathBuf::from(src)
    };

    let c_str = format!("{:.2}", contrast.clamp(-1.0, 1.0));
    let out = std::process::Command::new("matugen")
        .args([
            "image",
            &img_path.to_string_lossy(),
            "--mode",
            "dark",
            "--type",
            scheme,
            "--contrast",
            &c_str,
            "--source-color-index",
            "0",
            "--json",
            "hex",
        ])
        .output()?;
    if out.status.success() && !out.stdout.is_empty() {
        let target = matugen_dir.join("colors.json");
        let tmp = matugen_dir.join(format!("colors.{}.tmp", std::process::id()));
        fs::write(&tmp, &out.stdout)?;
        fs::rename(tmp, target)?;
    }

    let user_matugen = config_dir().join("matugen/config.toml");
    if user_matugen.is_file() {
        let _ = std::process::Command::new("matugen")
            .args([
                "image",
                &img_path.to_string_lossy(),
                "--config",
                &user_matugen.to_string_lossy(),
                "--mode",
                "dark",
                "--type",
                scheme,
                "--contrast",
                &c_str,
                "--source-color-index",
                "0",
                "--quiet",
            ])
            .status();
    }

    sync_apps()
}

pub fn apply_wallpaper(
    path: &str,
    output: Option<&str>,
    cfg: &wibu_proto::ShellConfig,
) -> Result<ThemePalette> {
    let _ = write_skwd_transition_config(&cfg.wallpaper_shader, cfg.wallpaper_duration_ms);
    let clean_out = output
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
    let mut cmd = std::process::Command::new("skwd-helm");
    cmd.args(["apply", path]);
    if let Some(out) = clean_out {
        cmd.args(["-o", out]);
    }
    let skwd_ok = cmd.status().map(|s| s.success()).unwrap_or(false);
    if !skwd_ok {
        let mut fb = std::process::Command::new("swww");
        fb.args(["img", path]);
        if let Some(out) = clean_out {
            fb.args(["-o", out]);
        }
        let _ = fb.status();
    }
    // Only update global lockscreen/SDDM reference when applying to All or internal laptop panel.
    let update_global = clean_out.is_none_or(|o| o.starts_with("eDP") || o.starts_with("LVDS"));
    if update_global {
        let cache = cache_dir().join("wibu-shell");
        let _ = fs::create_dir_all(&cache);
        let _ = fs::write(cache.join("last-wallpaper.txt"), path);
        if cfg.theme_preset.eq_ignore_ascii_case("matugen") {
            let _ = run_matugen_on(path, &cfg.matugen_scheme, cfg.matugen_contrast);
        }
    }
    let palette = load_palette_for_config(cfg);
    if update_global {
        let _ = sync_apps_with_cfg(&palette, cfg);
    }
    Ok(palette)
}

pub fn apply_random_wallpaper(
    output: Option<&str>,
    cfg: &wibu_proto::ShellConfig,
) -> Result<ThemePalette> {
    let snap = list_wallpapers(cfg);
    let cur = snap.current_path;
    let candidates: Vec<&str> = snap
        .items
        .iter()
        .map(|it| it.path.as_str())
        .filter(|p| *p != cur)
        .collect();
    if !candidates.is_empty() {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize ^ (d.as_secs() as usize))
            .unwrap_or(0);
        let pick = candidates[seed % candidates.len()];
        return apply_wallpaper(pick, output, cfg);
    }
    let _ = write_skwd_transition_config(&cfg.wallpaper_shader, cfg.wallpaper_duration_ms);
    let mut cmd = std::process::Command::new("skwd-helm");
    cmd.arg("random");
    if let Some(out) = output
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
    {
        cmd.args(["-o", out]);
    }
    let _ = cmd.status();
    std::thread::sleep(std::time::Duration::from_millis(250));
    let next_cur = detect_current_wallpaper();
    if cfg.theme_preset.eq_ignore_ascii_case("matugen") {
        let _ = run_matugen_on(&next_cur, &cfg.matugen_scheme, cfg.matugen_contrast);
    }
    let palette = load_palette_for_config(cfg);
    let _ = sync_apps_with_cfg(&palette, cfg);
    Ok(palette)
}

pub fn step_wallpaper(
    delta: i32,
    output: Option<&str>,
    cfg: &wibu_proto::ShellConfig,
) -> Result<ThemePalette> {
    let snap = list_wallpapers(cfg);
    if snap.items.is_empty() {
        return Ok(load_palette_for_config(cfg));
    }
    let len = snap.items.len() as i32;
    let cur_idx = snap
        .items
        .iter()
        .position(|it| it.path == snap.current_path)
        .unwrap_or(0) as i32;
    let step = if delta == 0 { 1 } else { delta };
    let next_idx = (cur_idx + step).rem_euclid(len) as usize;
    let next_path = snap.items[next_idx].path.clone();
    apply_wallpaper(&next_path, output, cfg)
}

pub fn parse_primary_rgb(p: &ThemePalette) -> (u8, u8, u8) {
    let (r, g, b) = hex_to_rgb(&p.primary);
    (
        (r * 255.0).round().clamp(0.0, 255.0) as u8,
        (g * 255.0).round().clamp(0.0, 255.0) as u8,
        (b * 255.0).round().clamp(0.0, 255.0) as u8,
    )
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

    #[test]
    fn niri_gtk_qt_and_sddm_writers_stay_in_sync() {
        let mut cfg = wibu_proto::ShellConfig {
            theme_preset: "titanium".into(),
            theme_mode: "dark".into(),
            ..Default::default()
        };
        let p = load_palette_for_config(&cfg);

        let sample_kdl = "    layout {\n        focus-ring { // wibu-shell:niri:focus-ring\n            width 3\n            active-gradient from=\"#6ee6e3\" to=\"#b2c8e8\" angle=45\n            inactive-color \"#166d6c\"\n        }\n        shadow { // wibu-shell:niri:shadow\n            on\n            color \"#80d5d348\"\n            inactive-color \"#090f0f88\"\n        }\n    }\n";
        let kdl = write_niri_layout_text(sample_kdl, &p);
        assert!(kdl.contains(&format!("from=\"{}\"", p.primary)));
        assert!(kdl.contains(&format!("to=\"{}\"", p.tertiary)));
        assert!(kdl.contains(&format!("color \"{}cc\"", p.deep)));
        assert!(kdl.contains("width 3"));

        let st = render_starship_toml(&p);
        assert!(st.contains(&p.primary));
        assert!(st.contains("◆"));
        let ff_chrome = render_firefox_user_chrome(&p);
        assert!(ff_chrome.contains("--wibu-accent:"));
        assert!(ff_chrome.contains(&p.primary));

        let gtk = render_gtk_css(&p);
        assert!(gtk.contains(&format!("@define-color accent_color {};", p.primary)));
        assert!(gtk.contains(&format!("@define-color window_bg_color {};", p.surface)));

        let qt = render_qt6ct_palette(&p);
        for line in qt.lines().filter(|l| l.contains("_colors=")) {
            let count = line.split(',').count();
            assert_eq!(count, 22, "Qt6ct palette must have 22 entries");
        }

        let sddm_dark = build_sddm_theme_json(&p, &cfg, Some("wallpaper.png"), Some("avatar.jpg"));
        assert_eq!(sddm_dark["themePreset"], "titanium");
        assert_eq!(sddm_dark["accentCyan"], p.primary);
        assert_eq!(sddm_dark["wallpaperFile"], "wallpaper.png");

        cfg.theme_preset = "mono".into();
        let p_mono = load_palette_for_config(&cfg);
        let sddm_mono = build_sddm_theme_json(&p_mono, &cfg, None, None);
        assert_eq!(sddm_mono["isMono"], true);
        assert_eq!(sddm_mono["coral"], "#b2b2b2");

        // GPU Vulkan skwd transition config patching
        assert_eq!(normalize_wallpaper_shader("ink"), "ink-splash");
        assert_eq!(normalize_wallpaper_shader("galaxy"), "sand-galaxy");
        assert_eq!(normalize_wallpaper_shader("unknown-xyz"), "chromatic-bloom");
        let patched = patch_skwd_transition_json(r#"{"theme":{"engine":"matugen"}}"#, "sand-galaxy", 1350);
        let pv: Value = serde_json::from_str(&patched).expect("valid skwd json");
        assert_eq!(pv["theme"]["engine"], "matugen");
        assert_eq!(pv["transition"]["shader"], "sand-galaxy");
        assert_eq!(pv["transition"]["durationMs"], 1350);
        assert_eq!(pv["transition"]["fps"], 144);
        assert_eq!(pv["transition"]["enabled"], true);
    }

    #[test]
    fn all_18_presets_produce_valid_hex_and_readable_light_mode() {
        assert_eq!(UNIT_DEFS.len(), 18);
        for def in UNIT_DEFS {
            for mode in ["dark", "darker", "light"] {
                let cfg = wibu_proto::ShellConfig {
                    theme_preset: def.id.into(),
                    theme_mode: mode.into(),
                    ..Default::default()
                };
                let p = load_palette_for_config(&cfg);
                for h in [
                    &p.bg, &p.surface, &p.fg, &p.primary, &p.tertiary,
                    &p.red, &p.green, &p.yellow, &p.magenta,
                ] {
                    assert!(
                        h.starts_with('#') && h.len() == 7,
                        "bad hex {h} for {}/{mode}",
                        def.id
                    );
                }
                if mode == "light" {
                    let (_, rl, _) = {
                        let (r, g, b) = hex_to_rgb(&p.red);
                        rgb_to_hls(r, g, b)
                    };
                    assert!(
                        rl < 0.55,
                        "light-mode red too pale ({rl:.2}) for {}",
                        def.id
                    );
                    let (_, fl, _) = {
                        let (r, g, b) = hex_to_rgb(&p.fg);
                        rgb_to_hls(r, g, b)
                    };
                    assert!(
                        fl < 0.55,
                        "light-mode fg too pale ({fl:.2}) for {}",
                        def.id
                    );
                }
                let st = render_starship_toml(&p);
                assert!(st.contains(&p.primary));
            }
        }
    }
}
