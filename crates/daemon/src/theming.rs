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
        id: "mono",
        border: "#444444",
        accent_a: "#f0f0f0",
        accent_b: "#bdbdbd",
        deep: "#1a1a1a",
        mono: true,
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
        ("#d4d4d4".into(), "#bcbcbc".into(), "#e2e2e2".into(), "#a8a8a8".into())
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
    let content = format!(
        "# Generated by Wibu-Shell (wibud). Re-written automatically with wallpaper/theme.\n\
[colors.primary]\n\
background = \"{}\"\n\
foreground = \"{}\"\n\
dim_foreground = \"{}\"\n\
bright_foreground = \"#ffffff\"\n\n\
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
white = \"#ffffff\"\n",
        p.bg,
        p.fg,
        p.muted_hi,
        p.on_primary,
        p.primary,
        p.on_primary,
        p.tertiary,
        p.fg,
        p.secondary_cont,
        p.on_primary,
        p.secondary,
        p.on_primary,
        p.primary,
        mix(&p.surface_high, &p.muted, 0.45),
        p.red,
        p.green,
        p.yellow,
        p.blue,
        p.magenta,
        p.cyan,
        p.fg,
        p.muted_hi,
        mix(&p.red, "#ffffff", 0.18),
        mix(&p.green, "#ffffff", 0.18),
        mix(&p.yellow, "#ffffff", 0.18),
        mix(&p.blue, "#ffffff", 0.18),
        mix(&p.magenta, "#ffffff", 0.18),
        mix(&p.cyan, "#ffffff", 0.18),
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

fn write_fastfetch(cfg: &Path, p: &ThemePalette) -> Result<()> {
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
            { "type": "custom", "key": format!("{{#{}}}│ 󰀻 Shell UI   │", p.primary), "format": format!("Wibu-Shell {{#{}}}(Matugen {{#{}}}{}{{#{}}})", p.muted, p.primary, p.primary, p.muted) },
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

    let theme = json!({
        "$schema": "https://zed.dev/schema/themes/v0.2.0.json",
        "name": "Wibu Matugen",
        "author": "Wibu-Shell",
        "themes": [{
            "name": "Wibu Matugen",
            "appearance": "dark",
            "style": Value::Object(style)
        }]
    });
    let text = serde_json::to_string_pretty(&theme)? + "\n";
    atomic_write(&cfg.join("zed/themes/wibu-matugen.json"), &text)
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
    let content = format!(
        "# Generated by Wibu-Shell (wibud). Synced automatically with wallpaper/theme.\n\
set -g _sp_primary \"{}\"\n\
set -g _sp_tertiary \"{}\"\n\
set -g _sp_green \"{}\"\n\
set -g _sp_yellow \"{}\"\n\
set -g _sp_red \"{}\"\n\
set -g _sp_muted \"{}\"\n",
        p.primary.trim_start_matches('#'),
        p.tertiary.trim_start_matches('#'),
        p.green.trim_start_matches('#'),
        p.yellow.trim_start_matches('#'),
        p.red.trim_start_matches('#'),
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
        }
    }
    Ok(())
}

pub fn sync_apps() -> Result<ThemePalette> {
    let p = load_palette();
    sync_apps_with(&p)?;
    Ok(p)
}

pub fn sync_apps_with(p: &ThemePalette) -> Result<()> {
    let cfg = config_dir();
    let _ = write_alacritty(&cfg, p);
    let _ = write_btop(&cfg, p);
    let _ = write_fastfetch(&cfg, p);
    let _ = write_zed(&cfg, p);
    let _ = write_yazi_theme(&cfg, p);
    let _ = write_fish_palette(p);
    let _ = write_vesktop_theme(&cfg, p);
    Ok(())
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
    // Generate crisp small 320px-wide PNG thumbnail once via ffmpeg (handles jpg/png/webp/mp4/gif!)
    let mut args: Vec<&str> = vec!["-y", "-loglevel", "error"];
    if is_video_ext(src) {
        args.extend(["-ss", "00:00:01"]);
    }
    args.extend([
        "-i",
        src,
        "-vf",
        "scale=320:-1:force_original_aspect_ratio=decrease",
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
    }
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

pub fn apply_wallpaper(path: &str, cfg: &wibu_proto::ShellConfig) -> Result<ThemePalette> {
    let skwd_ok = std::process::Command::new("skwd-helm")
        .args(["apply", path])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !skwd_ok {
        let _ = std::process::Command::new("swww")
            .args(["img", path])
            .status();
        let cache = cache_dir().join("wibu-shell");
        let _ = fs::create_dir_all(&cache);
        let _ = fs::write(cache.join("last-wallpaper.txt"), path);
    }
    run_matugen_on(path, &cfg.matugen_scheme, cfg.matugen_contrast)
}

pub fn apply_random_wallpaper(cfg: &wibu_proto::ShellConfig) -> Result<ThemePalette> {
    let _ = std::process::Command::new("skwd-helm")
        .arg("random")
        .status();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let cur = detect_current_wallpaper();
    run_matugen_on(&cur, &cfg.matugen_scheme, cfg.matugen_contrast)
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
}
