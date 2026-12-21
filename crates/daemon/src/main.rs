mod apps;
mod audio;
mod clipboard;
mod hardware;
mod net;
mod niri;
mod notifications;
mod polkit;
mod theming;

use anyhow::Result;
use audio::AudioStore;
use net::SysControlStore;
use notifications::NotifyStore;
use polkit::PolkitStore;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::RwLock;
use wibu_proto::{NiriSnapshot, Request, Response, daemon_socket_path, ui_socket_path};

#[derive(Clone)]
struct DaemonCtx {
    niri: Arc<RwLock<NiriSnapshot>>,
    notifs: Arc<RwLock<NotifyStore>>,
    polkit: Arc<RwLock<PolkitStore>>,
    audio: Arc<Mutex<AudioStore>>,
    sysctl: Arc<Mutex<SysControlStore>>,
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

    let ctx = DaemonCtx {
        niri: Arc::new(RwLock::new(NiriSnapshot::default())),
        notifs: Arc::new(RwLock::new(NotifyStore::load())),
        polkit: Arc::new(RwLock::new(PolkitStore::default())),
        audio: Arc::new(Mutex::new(AudioStore::default())),
        sysctl: Arc::new(Mutex::new(SysControlStore::default())),
        started: Instant::now(),
    };
    tokio::spawn(niri::run_event_loop(ctx.niri.clone()));
    tokio::spawn(notifications::run_dbus_service(ctx.notifs.clone()));
    tokio::spawn(polkit::run_polkit_agent(ctx.polkit.clone()));
    tokio::spawn(clipboard::run_watcher_supervisor());
    tokio::spawn(audio::run_auto_eq_watcher(
        ctx.audio.clone(),
        ctx.notifs.clone(),
    ));

    loop {
        let (stream, _) = listener.accept().await?;
        let c = ctx.clone();
        tokio::spawn(async move {
            let _ = handle_client(stream, c).await;
        });
    }
}

async fn forward_to_ui(req: &Request) -> Response {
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
                let mut g = store.lock().expect("audio mutex");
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
        Request::SysControlStatus => {
            let store = ctx.sysctl.clone();
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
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
            match tokio::task::spawn_blocking(move || {
                let mut g = store.lock().expect("sysctl mutex");
                net::night_light_set(&mut g, enabled, temp_k)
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
                let mut g = store.lock().expect("sysctl mutex");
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
                let mut g = store.lock().expect("sysctl mutex");
                net::airplane_set(&mut g, enabled)
            })
            .await
            {
                Ok(Ok(snap)) => Response::SysControlStatus(snap),
                Ok(Err(e)) => Response::Error { message: e.to_string() },
                Err(e) => Response::Error { message: e.to_string() },
            }
        }
        Request::ThemePalette => Response::ThemePalette(theming::load_palette()),
        Request::ThemeSync => match theming::sync_apps() {
            Ok(p) => Response::ThemePalette(p),
            Err(e) => Response::Error { message: e.to_string() },
        },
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
                let mut cmd = std::process::Command::new(&entry.exec[0]);
                cmd.args(&entry.exec[1..]);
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
        req @ (Request::UiShow { .. } | Request::UiClose { .. }) => forward_to_ui(&req).await,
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
        let resp = match serde_json::from_str::<Request>(trimmed) {
            Ok(req) => dispatch(req, &ctx).await,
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
