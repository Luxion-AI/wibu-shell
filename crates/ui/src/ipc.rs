use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use wibu_proto::{
    AppEntry, AudioSnapshot, ClipboardSnapshot, DisplayManagerSnapshot, LaptopStatus,
    LyricsSnapshot, NiriOutputInfo, NiriSnapshot, NotificationSnapshot, PolkitPromptInfo,
    PrivacySnapshot, Request, Response, ShellConfig, SmartModeSnapshot, SysMonitorSnapshot,
    SystemControlSnapshot, ThemePalette, TrayMenuEntry, TraySnapshot, UpdatesSnapshot,
    WallhavenSearchResult, WallpaperStudioSnapshot, daemon_socket_path, ui_socket_path,
};

#[derive(Deserialize)]
struct StatusTag {
    status: String,
}

#[derive(Deserialize)]
struct PongBody {
    version: String,
    uptime_secs: u64,
}

#[derive(Deserialize)]
struct NiriOutputsBody {
    outputs: Vec<NiriOutputInfo>,
}

#[derive(Deserialize)]
struct LauncherAppsBody {
    apps: Vec<AppEntry>,
}

#[derive(Deserialize)]
struct PolkitBody {
    prompt: Option<PolkitPromptInfo>,
}

#[derive(Deserialize)]
struct TrayMenuBody {
    service: String,
    menu_path: String,
    entries: Vec<TrayMenuEntry>,
}

#[derive(Deserialize)]
struct MessageBody {
    message: String,
}

/// Parses `wibud` JSON directly into concrete structs to avoid `#[serde(tag = "status")]`
/// Content-buffering failures when `park-domain` enables `serde_json/arbitrary_precision`.
fn parse_response(raw: &str) -> Result<Response, String> {
    let tag: StatusTag = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let parse = |msg: serde_json::Error| msg.to_string();
    Ok(match tag.status.as_str() {
        "pong" => {
            let b: PongBody = serde_json::from_str(raw).map_err(parse)?;
            Response::Pong {
                version: b.version,
                uptime_secs: b.uptime_secs,
            }
        }
        "niri_snapshot" => Response::NiriSnapshot(serde_json::from_str::<NiriSnapshot>(raw).map_err(parse)?),
        "niri_outputs" => {
            let b: NiriOutputsBody = serde_json::from_str(raw).map_err(parse)?;
            Response::NiriOutputs { outputs: b.outputs }
        }
        "display_state" => Response::DisplayState(
            serde_json::from_str::<DisplayManagerSnapshot>(raw).map_err(parse)?,
        ),
        "sys_monitor" => Response::SysMonitor(serde_json::from_str::<SysMonitorSnapshot>(raw).map_err(parse)?),
        "laptop_status" => Response::LaptopStatus(serde_json::from_str::<LaptopStatus>(raw).map_err(parse)?),
        "audio_status" => Response::AudioStatus(serde_json::from_str::<AudioSnapshot>(raw).map_err(parse)?),
        "sys_control_status" => {
            Response::SysControlStatus(serde_json::from_str::<SystemControlSnapshot>(raw).map_err(parse)?)
        }
        "theme_palette" => Response::ThemePalette(serde_json::from_str::<ThemePalette>(raw).map_err(parse)?),
        "launcher_apps" => {
            let b: LauncherAppsBody = serde_json::from_str(raw).map_err(parse)?;
            Response::LauncherApps { apps: b.apps }
        }
        "clipboard" => Response::Clipboard(serde_json::from_str::<ClipboardSnapshot>(raw).map_err(parse)?),
        "smart_mode" => Response::SmartMode(serde_json::from_str::<SmartModeSnapshot>(raw).map_err(parse)?),
        "wallpapers" => Response::Wallpapers(serde_json::from_str::<WallpaperStudioSnapshot>(raw).map_err(parse)?),
        "config" => Response::Config(serde_json::from_str::<ShellConfig>(raw).map_err(parse)?),
        "notifications" => Response::Notifications(serde_json::from_str::<NotificationSnapshot>(raw).map_err(parse)?),
        "polkit_status" => {
            let b: PolkitBody = serde_json::from_str(raw).map_err(parse)?;
            Response::PolkitStatus { prompt: b.prompt }
        }
        "tray" => Response::Tray(serde_json::from_str::<TraySnapshot>(raw).map_err(parse)?),
        "tray_menu" => {
            let b: TrayMenuBody = serde_json::from_str(raw).map_err(parse)?;
            Response::TrayMenu {
                service: b.service,
                menu_path: b.menu_path,
                entries: b.entries,
            }
        }
        "privacy" => Response::Privacy(serde_json::from_str::<PrivacySnapshot>(raw).map_err(parse)?),
        "updates" => Response::Updates(serde_json::from_str::<UpdatesSnapshot>(raw).map_err(parse)?),
        "lyrics" => Response::Lyrics(serde_json::from_str::<LyricsSnapshot>(raw).map_err(parse)?),
        "wallhaven" => Response::Wallhaven(serde_json::from_str::<WallhavenSearchResult>(raw).map_err(parse)?),
        "ok" => {
            let b: MessageBody = serde_json::from_str(raw).map_err(parse)?;
            Response::Ok { message: b.message }
        }
        "error" => {
            let b: MessageBody = serde_json::from_str(raw).map_err(parse)?;
            Response::Error { message: b.message }
        }
        other => return Err(format!("unknown daemon response status: {other}")),
    })
}

pub fn send_ui_ipc(req: &Request) -> bool {
    let Ok(mut stream) = UnixStream::connect(ui_socket_path()) else {
        return false;
    };
    let Ok(mut line) = serde_json::to_string(req) else {
        return false;
    };
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() {
        return false;
    }
    let mut reply = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut reply).is_ok()
}

pub fn rpc(req: &Request) -> Result<Response, String> {
    let mut stream = UnixStream::connect(daemon_socket_path()).map_err(|e| e.to_string())?;
    let mut line = serde_json::to_string(req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut reply).map_err(|e| e.to_string())?;
    parse_response(reply.trim())
}

pub fn fetch_all_sync() -> (ThemePalette, LaptopStatus, NiriSnapshot) {
    let palette = match rpc(&Request::ThemePalette) {
        Ok(Response::ThemePalette(p)) => p,
        _ => ThemePalette::default(),
    };
    let laptop = match rpc(&Request::LaptopStatus) {
        Ok(Response::LaptopStatus(l)) => l,
        _ => LaptopStatus::default(),
    };
    let niri = match rpc(&Request::NiriSnapshot) {
        Ok(Response::NiriSnapshot(n)) => n,
        _ => NiriSnapshot::default(),
    };
    (palette, laptop, niri)
}

pub fn fetch_apps_sync() -> Vec<AppEntry> {
    match rpc(&Request::LauncherList) {
        Ok(Response::LauncherApps { apps }) => apps,
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_laptop_status_with_arbitrary_precision_enabled() {
        let raw = r#"{"status":"laptop_status","tccdAvailable":true,"tccdVersion":"3.2.0","mode":"balanced","ppdProfile":"balanced","epp":"balance_performance","cpuMaxGHz":4.4,"cpuHwMaxGHz":4.4,"activeProfileId":"__default_custom_profile__","activeProfileName":"Balanced","odmProfile":"entertainment","fanMode":"balanced","fanProfileName":"Balanced","fanMinSpeed":0,"telemetry":{"cpuTemp":54,"cpuFan":-1,"cpuPowerW":-1.0,"cpuMaxW":0,"gpuTemp":49,"gpuFan":-1,"gpuPowerW":1.6,"gpuMaxW":-1,"gpuClockMHz":210,"gpuMaxClockMHz":3105},"keyboard":{"available":true,"maxBrightness":255,"brightness":70,"red":128,"green":213,"blue":211,"mode":0,"fnLockSupported":true,"fnLock":false},"battery":{"chargeStart":70,"chargeEnd":80,"startChoices":[40,50,60,70,80,95],"endChoices":[60,70,80,90,100]},"webcam":{"available":true,"enabled":true},"powerSupply":{"acOnline":true,"batteryCapacity":16,"batteryStatus":"Charging"},"backlight":{"available":true,"percent":1}}"#;
        match parse_response(raw) {
            Ok(Response::LaptopStatus(st)) => {
                assert!(st.power_supply.ac_online);
                assert_eq!(st.power_supply.battery_capacity, 16);
                assert!((st.telemetry.gpu_power_w - 1.6).abs() < 0.01);
            }
            other => panic!("expected LaptopStatus, got {other:?}"),
        }
    }
}
