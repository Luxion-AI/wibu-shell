//! Smart Cinema/Anime Mode & Game Mode engine inside `wibud`.
//!
//! - Watches `NiriSnapshot` in memory (zero subprocess polling when idle!)
//! - Cinema Mode (auto on fullscreen media/browser, or manual): saves prior Caffeine & DND state,
//!   enables Caffeine + DND, and restores cleanly on exit.
//! - Game Mode (auto on Steam/Gamescope/Minecraft/Lutris/Wine, or manual): saves prior power/fan/DND
//!   state, switches to `performance` + `boost` fan + DND + Click-Through Mini Telemetry HUD,
//!   and restores cleanly on exit!

use crate::hardware;
use crate::net::{self, SysControlStore};
use crate::notifications::{self, NotifyStore};
use std::sync::{Arc, Mutex};
use tokio::sync::RwLock;
use tokio::time::{Duration, sleep};
use wibu_proto::{NiriSnapshot, NiriWindowInfo, Request, ShellConfig, SmartModeSnapshot};

#[derive(Debug, Default)]
pub struct SmartModeStore {
    pub cinema_active: bool,
    pub game_active: bool,
    pub hud_visible: bool,
    pub manual_cinema: Option<bool>,
    pub manual_game: Option<bool>,
    pub manual_hud: Option<bool>,
    pub detected_app: String,
    // Saved states to restore cleanly on exit
    saved_cinema_dnd: Option<bool>,
    saved_cinema_caffeine: Option<bool>,
    saved_game_mode: Option<String>,
    saved_game_fan: Option<String>,
    saved_game_dnd: Option<bool>,
}

impl SmartModeStore {
    pub fn snapshot(&self, cfg: &ShellConfig) -> SmartModeSnapshot {
        SmartModeSnapshot {
            cinema_active: self.cinema_active,
            game_active: self.game_active,
            hud_visible: self.hud_visible,
            auto_cinema: cfg.auto_cinema,
            auto_game: cfg.auto_game,
            detected_app: self.detected_app.clone(),
        }
    }
}

pub fn classify_window(win: &NiriWindowInfo) -> (bool, bool, String) {
    let app = win.app_id.as_deref().unwrap_or("").to_ascii_lowercase();
    let title = win.title.as_deref().unwrap_or("").to_ascii_lowercase();

    let is_media_app = app.contains("firefox")
        || app.contains("chromium")
        || app.contains("brave")
        || app.contains("zen")
        || app.contains("mpv")
        || app.contains("vlc")
        || app.contains("celluloid")
        || app.contains("haruna");

    let is_game = !is_media_app
        && (app.starts_with("steam_app_")
            || app.contains("gamescope")
            || app.contains("minecraft")
            || app.contains("prism")
            || app.contains("lutris")
            || app.contains("retroarch")
            || app.contains("osu")
            || app.contains("genshin")
            || app.contains("wuthering")
            || app.contains("silverpalace")
            || app.ends_with(".exe")
            || (app == "wine" || app.starts_with("wine-"))
            || title.contains("minecraft")
            || title.contains("silver palace"));

    let is_cinema = !is_game && win.is_fullscreen && is_media_app;
    let label = win
        .app_id
        .clone()
        .or_else(|| win.title.clone())
        .unwrap_or_default();
    (is_cinema, is_game, label)
}

pub fn evaluate_windows(snap: &NiriSnapshot, cfg: &ShellConfig) -> (bool, bool, String) {
    let mut want_game = false;
    let mut want_cinema = false;
    let mut label = String::new();

    // Check focused window first, then any open game window
    if let Some(foc) = snap.windows.iter().find(|w| w.is_focused) {
        let (cin, gam, lbl) = classify_window(foc);
        if cfg.auto_game && gam {
            want_game = true;
            label = lbl;
        } else if cfg.auto_cinema && cin {
            want_cinema = true;
            label = lbl;
        }
    }
    if !want_game && cfg.auto_game {
        for w in &snap.windows {
            let (_, gam, lbl) = classify_window(w);
            if gam {
                want_game = true;
                label = lbl;
                break;
            }
        }
    }
    (want_cinema, want_game, label)
}

async fn notify_ui_hud(show: bool) {
    let req = Request::UiShow {
        panel: "hud".into(),
        title: Some(if show { "on" } else { "off" }.into()),
        value: None,
    };
    let _ = crate::forward_to_ui(&req).await;
}

pub async fn apply_mode_targets(
    modes: &Arc<RwLock<SmartModeStore>>,
    cfg: &ShellConfig,
    sysctl: &Arc<Mutex<SysControlStore>>,
    notifs: &Arc<RwLock<NotifyStore>>,
    auto_cinema: bool,
    auto_game: bool,
    detected: String,
) -> SmartModeSnapshot {
    let (
        enter_cinema,
        exit_cinema,
        enter_game,
        exit_game,
        hud_changed,
        next_hud,
        restore_cinema_dnd,
        restore_cinema_caff,
        restore_game_mode,
        restore_game_fan,
        restore_game_dnd,
    ) = {
        let mut m = modes.write().await;
        m.detected_app = detected.clone();
        let target_game = m.manual_game.unwrap_or(auto_game);
        let target_cinema = if target_game {
            false
        } else {
            m.manual_cinema.unwrap_or(auto_cinema)
        };
        let target_hud = m
            .manual_hud
            .unwrap_or(target_game && cfg.game_hud_on_game);

        let enter_c = target_cinema && !m.cinema_active;
        let exit_c = !target_cinema && m.cinema_active;
        let enter_g = target_game && !m.game_active;
        let exit_g = !target_game && m.game_active;
        if exit_g && m.manual_hud == Some(false) {
            m.manual_hud = None;
        }
        let hud_chg = target_hud != m.hud_visible;

        m.cinema_active = target_cinema;
        m.game_active = target_game;
        m.hud_visible = target_hud;

        let rc_dnd = if exit_c { m.saved_cinema_dnd.take() } else { None };
        let rc_caff = if exit_c { m.saved_cinema_caffeine.take() } else { None };
        let rg_mode = if exit_g { m.saved_game_mode.take() } else { None };
        let rg_fan = if exit_g { m.saved_game_fan.take() } else { None };
        let rg_dnd = if exit_g { m.saved_game_dnd.take() } else { None };

        (
            enter_c, exit_c, enter_g, exit_g, hud_chg, target_hud, rc_dnd, rc_caff, rg_mode,
            rg_fan, rg_dnd,
        )
    };

    if enter_cinema {
        let prev_dnd = notifs.read().await.dnd;
        let sc = sysctl.clone();
        let prev_caff = tokio::task::spawn_blocking(move || {
            let mut g = sc.lock().unwrap_or_else(|e| e.into_inner());
            let was_on = net::gather_sys_control(&mut g).caffeine_on;
            let _ = net::caffeine_set(&mut g, true);
            was_on
        })
        .await
        .unwrap_or(false);
        notifs.write().await.set_dnd(true);
        let mut m = modes.write().await;
        m.saved_cinema_dnd = Some(prev_dnd);
        m.saved_cinema_caffeine = Some(prev_caff);
    } else if exit_cinema {
        if let Some(prev_dnd) = restore_cinema_dnd {
            notifs.write().await.set_dnd(prev_dnd);
        }
        if let Some(prev_caff) = restore_cinema_caff {
            let sc = sysctl.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let mut g = sc.lock().unwrap_or_else(|e| e.into_inner());
                let _ = net::caffeine_set(&mut g, prev_caff);
            })
            .await;
        }
    }

    if enter_game {
        let prev_status = hardware::gather_status().await;
        let prev_dnd = notifs.read().await.dnd;
        let _ = hardware::set_mode("performance").await;
        let _ = hardware::set_fan("boost").await;
        notifs.write().await.set_dnd(true);
        {
            let mut m = modes.write().await;
            m.saved_game_mode = Some(prev_status.mode);
            m.saved_game_fan = Some(prev_status.fan_mode);
            m.saved_game_dnd = Some(prev_dnd);
        }
        // Push subtle toast notification into history
        {
            let mut n = notifs.write().await;
            let body = if detected.is_empty() {
                "Power Boost + Fan Boost + DND aktif".to_string()
            } else {
                format!("{detected} · Power Boost + Fan Boost + DND")
            };
            let _ = n.push(0, "Wibu Game Mode".into(), String::new(), "Game Mode Aktif".into(), body, 0, 3500);
        }
        tokio::spawn(notifications::trigger_ui_notify());
    } else if exit_game {
        if let Some(prev_mode) = restore_game_mode {
            let _ = hardware::set_mode(&prev_mode).await;
        }
        if let Some(prev_fan) = restore_game_fan {
            let _ = hardware::set_fan(&prev_fan).await;
        }
        if let Some(prev_dnd) = restore_game_dnd {
            notifs.write().await.set_dnd(prev_dnd);
        }
    }

    if hud_changed {
        tokio::spawn(notify_ui_hud(next_hud));
    }

    modes.read().await.snapshot(cfg)
}

pub async fn run_smart_mode_loop(
    niri: Arc<RwLock<NiriSnapshot>>,
    cfg_lock: Arc<RwLock<ShellConfig>>,
    modes: Arc<RwLock<SmartModeStore>>,
    sysctl: Arc<Mutex<SysControlStore>>,
    notifs: Arc<RwLock<NotifyStore>>,
) {
    loop {
        sleep(Duration::from_millis(1600)).await;
        let cfg = cfg_lock.read().await.clone();
        let snap = niri.read().await.clone();
        let (auto_c, auto_g, det) = evaluate_windows(&snap, &cfg);
        let _ = apply_mode_targets(&modes, &cfg, &sysctl, &notifs, auto_c, auto_g, det).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_fullscreen_cinema_and_games() {
        let cfg = ShellConfig::default();
        let cinema_win = NiriWindowInfo {
            id: 1,
            title: Some("Anime Ep 12 - YouTube — Mozilla Firefox".into()),
            app_id: Some("firefox".into()),
            workspace_id: Some(1),
            is_focused: true,
            is_fullscreen: true,
            ..Default::default()
        };
        let snap = NiriSnapshot {
            windows: vec![cinema_win],
            ..Default::default()
        };
        let (cin, gam, _) = evaluate_windows(&snap, &cfg);
        assert!(cin && !gam);

        let game_win = NiriWindowInfo {
            id: 2,
            title: Some("Minecraft 1.21.4".into()),
            app_id: Some("org.prismlauncher.PrismLauncher".into()),
            workspace_id: Some(2),
            is_focused: true,
            is_fullscreen: true,
            ..Default::default()
        };
        let snap2 = NiriSnapshot {
            windows: vec![game_win],
            ..Default::default()
        };
        let (cin2, gam2, _) = evaluate_windows(&snap2, &cfg);
        assert!(!cin2 && gam2);
    }
}
