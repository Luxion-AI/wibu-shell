//! Unified `~/.config/wibu-shell/config.toml` loader & atomic writer shared between `wibud` & `wibu-ui`.

use anyhow::Result;
use std::path::PathBuf;
use wibu_proto::ShellConfig;

fn config_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".config")
        })
        .join("wibu-shell/config.toml")
}

fn parse_bool(val: &str) -> bool {
    matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

pub fn parse_toml_str(raw: &str) -> ShellConfig {
    let mut cfg = ShellConfig::default();
    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') || s.starts_with('[') {
            continue;
        }
        let Some((k, v)) = s.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"')
            .trim_matches('\'');
        match key {
            "depth_effect" if !val.is_empty() => cfg.depth_effect = val.to_ascii_lowercase(),
            "osd_timeout_ms" => {
                if let Ok(ms) = val.parse::<u64>() {
                    cfg.osd_timeout_ms = ms.clamp(400, 10_000);
                }
            }
            "auto_show_bar" => cfg.auto_show_bar = parse_bool(val),
            "bar_auto_hide" => cfg.bar_auto_hide = parse_bool(val),
            "auto_show_dock" => cfg.auto_show_dock = parse_bool(val),
            "dock_position" if !val.is_empty() => {
                let p = val.to_ascii_lowercase();
                if matches!(p.as_str(), "left" | "right" | "bottom") {
                    cfg.dock_position = p;
                }
            }
            "bar_style" if !val.is_empty() => {
                let s = val.to_ascii_lowercase();
                if matches!(s.as_str(), "float" | "capsule" | "straight" | "transparent") {
                    cfg.bar_style = s;
                }
            }
            "bar_show_updates" => cfg.bar_show_updates = parse_bool(val),
            "bar_show_kb_layout" => cfg.bar_show_kb_layout = parse_bool(val),
            "updates_check_aur" => cfg.updates_check_aur = parse_bool(val),
            "clock_24h" => cfg.clock_24h = parse_bool(val),
            "clock_seconds" => cfg.clock_seconds = parse_bool(val),
            "desktop_widgets_enabled" => cfg.desktop_widgets_enabled = parse_bool(val),
            "desktop_auto_suspend" => cfg.desktop_auto_suspend = parse_bool(val),
            "clip_auto_paste" => cfg.clip_auto_paste = parse_bool(val),
            "auto_cinema" => cfg.auto_cinema = parse_bool(val),
            "auto_game" => cfg.auto_game = parse_bool(val),
            "game_hud_on_game" => cfg.game_hud_on_game = parse_bool(val),
            "power_lock" => cfg.power_lock = parse_bool(val),
            "hud_x" => {
                if let Ok(x) = val.parse::<i32>() {
                    cfg.hud_x = x.clamp(-1, 7680);
                }
            }
            "hud_y" => {
                if let Ok(y) = val.parse::<i32>() {
                    cfg.hud_y = y.clamp(-1, 4320);
                }
            }
            "matugen_scheme" if !val.is_empty() => cfg.matugen_scheme = val.to_string(),
            "matugen_contrast" => {
                if let Ok(c) = val.parse::<f32>() {
                    cfg.matugen_contrast = c.clamp(-1.0, 1.0);
                }
            }
            "rgb_sync_wallpaper" => cfg.rgb_sync_wallpaper = parse_bool(val),
            "theme_preset" if !val.is_empty() => {
                let p = val.to_ascii_lowercase();
                if matches!(
                    p.as_str(),
                    "matugen"
                        | "vs"
                        | "leoneed"
                        | "mmj"
                        | "vbs"
                        | "wxs"
                        | "nightcord"
                        | "titanium"
                        | "catppuccin"
                        | "tokyo"
                        | "sakura"
                        | "rose"
                        | "mono"
                        | "matcha"
                        | "nord"
                        | "espresso"
                        | "gruvbox"
                        | "blueprint"
                        | "sunset"
                        | "custom"
                ) {
                    cfg.theme_preset = p;
                }
            }
            "theme_mode" if !val.is_empty() => {
                let m = val.to_ascii_lowercase();
                if matches!(m.as_str(), "dark" | "darker" | "light") {
                    cfg.theme_mode = m;
                }
            }
            "custom_palette" if !val.is_empty() => {
                let cols: Vec<String> = val
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| s.starts_with('#') && s.len() >= 7)
                    .take(5)
                    .collect();
                if cols.len() == 5 {
                    cfg.custom_palette = cols;
                }
            }
            "transition_style" if !val.is_empty() => {
                let s = val.to_ascii_lowercase();
                if matches!(
                    s.as_str(),
                    "iris" | "star" | "ring" | "blocks" | "flash" | "fade" | "none"
                ) {
                    cfg.transition_style = s;
                }
            }
            "wallpaper_shader" if !val.is_empty() => {
                let s = val.to_ascii_lowercase();
                if matches!(
                    s.as_str(),
                    "chromatic-bloom"
                        | "ink-splash"
                        | "sand-galaxy"
                        | "zoom-blur-pull"
                        | "soft-warp-fade"
                        | "voronoi-shatter"
                        | "plasma-flow"
                        | "sunlit-arcade"
                        | "crosswarp"
                        | "random"
                ) {
                    cfg.wallpaper_shader = s;
                }
            }
            "wallpaper_duration_ms" => {
                if let Ok(ms) = val.parse::<u32>() {
                    cfg.wallpaper_duration_ms = ms.clamp(300, 2400);
                }
            }
            "lock_style" if !val.is_empty() => {
                let s = val.to_ascii_lowercase();
                if matches!(s.as_str(), "gacha" | "poster") {
                    cfg.lock_style = s;
                }
            }
            "ui_sfx_enabled" => cfg.ui_sfx_enabled = parse_bool(val),
            "idle_dim_enabled" => cfg.idle_dim_enabled = parse_bool(val),
            "auto_night_light" => cfg.auto_night_light = parse_bool(val),
            "reduced_motion" => cfg.reduced_motion = parse_bool(val),
            "window_shader" if !val.is_empty() => {
                let s = val.to_ascii_lowercase();
                if matches!(s.as_str(), "enamel" | "crt" | "sticker" | "minimal") {
                    cfg.window_shader = s;
                }
            }
            "battery_low_pct" => {
                if let Ok(p) = val.parse::<u8>() {
                    cfg.battery_low_pct = p.clamp(5, 50);
                }
            }
            "thermal_warn_c" => {
                if let Ok(t) = val.parse::<u8>() {
                    cfg.thermal_warn_c = t.clamp(70, 105);
                }
            }
            "bt_connect_toast" => cfg.bt_connect_toast = parse_bool(val),
            "welcome_seen" => cfg.welcome_seen = parse_bool(val),
            _ => {}
        }
    }
    cfg
}

pub fn load_config() -> ShellConfig {
    let Ok(raw) = std::fs::read_to_string(config_path()) else {
        return ShellConfig::default();
    };
    parse_toml_str(&raw)
}

pub fn load_repo_dir() -> PathBuf {
    let raw = std::fs::read_to_string(config_path()).unwrap_or_default();
    let (_, local_dir) = extract_repo_block(&raw);
    let home = std::env::var_os("HOME")
        .map(|h| h.to_string_lossy().to_string())
        .unwrap_or_default();
    let expanded = if let Some(rest) = local_dir.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        local_dir.replace("{{HOME}}", &home)
    };
    PathBuf::from(expanded)
}

fn extract_repo_block(raw: &str) -> (String, String) {
    let mut url = "https://github.com/Luxion-AI/wibu-shell".to_string();
    let mut local_dir = std::env::var_os("HOME")
        .map(|h| format!("{}/Projects/wibu-shell", h.to_string_lossy()))
        .unwrap_or_else(|| "~/Projects/wibu-shell".into());
    for line in raw.lines() {
        let s = line.trim();
        if let Some((k, v)) = s.split_once('=') {
            let val = v.trim().trim_matches('"').trim_matches('\'');
            match k.trim() {
                "url" if !val.is_empty() => url = val.to_string(),
                "local_dir" if !val.is_empty() => local_dir = val.to_string(),
                _ => {}
            }
        }
    }
    (url, local_dir)
}

pub fn render_toml(cfg: &ShellConfig, repo_url: &str, repo_dir: &str) -> String {
    format!(
        "# Wibu-Shell User Configuration (managed by Wibu Settings Studio)\n\n\
[ui]\n\
depth_effect = \"{}\"\n\
osd_timeout_ms = {}\n\
auto_show_bar = {}\n\
bar_auto_hide = {}\n\
auto_show_dock = {}\n\
dock_position = \"{}\"\n\
bar_style = \"{}\"\n\
bar_show_updates = {}\n\
bar_show_kb_layout = {}\n\
updates_check_aur = {}\n\
clock_24h = {}\n\
clock_seconds = {}\n\
desktop_widgets_enabled = {}\n\
desktop_auto_suspend = {}\n\
renderer = \"tiny-skia\"\n\n\
[clipboard]\n\
clip_auto_paste = {}\n\n\
[modes]\n\
auto_cinema = {}\n\
auto_game = {}\n\
game_hud_on_game = {}\n\
power_lock = {}\n\
hud_x = {}\n\
hud_y = {}\n\n\
[theme]\n\
matugen_scheme = \"{}\"\n\
matugen_contrast = {:.2}\n\
rgb_sync_wallpaper = {}\n\
theme_preset = \"{}\"\n\
theme_mode = \"{}\"\n\
custom_palette = \"{}\"\n\
transition_style = \"{}\"\n\
wallpaper_shader = \"{}\"\n\
wallpaper_duration_ms = {}\n\
lock_style = \"{}\"\n\
ui_sfx_enabled = {}\n\
idle_dim_enabled = {}\n\
auto_night_light = {}\n\
reduced_motion = {}\n\
window_shader = \"{}\"\n\n\
[alerts]\n\
battery_low_pct = {}\n\
thermal_warn_c = {}\n\
bt_connect_toast = {}\n\
welcome_seen = {}\n\n\
[repo]\n\
url = \"{}\"\n\
local_dir = \"{}\"\n",
        cfg.depth_effect,
        cfg.osd_timeout_ms,
        cfg.auto_show_bar,
        cfg.bar_auto_hide,
        cfg.auto_show_dock,
        cfg.dock_position,
        cfg.bar_style,
        cfg.bar_show_updates,
        cfg.bar_show_kb_layout,
        cfg.updates_check_aur,
        cfg.clock_24h,
        cfg.clock_seconds,
        cfg.desktop_widgets_enabled,
        cfg.desktop_auto_suspend,
        cfg.clip_auto_paste,
        cfg.auto_cinema,
        cfg.auto_game,
        cfg.game_hud_on_game,
        cfg.power_lock,
        cfg.hud_x,
        cfg.hud_y,
        cfg.matugen_scheme,
        cfg.matugen_contrast,
        cfg.rgb_sync_wallpaper,
        cfg.theme_preset,
        cfg.theme_mode,
        cfg.custom_palette.join(","),
        cfg.transition_style,
        cfg.wallpaper_shader,
        cfg.wallpaper_duration_ms,
        cfg.lock_style,
        cfg.ui_sfx_enabled,
        cfg.idle_dim_enabled,
        cfg.auto_night_light,
        cfg.reduced_motion,
        cfg.window_shader,
        cfg.battery_low_pct,
        cfg.thermal_warn_c,
        cfg.bt_connect_toast,
        cfg.welcome_seen,
        repo_url,
        repo_dir,
    )
}

pub fn save_config(cfg: &ShellConfig) -> Result<ShellConfig> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let (url, dir) = extract_repo_block(&existing);
    let body = render_toml(cfg, &url, &dir);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(tmp, path)?;
    Ok(cfg.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_shell_config_toml() {
        let cfg = ShellConfig {
            depth_effect: "minimal".into(),
            osd_timeout_ms: 2200,
            auto_show_bar: true,
            bar_auto_hide: true,
            auto_show_dock: false,
            dock_position: "right".into(),
            bar_style: "capsule".into(),
            bar_show_updates: false,
            bar_show_kb_layout: true,
            updates_check_aur: false,
            clock_24h: false,
            clock_seconds: true,
            desktop_widgets_enabled: false,
            desktop_auto_suspend: false,
            clip_auto_paste: false,
            auto_cinema: false,
            auto_game: true,
            game_hud_on_game: true,
            power_lock: false,
            hud_x: 120,
            hud_y: 960,
            matugen_scheme: "scheme-vibrant".into(),
            matugen_contrast: 0.35,
            rgb_sync_wallpaper: true,
            theme_preset: "nightcord".into(),
            theme_mode: "darker".into(),
            custom_palette: vec![
                "#43285f".into(),
                "#c08cf2".into(),
                "#e2b5ff".into(),
                "#b2c8e8".into(),
                "#2b1a3d".into(),
            ],
            transition_style: "star".into(),
            wallpaper_shader: "ink-splash".into(),
            wallpaper_duration_ms: 1100,
            lock_style: "poster".into(),
            ui_sfx_enabled: false,
            idle_dim_enabled: false,
            auto_night_light: true,
            reduced_motion: true,
            window_shader: "enamel".into(),
            battery_low_pct: 15,
            thermal_warn_c: 88,
            bt_connect_toast: false,
            welcome_seen: true,
        };
        let toml = render_toml(&cfg, "https://example.com/repo", "/tmp/repo");
        let parsed = parse_toml_str(&toml);
        assert_eq!(parsed.depth_effect, "minimal");
        assert_eq!(parsed.osd_timeout_ms, 2200);
        assert!(!parsed.auto_show_dock);
        assert_eq!(parsed.dock_position, "right");
        assert_eq!(parsed.bar_style, "capsule");
        assert!(!parsed.bar_show_updates);
        assert!(!parsed.updates_check_aur);
        assert!(!parsed.clock_24h);
        assert!(parsed.clock_seconds);
        assert!(!parsed.clip_auto_paste);
        assert!(!parsed.power_lock);
        assert!(!parsed.auto_cinema);
        assert_eq!(parsed.matugen_scheme, "scheme-vibrant");
        assert!((parsed.matugen_contrast - 0.35).abs() < 0.01);
        assert!(parsed.rgb_sync_wallpaper);
        assert_eq!(parsed.theme_preset, "nightcord");
        assert_eq!(parsed.theme_mode, "darker");
        assert_eq!(parsed.custom_palette.len(), 5);
        assert_eq!(parsed.transition_style, "star");
        assert_eq!(parsed.wallpaper_shader, "ink-splash");
        assert_eq!(parsed.wallpaper_duration_ms, 1100);
        assert_eq!(parsed.lock_style, "poster");
        assert!(!parsed.ui_sfx_enabled);
        assert!(!parsed.idle_dim_enabled);
        assert!(parsed.auto_night_light);
        assert!(parsed.reduced_motion);
        assert_eq!(parsed.window_shader, "enamel");
        assert_eq!(parsed.battery_low_pct, 15);
        assert_eq!(parsed.thermal_warn_c, 88);
        assert!(!parsed.bt_connect_toast);
    }
}
