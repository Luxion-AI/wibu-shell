mod alerts;
mod apps;
mod audio;
mod clipboard;
mod config;
mod display_gamma;
mod display_profiles;
mod events;
mod hardware;
mod idle;
mod lyrics;
mod net;
mod niri;
mod notifications;
mod polkit;
mod privacy;
mod scenes;
mod sfx;
mod smart_modes;
mod sysmon;
mod theming;
mod tray;
mod updates;
mod util;
mod wallhaven;

use anyhow::Result;
use audio::AudioStore;
use net::SysControlStore;
use notifications::NotifyStore;
use polkit::PolkitStore;
use serde_json::json;
use smart_modes::SmartModeStore;
use sysmon::SysMonStore;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::RwLock;
use tray::TrayStore;
use wibu_proto::{
    NiriSnapshot, PrivacySnapshot, Request, Response, ShellConfig, UpdatesSnapshot,
    daemon_socket_path, ui_socket_path,
};

#[derive(Clone)]
struct DaemonCtx {
    niri: Arc<RwLock<NiriSnapshot>>,
    notifs: Arc<RwLock<NotifyStore>>,
    polkit: Arc<RwLock<PolkitStore>>,
    tray: Arc<RwLock<TrayStore>>,
    privacy: Arc<RwLock<PrivacySnapshot>>,
    updates: Arc<RwLock<UpdatesSnapshot>>,
    audio: Arc<Mutex<AudioStore>>,
    sysctl: Arc<Mutex<SysControlStore>>,
    sysmon: Arc<Mutex<SysMonStore>>,
    config: Arc<RwLock<ShellConfig>>,
    modes: Arc<RwLock<SmartModeStore>>,
    gamma: display_gamma::GammaHandle,
    started: Instant,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let sock_path = daemon_socket_path();
    if std::os::unix::net::UnixStream::connect(&sock_path).is_ok() {
        eprintln!("wibud: already running at {}", sock_path.display());
        return Ok(());
    }
    let _ = std::fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path)?;

    let gamma = display_gamma::GammaHandle::spawn(display_profiles::initial_gamma_targets());
    let ctx = DaemonCtx {
        niri: Arc::new(RwLock::new(NiriSnapshot::default())),
        notifs: Arc::new(RwLock::new(NotifyStore::load())),
        polkit: Arc::new(RwLock::new(PolkitStore::default())),
        tray: Arc::new(RwLock::new(TrayStore::load())),
        privacy: Arc::new(RwLock::new(PrivacySnapshot::default())),
        updates: Arc::new(RwLock::new(UpdatesSnapshot {
            check_state: "idle".into(),
            ..Default::default()
        })),
        audio: Arc::new(Mutex::new(AudioStore::default())),
        sysctl: Arc::new(Mutex::new(SysControlStore::default())),
        sysmon: Arc::new(Mutex::new(SysMonStore::default())),
        config: Arc::new(RwLock::new(config::load_config())),
        modes: Arc::new(RwLock::new(SmartModeStore::default())),
        gamma: gamma.clone(),
        started: Instant::now(),
    };
    events::init();
    tokio::spawn(events::run_events_server());
    tokio::spawn(async {
        let _ = tokio::task::spawn_blocking(sfx::prewarm_pack).await;
    });
    idle::spawn_idle_watcher(
        gamma.clone(),
        ctx.config.clone(),
        ctx.modes.clone(),
        tokio::runtime::Handle::current(),
    );
    tokio::spawn(niri::run_event_loop(ctx.niri.clone()));
    tokio::spawn(hardware::run_power_key_inhibitor());
    tokio::spawn(hardware::run_sleep_lock_watcher());
    tokio::spawn(hardware::run_rapl_sync_loop());
    tokio::spawn(theming::run_wallpaper_sync_watcher(ctx.config.clone()));
    tokio::spawn(display_profiles::run_display_hotplug_watcher(
        ctx.notifs.clone(),
    ));
    tokio::spawn(async {
        let _ = tokio::task::spawn_blocking(theming::sync_apps).await;
    });
    tokio::spawn(notifications::run_dbus_service(ctx.notifs.clone()));
    tokio::spawn(polkit::run_polkit_agent(ctx.polkit.clone()));
    tokio::spawn(tray::run_tray_watcher(ctx.tray.clone()));
    tokio::spawn(privacy::run_privacy_loop(ctx.privacy.clone()));
    tokio::spawn(updates::run_updates_loop(
        ctx.updates.clone(),
        ctx.config.clone(),
        ctx.notifs.clone(),
    ));
    tokio::spawn(clipboard::run_watcher_supervisor());
    tokio::spawn(audio::run_auto_eq_watcher(
        ctx.audio.clone(),
        ctx.notifs.clone(),
    ));
    tokio::spawn(smart_modes::run_smart_mode_loop(
        ctx.niri.clone(),
        ctx.config.clone(),
        ctx.modes.clone(),
        ctx.sysctl.clone(),
        ctx.notifs.clone(),
    ));
    tokio::spawn(alerts::run_alerts_loop(
        ctx.config.clone(),
        ctx.notifs.clone(),
        ctx.gamma.clone(),
        ctx.sysctl.clone(),
    ));

    loop {
        let (stream, _) = listener.accept().await?;
        let c = ctx.clone();
        tokio::spawn(async move {
            let _ = handle_client(stream, c).await;
        });
    }
}

pub async fn forward_to_ui(req: &Request) -> Response {
    let sock = ui_socket_path();
    let Ok(mut stream) = UnixStream::connect(&sock).await else {
        return Response::Error {
            message: format!("wibu-ui is not running ({})", sock.display()),
        };
    };
    let Ok(mut line) = serde_json::to_string(req) else {
        return Response::Error {
            message: "failed to encode UI request".into(),
        };
    };
    line.push('\n');
    if stream.write_all(line.as_bytes()).await.is_err() {
        return Response::Error {
            message: "failed writing to wibu-ui".into(),
        };
    }
    let mut reply = String::new();
    let mut reader = BufReader::new(stream);
    if reader.read_line(&mut reply).await.is_ok()
        && let Ok(resp) = serde_json::from_str::<Response>(reply.trim())
    {
        return resp;
    }
    Response::Ok {
        message: "sent to wibu-ui".into(),
    }
}

async fn dispatch(req: Request, ctx: &DaemonCtx) -> Response {
    match req {
        Request::Ping => Response::Pong {
            version: env!("CARGO_PKG_VERSION").into(),
            uptime_secs: ctx.started.elapsed().as_secs(),
        },
        Request::NiriSnapshot => Response::NiriSnapshot(ctx.niri.read().await.clone()),
        Request::NiriFocusWorkspace { id } => {
            match niri::send_action(json!({ "FocusWorkspace": { "reference": { "Id": id } } })).await {
                Ok(()) => Response::Ok { message: "focused workspace".into() },
                Err(message) => Response::Error { message },
            }
        }
        Request::NiriFocusWindow { id } => {
            match niri::send_action(json!({ "FocusWindow": { "id": id } })).await {
                Ok(()) => Response::Ok { message: "focused window".into() },
                Err(message) => Response::Error { message },
            }
        }
        Request::NiriCloseWindow { id } => {
            match niri::send_action(json!({ "CloseWindow": { "id": id } })).await {
                Ok(()) => Response::Ok { message: "closed window".into() },
                Err(message) => Response::Error { message },
            }
        }
        Request::NiriOutputs => match tokio::task::spawn_blocking(niri::query_outputs).await {
            Ok(Ok(outputs)) => Response::NiriOutputs { outputs },
            Ok(Err(message)) => Response::Error { message },
            Err(e) => Response::Error { message: e.to_string() },
        },
        Request::DisplayState => {
            match tokio::task::spawn_blocking(|| {
                let outs = niri::query_outputs()?;
                Ok::<_, String>(display_profiles::build_snapshot(outs))
            })
            .await
            {
                Ok(Ok(snap)) => Response::DisplayState(snap),
                Ok(Err(message)) => Response::Error { message },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::DisplayApplyBatch {
            outputs,
            persist,
            save_profile_name,
        } => {
            match tokio::task::spawn_blocking(move || {
                let updated = niri::apply_outputs_batch(&outputs, persist)?;
                if let Some(ref prof_name) = save_profile_name {
                    let name_opt = if prof_name.trim().is_empty() {
                        None
                    } else {
                        Some(prof_name.as_str())
                    };
                    let _ = display_profiles::upsert_profile_from_outputs(name_opt, &updated);
                } else if persist {
                    let _ = display_profiles::upsert_profile_from_outputs(None, &updated);
                }
                Ok::<_, String>(display_profiles::build_snapshot(updated))
            })
            .await
            {
                Ok(Ok(snap)) => Response::DisplayState(snap),
                Ok(Err(message)) => Response::Error { message },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::DisplayDeleteProfile { id } => {
            match tokio::task::spawn_blocking(move || {
                let _ = display_profiles::delete_profile(&id);
                let outs = niri::query_outputs()?;
                Ok::<_, String>(display_profiles::build_snapshot(outs))
            })
            .await
            {
                Ok(Ok(snap)) => Response::DisplayState(snap),
                Ok(Err(message)) => Response::Error { message },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::DisplaySetHotplug {
            auto_hotplug,
            auto_open_on_new,
        } => {
            match tokio::task::spawn_blocking(move || {
                let _ = display_profiles::set_hotplug_prefs(auto_hotplug, auto_open_on_new);
                let outs = niri::query_outputs()?;
                Ok::<_, String>(display_profiles::build_snapshot(outs))
            })
            .await
            {
                Ok(Ok(snap)) => Response::DisplayState(snap),
                Ok(Err(message)) => Response::Error { message },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::DisplaySetPrimary { name } => {
            match tokio::task::spawn_blocking(move || {
                let updated = display_profiles::set_primary_output(&name)?;
                Ok::<_, String>(display_profiles::build_snapshot(updated))
            })
            .await
            {
                Ok(Ok(snap)) => Response::DisplayState(snap),
                Ok(Err(message)) => Response::Error { message },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::DisplaySetColor {
            name,
            brightness,
            delta_brightness,
            temp_k,
        } => {
            let outs = match tokio::task::spawn_blocking(niri::query_outputs).await {
                Ok(Ok(o)) => o,
                Ok(Err(message)) => return Response::Error { message },
                Err(e) => return Response::Error { message: e.to_string() },
            };
            let target_name = if name.eq_ignore_ascii_case("external")
                || name.eq_ignore_ascii_case("ext")
                || name.eq_ignore_ascii_case("secondary")
            {
                outs.iter()
                    .find(|o| o.enabled && !display_profiles::is_internal_output(&o.name))
                    .or_else(|| {
                        outs.iter()
                            .find(|o| !display_profiles::is_internal_output(&o.name))
                    })
                    .map(|o| o.name.clone())
            } else {
                outs.iter()
                    .find(|o| o.name.eq_ignore_ascii_case(&name))
                    .map(|o| o.name.clone())
            };
            let Some(target) = target_name else {
                return Response::Error {
                    message: format!("Monitor '{name}' tidak ditemukan / belum terhubung"),
                };
            };

            let is_internal = display_profiles::is_internal_output(&target);
            let cur = display_profiles::get_output_color(&target);
            let min_b: i16 = if is_internal { 5 } else { 15 };
            let next_b = if let Some(b) = brightness {
                i16::from(b).clamp(min_b, 100) as u8
            } else if let Some(delta) = delta_brightness {
                (i16::from(cur.brightness) + delta).clamp(min_b, 100) as u8
            } else {
                cur.brightness
            };
            let next_t = temp_k.unwrap_or(cur.temp_k).clamp(2700, 6500);

            if is_internal {
                if brightness.is_some() || delta_brightness.is_some() {
                    let _ = hardware::set_brightness(next_b).await;
                }
                // Internal panel uses LED backlight for brightness; LUT only handles Kelvin warmth
                ctx.gamma.set_output_lut(&target, 100, next_t);
            } else {
                ctx.gamma.set_output_lut(&target, next_b, next_t);
            }
            let target_save = target.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = display_profiles::save_output_color(&target_save, next_b, next_t);
            })
            .await;

            match tokio::task::spawn_blocking(|| {
                let refreshed = niri::query_outputs()?;
                Ok::<_, String>(display_profiles::build_snapshot(refreshed))
            })
            .await
            {
                Ok(Ok(snap)) => Response::DisplayState(snap),
                Ok(Err(message)) => Response::Error { message },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::PlaySfx { event } => {
            let enabled = ctx.config.read().await.ui_sfx_enabled;
            sfx::play(&event, enabled);
            Response::Ok {
                message: "sfx".into(),
            }
        }
        Request::NiriApplyOutput {
            name,
            mode,
            scale,
            x,
            y,
            transform,
            vrr,
            persist,
        } => {
            match tokio::task::spawn_blocking(move || {
                niri::apply_output(
                    &name,
                    mode.as_deref(),
                    scale,
                    x,
                    y,
                    transform.as_deref(),
                    vrr.as_deref(),
                    persist,
                )
            })
            .await
            {
                Ok(Ok(outputs)) => Response::NiriOutputs { outputs },
                Ok(Err(message)) => Response::Error { message },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::NiriSwitchLayout { next, index } => match niri::switch_layout(next, index).await {
            Ok(()) => Response::Ok { message: "switched layout".into() },
            Err(message) => Response::Error { message },
        },
        Request::SysMonitorStatus => {
            let store = ctx.sysmon.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                sysmon::gather_snapshot(&mut g)
            })
            .await
            {
                Ok(snap) => Response::SysMonitor(snap),
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::SysKillProcess { pid, force } => {
            match tokio::task::spawn_blocking(move || sysmon::kill_process(pid, force)).await {
                Ok(Ok(message)) => Response::Ok { message },
                Ok(Err(message)) => Response::Error { message },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::LaptopStatus => Response::LaptopStatus(hardware::gather_status().await),
        Request::LaptopSetMode { mode } => match hardware::set_mode(&mode).await {
            Ok(s) => Response::LaptopStatus(s),
            Err(e) => Response::Error { message: e.to_string() },
        },
        Request::LaptopSetFan { fan_mode } => match hardware::set_fan(&fan_mode).await {
            Ok(s) => Response::LaptopStatus(s),
            Err(e) => Response::Error { message: e.to_string() },
        },
        Request::LaptopSetKbd { brightness, r, g, b } => {
            match hardware::set_kbd(brightness, r, g, b).await {
                Ok(s) => Response::LaptopStatus(s),
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::LaptopSetFnLock { enabled } => match hardware::set_fn_lock(enabled).await {
            Ok(s) => Response::LaptopStatus(s),
            Err(e) => Response::Error { message: e.to_string() },
        },
        Request::LaptopSetCharge { start, end } => match hardware::set_charge(start, end).await {
            Ok(s) => Response::LaptopStatus(s),
            Err(e) => Response::Error { message: e.to_string() },
        },
        Request::LaptopSetPowerLimit { pl1_w, pl2_w } => {
            match hardware::set_power_limit(pl1_w, pl2_w).await {
                Ok(s) => Response::LaptopStatus(s),
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::LaptopSetPowerLimitEx {
            pl1_w,
            pl2_w,
            tau_s,
            mode,
        } => {
            match hardware::set_power_limit_for_mode(mode.as_deref(), pl1_w, pl2_w, tau_s).await {
                Ok(s) => Response::LaptopStatus(s),
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::LaptopSetBrightness { percent } => match hardware::set_brightness(percent).await {
            Ok(s) => Response::LaptopStatus(s),
            Err(e) => Response::Error { message: e.to_string() },
        },
        Request::LaptopSetWebcam { enabled } => match hardware::set_webcam(enabled).await {
            Ok(s) => Response::LaptopStatus(s),
            Err(e) => Response::Error { message: e.to_string() },
        },
        Request::AudioStatus => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::gather_audio_snapshot(&mut g)
            })
            .await
            {
                Ok(snap) => Response::AudioStatus(snap),
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioSetEasyEffectsBypass { bypassed } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::set_bypass(&mut g, bypassed)
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioLoadEasyEffectsPreset { name } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::load_preset(&mut g, &name)
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioApplyEq {
            input_gain,
            bands,
            save_as,
        } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::apply_eq(&mut g, input_gain, &bands, save_as.as_deref())
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioSetDefaultSink { name } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::set_default_sink(&mut g, &name)
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioSetDefaultSource { name } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::set_default_source(&mut g, &name)
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioSetSourceVolume { percent } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::set_source_volume(&mut g, percent)
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioSetStreamVolume { id, percent } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::set_stream_volume(&mut g, id, percent)
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioToggleStreamMute { id } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::toggle_stream_mute(&mut g, id)
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AudioSetAutoEq { enabled, rules } => {
            let store = ctx.audio.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                audio::set_auto_eq(&mut g, enabled, rules)
            })
            .await
            {
                Ok(Ok(snap)) => Response::AudioStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ClipList => match tokio::task::spawn_blocking(clipboard::gather_clipboard_snapshot).await {
            Ok(snap) => Response::Clipboard(snap),
            Err(e) => Response::Error { message: e.to_string() },
        },
        Request::ClipPinToggle { id } => {
            match tokio::task::spawn_blocking(move || clipboard::toggle_pin(&id)).await {
                Ok(Ok(snap)) => Response::Clipboard(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ClipCopy { id } => {
            match tokio::task::spawn_blocking(move || clipboard::copy_item(&id)).await {
                Ok(Ok(message)) => Response::Ok { message },
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ClipDelete { id } => {
            match tokio::task::spawn_blocking(move || clipboard::delete_item(&id)).await {
                Ok(Ok(snap)) => Response::Clipboard(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ClipClearUnpinned => {
            match tokio::task::spawn_blocking(clipboard::clear_unpinned).await {
                Ok(Ok(snap)) => Response::Clipboard(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ScratchpadSave { text } => {
            match tokio::task::spawn_blocking(move || clipboard::save_scratchpad(&text)).await {
                Ok(Ok(())) => Response::Ok { message: "saved scratchpad".into() },
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::SmartModeStatus => {
            let cfg = ctx.config.read().await.clone();
            Response::SmartMode(ctx.modes.read().await.snapshot(&cfg))
        }
        Request::SmartModeSet { cinema, game, hud } => {
            {
                let mut m = ctx.modes.write().await;
                if let Some(c) = cinema {
                    m.manual_cinema = if c { Some(true) } else { None };
                }
                if let Some(g) = game {
                    m.manual_game = if g { Some(true) } else { None };
                }
                if let Some(h) = hud {
                    m.manual_hud = if h {
                        Some(true)
                    } else if m.game_active {
                        Some(false)
                    } else {
                        None
                    };
                }
            }
            let cfg = ctx.config.read().await.clone();
            let snap = ctx.niri.read().await.clone();
            let (auto_c, auto_g, det) = smart_modes::evaluate_windows(&snap, &cfg);
            let st = smart_modes::apply_mode_targets(
                &ctx.modes,
                &cfg,
                &ctx.sysctl,
                &ctx.notifs,
                auto_c,
                auto_g,
                det,
            )
            .await;
            Response::SmartMode(st)
        }
        Request::WallpaperList => {
            let cfg = ctx.config.read().await.clone();
            match tokio::task::spawn_blocking(move || theming::list_wallpapers(&cfg)).await {
                Ok(snap) => Response::Wallpapers(snap),
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WallpaperApply { path, output } => {
            let cfg = ctx.config.read().await.clone();
            let rgb_sync = cfg.rgb_sync_wallpaper;
            let sfx_on = cfg.ui_sfx_enabled;
            match tokio::task::spawn_blocking(move || {
                theming::apply_wallpaper(&path, output.as_deref(), &cfg)
            })
            .await
            {
                Ok(Ok(p)) => {
                    sfx::play("wallpaper", sfx_on);
                    if rgb_sync {
                        let (r, g, b) = theming::parse_primary_rgb(&p);
                        let _ = hardware::set_kbd(70, r, g, b).await;
                    }
                    Response::ThemePalette(p)
                }
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WallpaperRandom { output } => {
            let cfg = ctx.config.read().await.clone();
            let rgb_sync = cfg.rgb_sync_wallpaper;
            let sfx_on = cfg.ui_sfx_enabled;
            match tokio::task::spawn_blocking(move || {
                theming::apply_random_wallpaper(output.as_deref(), &cfg)
            })
            .await
            {
                Ok(Ok(p)) => {
                    sfx::play("wallpaper", sfx_on);
                    if rgb_sync {
                        let (r, g, b) = theming::parse_primary_rgb(&p);
                        let _ = hardware::set_kbd(70, r, g, b).await;
                    }
                    Response::ThemePalette(p)
                }
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WallpaperStep { delta, output } => {
            let cfg = ctx.config.read().await.clone();
            let rgb_sync = cfg.rgb_sync_wallpaper;
            let sfx_on = cfg.ui_sfx_enabled;
            match tokio::task::spawn_blocking(move || {
                theming::step_wallpaper(delta, output.as_deref(), &cfg)
            })
            .await
            {
                Ok(Ok(p)) => {
                    sfx::play("wallpaper", sfx_on);
                    if rgb_sync {
                        let (r, g, b) = theming::parse_primary_rgb(&p);
                        let _ = hardware::set_kbd(70, r, g, b).await;
                    }
                    Response::ThemePalette(p)
                }
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WallpaperSetTransition {
            shader,
            duration_ms,
        } => {
            let clean_shader = theming::normalize_wallpaper_shader(&shader);
            let clean_ms = duration_ms.clamp(300, 2400);
            let updated_cfg = {
                let mut g = ctx.config.write().await;
                g.wallpaper_shader = clean_shader.clone();
                g.wallpaper_duration_ms = clean_ms;
                g.clone()
            };
            let cfg_clone = updated_cfg.clone();
            match tokio::task::spawn_blocking(move || {
                let _ = config::save_config(&cfg_clone);
                theming::write_skwd_transition_config(&clean_shader, clean_ms)?;
                Ok::<_, anyhow::Error>(cfg_clone)
            })
            .await
            {
                Ok(Ok(c)) => Response::Config(c),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ThemeSetStyle {
            scheme,
            contrast,
            rgb_sync_wallpaper,
        } => {
            let updated_cfg = {
                let mut g = ctx.config.write().await;
                g.matugen_scheme = scheme;
                g.matugen_contrast = contrast.clamp(-1.0, 1.0);
                g.rgb_sync_wallpaper = rgb_sync_wallpaper;
                g.theme_preset = "matugen".into();
                g.clone()
            };
            let cfg_clone = updated_cfg.clone();
            match tokio::task::spawn_blocking(move || {
                let _ = config::save_config(&cfg_clone);
                let cur = theming::detect_current_wallpaper();
                let _ = theming::run_matugen_on(&cur, &cfg_clone.matugen_scheme, cfg_clone.matugen_contrast);
                let p = theming::load_palette_for_config(&cfg_clone);
                let _ = theming::sync_apps_with(&p);
                Ok::<_, anyhow::Error>(p)
            })
            .await
            {
                Ok(Ok(p)) => {
                    if updated_cfg.rgb_sync_wallpaper {
                        let (r, g, b) = theming::parse_primary_rgb(&p);
                        let _ = hardware::set_kbd(70, r, g, b).await;
                    }
                    Response::ThemePalette(p)
                }
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ThemeSetPreset {
            preset,
            mode,
            custom_colors,
        } => {
            let updated_cfg = {
                let mut g = ctx.config.write().await;
                let p_norm = preset.to_ascii_lowercase();
                if matches!(
                    p_norm.as_str(),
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
                    g.theme_preset = p_norm;
                }
                let m_norm = mode.to_ascii_lowercase();
                if matches!(m_norm.as_str(), "dark" | "darker" | "light") {
                    g.theme_mode = m_norm;
                }
                if let Some(cols) = custom_colors
                    && cols.len() >= 5
                {
                    g.custom_palette = cols.into_iter().take(5).collect();
                }
                g.clone()
            };
            let cfg_clone = updated_cfg.clone();
            match tokio::task::spawn_blocking(move || {
                let _ = config::save_config(&cfg_clone);
                let p = theming::load_palette_for_config(&cfg_clone);
                let _ = theming::sync_apps_with(&p);
                p
            })
            .await
            {
                Ok(p) => {
                    sfx::play("select", updated_cfg.ui_sfx_enabled);
                    if updated_cfg.rgb_sync_wallpaper {
                        let (r, g, b) = theming::parse_primary_rgb(&p);
                        let _ = hardware::set_kbd(70, r, g, b).await;
                    }
                    Response::ThemePalette(p)
                }
                Err(e) => Response::Error {
                    message: e.to_string(),
                },
            }
        }
        Request::LyricsFetch {
            artist,
            title,
            album,
            duration_secs,
            force,
        } => match tokio::task::spawn_blocking(move || {
            lyrics::fetch_lyrics_sync(&artist, &title, &album, duration_secs, force)
        })
        .await
        {
            Ok(snap) => Response::Lyrics(snap),
            Err(e) => Response::Error {
                message: e.to_string(),
            },
        },
        Request::LyricsNudge {
            track_key,
            delta_ms,
        } => match tokio::task::spawn_blocking(move || lyrics::nudge_offset(&track_key, delta_ms)).await {
            Ok(next_ms) => Response::Ok {
                message: format!("{next_ms}"),
            },
            Err(e) => Response::Error {
                message: e.to_string(),
            },
        },
        Request::WallhavenSearch {
            query,
            sort,
            category,
            page,
        } => match tokio::task::spawn_blocking(move || {
            wallhaven::search_sync(&query, &sort, &category, page)
        })
        .await
        {
            Ok(res) => Response::Wallhaven(res),
            Err(e) => Response::Error {
                message: e.to_string(),
            },
        },
        Request::WallhavenDownload { id, url } => {
            let cfg = ctx.config.read().await.clone();
            let rgb_sync = cfg.rgb_sync_wallpaper;
            match tokio::task::spawn_blocking(move || {
                let path = wallhaven::download_sync(&id, &url)?;
                theming::apply_wallpaper(&path, None, &cfg)
            })
            .await
            {
                Ok(Ok(p)) => {
                    if rgb_sync {
                        let (r, g, b) = theming::parse_primary_rgb(&p);
                        let _ = hardware::set_kbd(70, r, g, b).await;
                    }
                    Response::ThemePalette(p)
                }
                Ok(Err(e)) => Response::Error {
                    message: e.to_string(),
                },
                Err(e) => Response::Error {
                    message: e.to_string(),
                },
            }
        }
        Request::MusicRecognize => {
            let notifs = ctx.notifs.clone();
            match tokio::task::spawn_blocking(audio::recognize_playing_audio).await {
                Ok(Ok(label)) => {
                    let show = {
                        let mut n = notifs.write().await;
                        let _ = n.push(
                            0,
                            "Music Recognition".into(),
                            String::new(),
                            label.clone(),
                            "Judul lagu disalin ke clipboard".into(),
                            1,
                            5500,
                        );
                        !n.dnd
                    };
                    if show {
                        tokio::spawn(notifications::trigger_ui_notify());
                    }
                    Response::Ok { message: label }
                }
                Ok(Err(e)) => {
                    let msg = e.to_string();
                    let show = {
                        let mut n = notifs.write().await;
                        let _ = n.push(
                            0,
                            "Music Recognition".into(),
                            String::new(),
                            "Tidak terdeteksi".into(),
                            msg.clone(),
                            0,
                            4200,
                        );
                        !n.dnd
                    };
                    if show {
                        tokio::spawn(notifications::trigger_ui_notify());
                    }
                    Response::Error { message: msg }
                }
                Err(e) => Response::Error {
                    message: e.to_string(),
                },
            }
        }
        Request::ConfigGet => Response::Config(ctx.config.read().await.clone()),
        Request::ConfigSave(new_cfg) => {
            let prev_shader = ctx.config.read().await.window_shader.clone();
            let next_shader = new_cfg.window_shader.clone();
            let saved = new_cfg.clone();
            *ctx.config.write().await = new_cfg;
            let s2 = saved.clone();
            match tokio::task::spawn_blocking(move || {
                let c = config::save_config(&s2)?;
                if prev_shader != next_shader {
                    let _ = theming::write_niri_animation(&next_shader);
                }
                Ok::<_, anyhow::Error>(c)
            })
            .await
            {
                Ok(Ok(c)) => Response::Config(c),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::SysControlStatus => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::gather_sys_control(&mut g)
            })
            .await
            {
                Ok(snap) => Response::SysControlStatus(snap),
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WifiSetEnabled { enabled } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::wifi_set_enabled(&mut g, enabled)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WifiScan => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::wifi_scan(&mut g)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WifiConnect { ssid, password } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::wifi_connect(&mut g, &ssid, password.as_deref())
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WifiDisconnect => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::wifi_disconnect(&mut g)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::WifiForget { ssid } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::wifi_forget(&mut g, &ssid)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::BtSetEnabled { enabled } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::bt_set_enabled(&mut g, enabled)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::BtScan { enabled } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::bt_scan(&mut g, enabled)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::BtToggleDevice { mac, connect } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::bt_toggle_device(&mut g, &mac, connect)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::BtRemoveDevice { mac } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::bt_remove_device(&mut g, &mac)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::NightLightSet { enabled, temp_k } => {
            let store = ctx.sysctl.clone();
            let gamma = ctx.gamma.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::night_light_set(&mut g, enabled, temp_k, &gamma)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::CaffeineSet { enabled } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::caffeine_set(&mut g, enabled)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::AirplaneSet { enabled } => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().unwrap_or_else(|e| e.into_inner());
                net::airplane_set(&mut g, enabled)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ThemePalette => {
            let cfg = ctx.config.read().await.clone();
            Response::ThemePalette(theming::load_palette_for_config(&cfg))
        }
        Request::ThemeSync => {
            let cfg = ctx.config.read().await.clone();
            let p = theming::load_palette_for_config(&cfg);
            match theming::sync_apps_with(&p) {
                Ok(()) => Response::ThemePalette(p),
                Err(e) => Response::Error {
                    message: e.to_string(),
                },
            }
        }
        Request::LauncherList => Response::LauncherApps {
            apps: apps::list_apps(),
        },
        Request::LauncherLaunch { id } => {
            let Some(entry) = apps::find_entry(&id) else {
                return Response::Error {
                    message: format!("unknown launcher entry: {id}"),
                };
            };
            let argv = match &entry.working_dir {
                Some(dir) if !entry.exec.is_empty() => {
                    let mut cmd = vec![
                        "sh".to_string(),
                        "-c".to_string(),
                        "cd \"$1\" && shift && exec \"$@\"".to_string(),
                        "_".to_string(),
                        dir.clone(),
                    ];
                    cmd.extend(entry.exec.iter().cloned());
                    cmd
                }
                _ => entry.exec.clone(),
            };
            let niri_res = niri::send_action(serde_json::json!({ "Spawn": { "command": argv } })).await;
            if let Err(e) = niri_res {
                let Some((prog, args)) = entry.exec.split_first() else {
                    return Response::Error {
                        message: format!("empty launcher exec for {id}"),
                    };
                };
                let mut cmd = std::process::Command::new(prog);
                cmd.args(args);
                if let Some(dir) = &entry.working_dir {
                    cmd.current_dir(dir);
                }
                if let Err(se) = cmd.spawn() {
                    return Response::Error {
                        message: format!("failed launching {id} via niri ({e}) and direct ({se})"),
                    };
                }
            }
            apps::record_launch(&id);
            Response::Ok {
                message: format!("launched {}", entry.name),
            }
        }
        Request::NotifySend {
            app_name,
            summary,
            body,
            urgency,
            expire_ms,
        } => {
            let (id, show_toast) = {
                let mut st = ctx.notifs.write().await;
                let id = st.push(0, app_name, String::new(), summary, body, urgency, expire_ms);
                (id, !st.dnd || urgency >= 2)
            };
            if show_toast {
                tokio::spawn(notifications::trigger_ui_notify());
            }
            Response::Ok {
                message: format!("notification #{id}"),
            }
        }
        Request::NotifyList => Response::Notifications(ctx.notifs.read().await.snapshot()),
        Request::NotifyDismiss { id } => {
            ctx.notifs.write().await.dismiss(id);
            tokio::spawn(notifications::trigger_ui_notify());
            Response::Notifications(ctx.notifs.read().await.snapshot())
        }
        Request::NotifyAction { id, action_key } => {
            let _ = notifications::emit_action_invoked(id, &action_key).await;
            ctx.notifs.write().await.dismiss(id);
            tokio::spawn(notifications::trigger_ui_notify());
            Response::Notifications(ctx.notifs.read().await.snapshot())
        }
        Request::SceneApply { id } => {
            match scenes::apply_scene(&id, &ctx.config, &ctx.modes, &ctx.notifs, &ctx.gamma).await {
                Ok(message) => Response::Ok { message },
                Err(message) => Response::Error { message },
            }
        }
        Request::NotifyClear => {
            ctx.notifs.write().await.clear();
            tokio::spawn(notifications::trigger_ui_notify());
            Response::Notifications(ctx.notifs.read().await.snapshot())
        }
        Request::NotifySetDnd { enabled } => {
            ctx.notifs.write().await.set_dnd(enabled);
            Response::Notifications(ctx.notifs.read().await.snapshot())
        }
        Request::PolkitStatus => Response::PolkitStatus {
            prompt: ctx.polkit.read().await.current(),
        },
        Request::PolkitRespond { cookie, response } => {
            match polkit::respond(&ctx.polkit, &cookie, response).await {
                Ok(message) => Response::Ok { message },
                Err(message) => Response::Error { message },
            }
        }
        Request::PolkitCancel { cookie } => {
            ctx.polkit.write().await.cancel_cookie(&cookie);
            tokio::spawn(polkit::trigger_ui_polkit(false));
            Response::Ok {
                message: "cancelled".into(),
            }
        }
        Request::PolkitDemo => {
            let info = ctx.polkit.write().await.start_demo();
            tokio::spawn(polkit::trigger_ui_polkit(true));
            Response::PolkitStatus { prompt: Some(info) }
        }
        Request::TrayList => Response::Tray(ctx.tray.read().await.snapshot()),
        Request::TrayActivate {
            service,
            path,
            secondary,
        } => match tray::activate_tray_item(&service, &path, secondary).await {
            Ok(message) => Response::Ok { message },
            Err(e) => Response::Error {
                message: e.to_string(),
            },
        },
        Request::TrayGetMenu { service, menu_path } => {
            match tray::fetch_tray_menu(&service, &menu_path).await {
                Ok(entries) => Response::TrayMenu {
                    service,
                    menu_path,
                    entries,
                },
                Err(e) => Response::Error {
                    message: e.to_string(),
                },
            }
        }
        Request::TrayMenuClick {
            service,
            menu_path,
            id,
        } => match tray::click_tray_menu(&service, &menu_path, id).await {
            Ok(message) => Response::Ok { message },
            Err(e) => Response::Error {
                message: e.to_string(),
            },
        },
        Request::TrayTogglePin { id } => {
            let snap = ctx.tray.write().await.toggle_pin(&id);
            Response::Tray(snap)
        }
        Request::PrivacyStatus => Response::Privacy(ctx.privacy.read().await.clone()),
        Request::UpdatesStatus => Response::Updates(ctx.updates.read().await.clone()),
        Request::UpdatesRefresh => {
            let snap = updates::refresh_now(&ctx.updates, &ctx.config).await;
            Response::Updates(snap)
        }
        req @ (Request::UiShow { .. } | Request::UiClose { .. }) => forward_to_ui(&req).await,
    }
}

fn event_topic_for_request(req: &Request) -> Option<&'static str> {
    match req {
        Request::ConfigSave(_) => Some("config"),
        Request::ThemeSetPreset { .. } | Request::ThemeSetStyle { .. } | Request::ThemeSync => {
            Some("theme")
        }
        Request::WallpaperApply { .. }
        | Request::WallpaperRandom { .. }
        | Request::WallpaperStep { .. }
        | Request::WallpaperSetTransition { .. } => Some("theme"),
        Request::DisplayApplyBatch { .. }
        | Request::DisplayDeleteProfile { .. }
        | Request::DisplaySetHotplug { .. }
        | Request::DisplaySetPrimary { .. }
        | Request::DisplaySetColor { .. }
        | Request::NiriApplyOutput { .. } => Some("display"),
        Request::NotifySend { .. }
        | Request::NotifyDismiss { .. }
        | Request::NotifyAction { .. }
        | Request::NotifyClear
        | Request::NotifySetDnd { .. } => Some("notify"),
        Request::TrayActivate { .. }
        | Request::TrayMenuClick { .. }
        | Request::TrayTogglePin { .. } => Some("tray"),
        Request::UpdatesRefresh => Some("updates"),
        Request::SmartModeSet { .. } => Some("modes"),
        Request::LaptopSetMode { .. }
        | Request::LaptopSetFan { .. }
        | Request::LaptopSetKbd { .. }
        | Request::LaptopSetFnLock { .. }
        | Request::LaptopSetCharge { .. }
        | Request::LaptopSetPowerLimit { .. }
        | Request::LaptopSetPowerLimitEx { .. }
        | Request::LaptopSetBrightness { .. }
        | Request::LaptopSetWebcam { .. }
        | Request::NightLightSet { .. }
        | Request::CaffeineSet { .. }
        | Request::AirplaneSet { .. }
        | Request::WifiSetEnabled { .. }
        | Request::WifiConnect { .. }
        | Request::WifiDisconnect
        | Request::WifiForget { .. }
        | Request::BtSetEnabled { .. }
        | Request::BtToggleDevice { .. }
        | Request::BtRemoveDevice { .. } => Some("power"),
        Request::AudioSetEasyEffectsBypass { .. }
        | Request::AudioLoadEasyEffectsPreset { .. }
        | Request::AudioApplyEq { .. }
        | Request::AudioSetDefaultSink { .. }
        | Request::AudioSetDefaultSource { .. }
        | Request::AudioSetSourceVolume { .. }
        | Request::AudioSetStreamVolume { .. }
        | Request::AudioToggleStreamMute { .. }
        | Request::AudioSetAutoEq { .. } => Some("media"),
        _ => None,
    }
}

async fn handle_client(stream: UnixStream, ctx: DaemonCtx) -> Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match wibu_proto::parse_request(trimmed) {
            Ok(req) => {
                let topic = event_topic_for_request(&req);
                let resp = dispatch(req, &ctx).await;
                if let Some(t) = topic
                    && !matches!(resp, Response::Error { .. })
                {
                    events::emit(t);
                }
                resp
            }
            Err(e) => Response::Error {
                message: format!("invalid request: {e}"),
            },
        };
        let mut out = serde_json::to_string(&resp)?;
        out.push('\n');
        writer.write_all(out.as_bytes()).await?;
    }
    Ok(())
}
