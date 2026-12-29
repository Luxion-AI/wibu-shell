//! 1-Click Scene Presets — pure shell & hardware state (NO auto-launching apps!).
//!
//! Supported IDs:
//! - `"coding"`          — Crisp focus (`blueprint`, balanced power/fan, `crt`, eDP 75% / ext 80%, 6500K, widgets off)
//! - `"gaming-chill"`    — Cool quiet gaming (balanced power, quiet fan, `minimal`, eDP 90% / ext 95%, Game + HUD + DND)
//! - `"gaming-overlord"` — Max FPS (`performance` power, `max` fan, `minimal`, 100% brightness, Game + HUD + DND)
//! - `"chill"`           — Cozy wind-down (`espresso`, battery/silent fan, eDP 65% / ext 55%, 3600K, widgets on)

use crate::{
    config, display_gamma::GammaHandle, display_profiles, events, hardware, niri,
    notifications::NotifyStore, sfx, smart_modes::SmartModeStore, theming,
};
use std::sync::Arc;
use tokio::sync::RwLock;
use wibu_proto::ShellConfig;

#[derive(Debug, Clone, Copy)]
struct SceneSpec {
    label: &'static str,
    theme_preset: Option<&'static str>,
    window_shader: &'static str,
    power_mode: &'static str,
    fan_mode: &'static str,
    edp_brightness: u8,
    ext_brightness: u8,
    temp_k: u32,
    dnd: bool,
    game_mode: bool,
    cinema_mode: bool,
    hud_visible: bool,
    desktop_widgets: bool,
}

fn spec_for(id: &str) -> Option<SceneSpec> {
    match id.trim().to_ascii_lowercase().as_str() {
        "coding" | "code" | "focus" => Some(SceneSpec {
            label: "Coding",
            theme_preset: Some("blueprint"),
            window_shader: "crt",
            power_mode: "balanced",
            fan_mode: "balanced",
            edp_brightness: 75,
            ext_brightness: 80,
            temp_k: 6500,
            dnd: false,
            game_mode: false,
            cinema_mode: false,
            hud_visible: false,
            desktop_widgets: false,
        }),
        "gaming-chill" | "gaming_chill" | "game-chill" => Some(SceneSpec {
            label: "Gaming Chill",
            theme_preset: None,
            window_shader: "minimal",
            power_mode: "balanced",
            fan_mode: "quiet",
            edp_brightness: 90,
            ext_brightness: 95,
            temp_k: 6500,
            dnd: true,
            game_mode: true,
            cinema_mode: false,
            hud_visible: true,
            desktop_widgets: false,
        }),
        "gaming-overlord" | "gaming_overlord" | "game-overlord" | "overlord" | "gaming" => {
            Some(SceneSpec {
                label: "Gaming Overlord",
                theme_preset: None,
                window_shader: "minimal",
                power_mode: "performance",
                fan_mode: "max",
                edp_brightness: 100,
                ext_brightness: 100,
                temp_k: 6500,
                dnd: true,
                game_mode: true,
                cinema_mode: false,
                hud_visible: true,
                desktop_widgets: false,
            })
        }
        "chill" | "cozy" | "relax" => Some(SceneSpec {
            label: "Chill",
            theme_preset: Some("espresso"),
            window_shader: "enamel",
            power_mode: "battery",
            fan_mode: "silent",
            edp_brightness: 65,
            ext_brightness: 55,
            temp_k: 3600,
            dnd: false,
            game_mode: false,
            cinema_mode: false,
            hud_visible: false,
            desktop_widgets: true,
        }),
        _ => None,
    }
}

pub async fn apply_scene(
    id: &str,
    cfg_lock: &Arc<RwLock<ShellConfig>>,
    modes_lock: &Arc<RwLock<SmartModeStore>>,
    notifs_lock: &Arc<RwLock<NotifyStore>>,
    gamma: &GammaHandle,
) -> Result<String, String> {
    let Some(spec) = spec_for(id) else {
        return Err(format!(
            "unknown scene '{id}' (use coding, gaming-chill, gaming-overlord, or chill)"
        ));
    };

    let updated_cfg = {
        let mut g = cfg_lock.write().await;
        if let Some(pr) = spec.theme_preset {
            g.theme_preset = pr.to_string();
        }
        g.window_shader = spec.window_shader.to_string();
        g.desktop_widgets_enabled = spec.desktop_widgets;
        g.clone()
    };

    let cfg_bg = updated_cfg.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let _ = config::save_config(&cfg_bg);
        let p = theming::load_palette_for_config(&cfg_bg);
        let _ = theming::sync_apps_with_cfg(&p, &cfg_bg);
        let _ = theming::write_niri_animation(&cfg_bg.window_shader);
    })
    .await;

    // Respect Manual Power Lock: skip power/fan switching when user locked manual control!
    if !updated_cfg.power_lock {
        let _ = hardware::set_mode(spec.power_mode).await;
        let _ = hardware::set_fan(spec.fan_mode).await;
    }
    let _ = hardware::set_brightness(spec.edp_brightness).await;

    // Per-monitor brightness + color warmth (eDP keeps LED backlight; external uses LUT)
    let outs = tokio::task::spawn_blocking(niri::query_outputs)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();
    for o in &outs {
        let is_edp = o.name.starts_with("eDP") || o.name.starts_with("LVDS");
        let b = if is_edp {
            spec.edp_brightness
        } else {
            spec.ext_brightness
        };
        let lut_b = if is_edp { 100 } else { b };
        gamma.set_output_lut(&o.name, lut_b, spec.temp_k);
        let _ = display_profiles::save_output_color(&o.name, b, spec.temp_k);
    }

    // DND + Smart Mode manual overrides (zero app launching!)
    notifs_lock.write().await.set_dnd(spec.dnd);
    {
        let mut m = modes_lock.write().await;
        m.manual_game = Some(spec.game_mode);
        m.manual_cinema = Some(spec.cinema_mode);
        m.manual_hud = Some(spec.hud_visible);
        m.game_active = spec.game_mode;
        m.cinema_active = spec.cinema_mode;
        m.hud_visible = spec.hud_visible;
    }

    sfx::play("select", updated_cfg.ui_sfx_enabled);
    events::emit("config");
    events::emit("theme");
    events::emit("display");
    events::emit("power");
    events::emit("modes");
    events::emit("notify");

    if updated_cfg.power_lock {
        Ok(format!("Scene applied: {} (power locked)", spec.label))
    } else {
        Ok(format!("Scene applied: {}", spec.label))
    }
}
