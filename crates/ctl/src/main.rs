use anyhow::{Context, Result, anyhow};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use wibu_proto::{
    AppEntry, AudioSnapshot, ClipboardSnapshot, DisplayManagerSnapshot, LaptopStatus,
    LyricsSnapshot, NiriOutputInfo, NiriSnapshot, NotificationSnapshot, PolkitPromptInfo,
    PrivacySnapshot, Request, Response, ShellConfig, SmartModeSnapshot, SysMonitorSnapshot,
    SystemControlSnapshot, ThemePalette, TrayMenuEntry, TraySnapshot, UpdatesSnapshot,
    WallhavenSearchResult, WallpaperStudioSnapshot, daemon_socket_path,
};

/// Parses `wibud` JSON directly into concrete structs to avoid `#[serde(tag = "status")]`
/// Content-buffering failures when `serde_json/arbitrary_precision` is enabled transitively.
fn parse_response(raw: &str) -> Result<Response> {
    let val: serde_json::Value = serde_json::from_str(raw)?;
    let status = val
        .get("status")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing status field in daemon response"))?;
    let get_field = |k: &str| -> Result<serde_json::Value> {
        val.get(k)
            .cloned()
            .ok_or_else(|| anyhow!("missing field `{k}` for status `{status}`"))
    };
    Ok(match status {
        "pong" => Response::Pong {
            version: serde_json::from_value(get_field("version")?)?,
            uptime_secs: serde_json::from_value(get_field("uptime_secs")?)?,
        },
        "niri_snapshot" => Response::NiriSnapshot(serde_json::from_str::<NiriSnapshot>(raw)?),
        "niri_outputs" => Response::NiriOutputs {
            outputs: serde_json::from_value::<Vec<NiriOutputInfo>>(get_field("outputs")?)?,
        },
        "display_state" => {
            Response::DisplayState(serde_json::from_str::<DisplayManagerSnapshot>(raw)?)
        }
        "sys_monitor" => Response::SysMonitor(serde_json::from_str::<SysMonitorSnapshot>(raw)?),
        "laptop_status" => Response::LaptopStatus(serde_json::from_str::<LaptopStatus>(raw)?),
        "audio_status" => Response::AudioStatus(serde_json::from_str::<AudioSnapshot>(raw)?),
        "sys_control_status" => {
            Response::SysControlStatus(serde_json::from_str::<SystemControlSnapshot>(raw)?)
        }
        "theme_palette" => Response::ThemePalette(serde_json::from_str::<ThemePalette>(raw)?),
        "launcher_apps" => Response::LauncherApps {
            apps: serde_json::from_value::<Vec<AppEntry>>(get_field("apps")?)?,
        },
        "clipboard" => Response::Clipboard(serde_json::from_str::<ClipboardSnapshot>(raw)?),
        "smart_mode" => Response::SmartMode(serde_json::from_str::<SmartModeSnapshot>(raw)?),
        "wallpapers" => Response::Wallpapers(serde_json::from_str::<WallpaperStudioSnapshot>(raw)?),
        "config" => Response::Config(serde_json::from_str::<ShellConfig>(raw)?),
        "notifications" => Response::Notifications(serde_json::from_str::<NotificationSnapshot>(raw)?),
        "polkit_status" => Response::PolkitStatus {
            prompt: serde_json::from_value::<Option<PolkitPromptInfo>>(get_field("prompt")?)?,
        },
        "tray" => Response::Tray(serde_json::from_str::<TraySnapshot>(raw)?),
        "tray_menu" => Response::TrayMenu {
            service: serde_json::from_value(get_field("service")?)?,
            menu_path: serde_json::from_value(get_field("menu_path")?)?,
            entries: serde_json::from_value::<Vec<TrayMenuEntry>>(get_field("entries")?)?,
        },
        "privacy" => Response::Privacy(serde_json::from_str::<PrivacySnapshot>(raw)?),
        "updates" => Response::Updates(serde_json::from_str::<UpdatesSnapshot>(raw)?),
        "lyrics" => Response::Lyrics(serde_json::from_str::<LyricsSnapshot>(raw)?),
        "wallhaven" => Response::Wallhaven(serde_json::from_str::<WallhavenSearchResult>(raw)?),
        "ok" => Response::Ok {
            message: serde_json::from_value(get_field("message")?)?,
        },
        "error" => Response::Error {
            message: serde_json::from_value(get_field("message")?)?,
        },
        other => return Err(anyhow!("unknown daemon response status: {other}")),
    })
}

fn send_request(req: &Request) -> Result<Response> {
    let sock = daemon_socket_path();
    let mut stream = UnixStream::connect(&sock)
        .with_context(|| format!("failed connecting to wibud at {} (is wibud running?)", sock.display()))?;
    let mut line = serde_json::to_string(req)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut reply = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut reply)?;
    parse_response(reply.trim())
}

fn try_toast(app: &str, summary: &str, body: &str) {
    let _ = send_request(&Request::NotifySend {
        app_name: app.into(),
        summary: summary.into(),
        body: body.into(),
        urgency: 1,
        expire_ms: 4200,
    });
}

fn parse_bool(s: &str) -> bool {
    matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes")
}

fn timestamp_tag() -> String {
    let out = Command::new("date")
        .arg("+%Y-%m-%d_%H-%M-%S")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if out.is_empty() { "capture".into() } else { out }
}

fn copy_clipboard_bytes(data: &[u8]) {
    if let Ok(mut child) = Command::new("wl-copy").stdin(Stdio::piped()).spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(data);
        }
        let _ = child.wait();
    }
}

fn run_screenshot(mode: Option<&str>) -> Result<i32> {
    let req = Request::UiShow {
        panel: "screenshot".into(),
        title: mode.map(str::to_string),
        value: None,
    };
    if send_request(&req).is_ok() {
        return Ok(0);
    }
    // Fallback when wibu-ui daemon isn't running
    let slurp = Command::new("slurp").output().context("running slurp")?;
    if !slurp.status.success() {
        return Ok(0);
    }
    let geom = String::from_utf8_lossy(&slurp.stdout).trim().to_string();
    if geom.is_empty() {
        return Ok(0);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(&home).join("Pictures/Screenshots");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("wibu_{}.png", timestamp_tag()));
    let st = Command::new("grim")
        .args(["-g", &geom, &path.to_string_lossy()])
        .status()
        .context("running grim")?;
    if !st.success() {
        return Err(anyhow!("grim failed"));
    }
    if let Ok(bytes) = std::fs::read(&path) {
        copy_clipboard_bytes(&bytes);
    }
    try_toast(
        "Wibu Screenshot",
        "Screenshot tersimpan & disalin",
        &path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
    );
    if mode == Some("annotate") {
        let _ = Command::new("swappy")
            .args(["-f", &path.to_string_lossy()])
            .spawn();
    }
    println!("{}", path.display());
    Ok(0)
}

fn read_wpctl_volume(target: &str) -> (u8, bool) {
    let Ok(out) = Command::new("wpctl").args(["get-volume", target]).output() else {
        return (0, false);
    };
    let s = String::from_utf8_lossy(&out.stdout);
    let muted = s.contains("MUTED");
    let pct = s
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse::<f32>().ok())
        .map(|f| (f * 100.0).round().clamp(0.0, 100.0) as u8)
        .unwrap_or(0);
    (pct, muted)
}

fn show_osd(title: &str, value: Option<u8>) {
    let _ = send_request(&Request::UiShow {
        panel: "osd".into(),
        title: Some(title.into()),
        value,
    });
}

fn run_osd_step(kind: &str) -> Result<i32> {
    match kind {
        "brightness-up" | "brightness-down" => {
            let cur = match send_request(&Request::LaptopStatus)? {
                Response::LaptopStatus(st) => st.backlight.percent.clamp(0, 100) as i32,
                _ => 50,
            };
            let delta = if kind == "brightness-up" {
                if cur < 10 { 1 } else { 5 }
            } else if cur <= 10 {
                -1
            } else {
                -5
            };
            let next = (cur + delta).clamp(1, 100) as u8;
            let _ = send_request(&Request::LaptopSetBrightness { percent: next });
            show_osd("Brightness", Some(next));
        }
        "volume-up" | "volume-down" => {
            let step = if kind == "volume-up" { "5%+" } else { "5%-" };
            let _ = Command::new("wpctl")
                .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", step])
                .status();
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            show_osd(if muted { "Muted" } else { "Volume" }, Some(pct));
        }
        "volume-mute" => {
            let _ = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                .status();
            let (pct, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SINK@");
            show_osd(if muted { "Muted" } else { "Volume" }, Some(if muted { 0 } else { pct }));
        }
        "mic-mute" => {
            let _ = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                .status();
            let (_, muted) = read_wpctl_volume("@DEFAULT_AUDIO_SOURCE@");
            show_osd(if muted { "Mic Muted" } else { "Mic Active" }, None);
        }
        _ => return Ok(usage()),
    }
    Ok(0)
}

fn run_theme_apply(src: &str) -> Result<i32> {
    let src_path = PathBuf::from(src);
    if !src_path.exists() {
        return Err(anyhow!("wallpaper path not found: {src}"));
    }
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"))
        .join("wibu-shell");
    let matugen_dir = cache.join("matugen");
    std::fs::create_dir_all(&matugen_dir)?;

    let lower = src.to_ascii_lowercase();
    let img_path = if [".mp4", ".mkv", ".webm", ".mov", ".avi", ".m4v", ".gif"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        let frame = cache.join("video-frame.png");
        let ok = Command::new("ffmpeg")
            .args([
                "-y", "-loglevel", "error", "-ss", "00:00:01", "-i", src, "-frames:v", "1",
                &frame.to_string_lossy(),
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            || Command::new("ffmpeg")
                .args([
                    "-y", "-loglevel", "error", "-i", src, "-frames:v", "1",
                    &frame.to_string_lossy(),
                ])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        if ok && frame.is_file() { frame } else { src_path }
    } else {
        src_path
    };

    let (preset, scheme, contrast) = match send_request(&Request::ConfigGet) {
        Ok(Response::Config(c)) => (
            c.theme_preset,
            c.matugen_scheme,
            format!("{:.2}", c.matugen_contrast.clamp(-1.0, 1.0)),
        ),
        _ => (
            "matugen".to_string(),
            "scheme-tonal-spot".to_string(),
            "0.00".to_string(),
        ),
    };
    if preset.eq_ignore_ascii_case("matugen") {
        let out = Command::new("matugen")
            .args([
                "image",
                &img_path.to_string_lossy(),
                "--mode",
                "dark",
                "--type",
                &scheme,
                "--contrast",
                &contrast,
                "--source-color-index",
                "0",
                "--json",
                "hex",
            ])
            .output()
            .context("running matugen")?;
        if !out.status.success() || out.stdout.is_empty() {
            return Err(anyhow!("matugen failed generating palette"));
        }
        let target = matugen_dir.join("colors.json");
        let tmp = matugen_dir.join(format!("colors.{}.tmp", std::process::id()));
        std::fs::write(&tmp, &out.stdout)?;
        std::fs::rename(&tmp, &target)?;

        // Also run user's ~/.config/matugen/config.toml if present (keeps GTK/etc. synced)
        let user_matugen = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
            })
            .join("matugen/config.toml");
        if user_matugen.is_file() {
            let _ = Command::new("matugen")
                .args([
                    "image",
                    &img_path.to_string_lossy(),
                    "--config",
                    &user_matugen.to_string_lossy(),
                    "--mode",
                    "dark",
                    "--type",
                    &scheme,
                    "--contrast",
                    &contrast,
                    "--source-color-index",
                    "0",
                    "--quiet",
                ])
                .status();
        }
    }

    let _ = send_request(&Request::ThemeSync);
    // Notify live wibu-ui to crossfade palette & frame the wallpaper swap with Cinema Banner
    let label = std::path::Path::new(src)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Wallpaper".into());
    let _ = send_request(&Request::UiShow {
        panel: "wall-cine".into(),
        title: Some(label),
        value: None,
    });
    println!("{}", matugen_dir.join("colors.json").display());
    Ok(0)
}

/// Pure-Rust Wayland color picker using `slurp -p` + `grim -t ppm -` (zero external picker needed!).
fn parse_ppm_hex(ppm: &[u8]) -> Option<String> {
    // P6 <width> <height> <maxval>\n<RGB bytes>
    if !ppm.starts_with(b"P6") {
        return None;
    }
    let mut i = 2usize;
    let mut tokens = 0usize;
    while i < ppm.len() && tokens < 3 {
        while i < ppm.len() && ppm[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < ppm.len() && ppm[i] == b'#' {
            while i < ppm.len() && ppm[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        while i < ppm.len() && !ppm[i].is_ascii_whitespace() {
            i += 1;
        }
        if i > start {
            tokens += 1;
        }
    }
    // Skip single whitespace byte separating header from binary RGB payload
    if i < ppm.len() && ppm[i].is_ascii_whitespace() {
        i += 1;
    }
    if i + 3 <= ppm.len() {
        Some(format!("#{:02X}{:02X}{:02X}", ppm[i], ppm[i + 1], ppm[i + 2]))
    } else {
        None
    }
}

fn run_pick_color() -> Result<i32> {
    let req = Request::UiShow {
        panel: "picker".into(),
        title: None,
        value: None,
    };
    if send_request(&req).is_ok() {
        return Ok(0);
    }
    // Fallback when wibu-ui daemon isn't running
    let slurp = Command::new("slurp").arg("-p").output().context("running slurp -p")?;
    if !slurp.status.success() {
        return Ok(0);
    }
    let geom = String::from_utf8_lossy(&slurp.stdout).trim().to_string();
    if geom.is_empty() {
        return Ok(0);
    }
    let grim = Command::new("grim")
        .args(["-g", &geom, "-t", "ppm", "-"])
        .output()
        .context("running grim ppm")?;
    let hex = parse_ppm_hex(&grim.stdout).ok_or_else(|| anyhow!("failed parsing picked pixel"))?;
    copy_clipboard_bytes(hex.as_bytes());
    try_toast("Color Picker", &hex, "Kode warna disalin ke clipboard");
    println!("{hex}");
    Ok(0)
}

fn run_record_toggle() -> Result<i32> {
    let running = Command::new("pgrep")
        .args(["-x", "wf-recorder"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if running {
        let _ = Command::new("pkill").args(["-INT", "wf-recorder"]).status();
        try_toast("Screen Recorder", "Rekaman dihentikan", "Tersimpan di ~/Videos/Recordings");
        return Ok(0);
    }
    let slurp = Command::new("slurp").output().context("running slurp")?;
    if !slurp.status.success() {
        return Ok(0);
    }
    let geom = String::from_utf8_lossy(&slurp.stdout).trim().to_string();
    if geom.is_empty() {
        return Ok(0);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(&home).join("Videos/Recordings");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("wibu_{}.mp4", timestamp_tag()));
    Command::new("wf-recorder")
        .args(["-g", &geom, "-f", &path.to_string_lossy()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("spawning wf-recorder")?;
    try_toast("Screen Recorder", "Merekam layar", "Klik tombol rekam lagi untuk berhenti");
    println!("{}", path.display());
    Ok(0)
}

fn usage() -> i32 {
    eprintln!(
        "Usage: wibu-ctl <command>\n\
         \n\
         Commands:\n\
           ping\n\
           config get\n\
           niri status | focus-ws <id> | focus-win <id> | close-win <id>\n\
           laptop status | set-mode <mode> | set-fan <fan> | set-kbd <b r g bl> |\n\
                  set-fn-lock <bool> | set-charge <start> <end> | set-rapl <pl1> <pl2> [tau_s] |\n\
                  rapl-mode <global|balanced|performance|battery> <pl1> <pl2> [tau_s] | set-brightness <pct> |\n\
                  set-webcam <bool>\n\
           audio status | bypass <bool> | preset <name> | recognize\n\
           sys status | wifi-scan | wifi-connect <ssid> [password] | bt-scan <bool> |\n\
               night-light <off|kelvin> | caffeine <bool>\n\
           mode status | game <bool> | cinema <bool> | hud <bool>\n\
           tray list | pin <id>\n\
           privacy status\n\
           updates status | refresh\n\
           lyrics <artist> <title>\n\
           wallhaven <query> [toplist|hot|random]\n\
           clip list | clear\n\
           theme palette | sync | sync-boot | apply <wallpaper-path> | preset <id> [dark|darker|light] | mode <dark|darker|light>\n\
           launcher list | launch <id>\n\
           notify [app] <summary> [body] | notify-list | notify-clear | dnd <on|off>\n\
           osd brightness-up | brightness-down | volume-up | volume-down | volume-mute | mic-mute\n\
           sfx <tick|select|wallpaper|shutter|chime|lock|unlock>\n\
           display [status | primary <name|laptop|external|auto> | brightness <name|external> <pct|+n|-n> | warmth <name|external> <kelvin|off>]\n\
           polkit-demo | polkit-cancel | screenshot [--fullscreen|--save|--annotate|--ocr|--qr|--lens|--record]\n\
           pick-color | record | lock | wallpaper\n\
           ui launcher | panel [quick|audio|net|power] | pocket [sub] | clipboard |\n\
              wallpapers [wallhaven|themes] | settings [display] | welcome | hud [on|off] | lyrics [on|off] | desktop [on|off|edit] |\n\
              keybinds | emoji | eqpad | switcher [prev] | monitor | picker | transition [style] |\n\
              mc | dock | dock-clipboard | dock-timer | dock-files | dock-shelf |\n\
              bar | bar-media [eq|presets|lyrics] | bar-weather | bar-calendar | bar-battery |\n\
              bar-resources | bar-notifications | bar-workspaces | bar-tray |\n\
              bar-privacy | bar-updates | powermenu | wheel | theme-wheel | scenes-wheel | stash |\n\
              scene <coding|gaming-chill|gaming-overlord|chill> |\n\
              screenshot | osd <title> [value] | close [panel]"
    );
    2
}

fn run() -> Result<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Ok(usage());
    }

    let slice: Vec<&str> = args.iter().map(String::as_str).collect();
    match slice.as_slice() {
        ["screenshot"] => return run_screenshot(None),
        ["screenshot", "--fullscreen"] => return run_screenshot(Some("fullscreen")),
        ["screenshot", "--save"] => return run_screenshot(Some("save")),
        ["screenshot", "--annotate"] => return run_screenshot(Some("annotate")),
        ["screenshot", "--ocr"] => return run_screenshot(Some("ocr")),
        ["screenshot", "--qr"] => return run_screenshot(Some("qr")),
        ["screenshot", "--lens"] => return run_screenshot(Some("lens")),
        ["screenshot", "--record"] => return run_screenshot(Some("record")),
        ["osd", kind] => return run_osd_step(kind),
        ["theme", "apply", path] => return run_theme_apply(path),
        ["theme", "sync-boot"] => {
            let st = Command::new("pkexec")
                .arg("/usr/local/bin/wibu-sync-boot")
                .status();
            return match st {
                Ok(s) if s.success() => {
                    if let Ok(Response::Config(c)) = send_request(&Request::ConfigGet) {
                        let cache = std::env::var_os("XDG_CACHE_HOME")
                            .map(PathBuf::from)
                            .unwrap_or_else(|| {
                                PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                                    .join(".cache")
                            })
                            .join("wibu-shell/boot-synced.tag");
                        if let Some(parent) = cache.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let _ = std::fs::write(cache, format!("{}:{}\n", c.theme_preset, c.theme_mode));
                    }
                    Ok(0)
                }
                Ok(s) => Ok(s.code().unwrap_or(1)),
                Err(e) => {
                    eprintln!("wibu-ctl: failed to run wibu-sync-boot: {e}");
                    Ok(1)
                }
            };
        }
        ["sfx", event] => {
            let _ = send_request(&Request::PlaySfx {
                event: (*event).into(),
            });
            return Ok(0);
        }
        ["pick-color"] => return run_pick_color(),
        ["record"] => return run_record_toggle(),
        ["lock"] => {
            let ui_ok = send_request(&Request::UiShow {
                panel: "lock-curtain".into(),
                title: None,
                value: None,
            })
            .is_ok();
            if !ui_ok && Command::new("wibu-lock").spawn().is_err() {
                let _ = Command::new("loginctl").arg("lock-session").spawn();
            }
            return Ok(0);
        }
        ["lock", "--style", style] => {
            let ui_ok = send_request(&Request::UiShow {
                panel: "lock-curtain".into(),
                title: Some((*style).into()),
                value: None,
            })
            .is_ok();
            if !ui_ok && Command::new("wibu-lock").args(["--style", style]).spawn().is_err() {
                let _ = Command::new("loginctl").arg("lock-session").spawn();
            }
            return Ok(0);
        }
        ["wallpaper"] => {
            let ui_ok = send_request(&Request::UiShow {
                panel: "wall-strip".into(),
                title: None,
                value: None,
            })
            .is_ok();
            if !ui_ok {
                let _ = Command::new("skwd-wall-v2").spawn();
            }
            return Ok(0);
        }
        ["wallpaper", "skwd"] => {
            let _ = Command::new("skwd-wall-v2").spawn();
            return Ok(0);
        }
        ["scene", id] => {
            let resp = send_request(&Request::SceneApply {
                id: (*id).into(),
            })?;
            match &resp {
                Response::Ok { message } => {
                    show_osd(message, None);
                    println!("{message}");
                }
                Response::Error { message } => return Err(anyhow!(message.clone())),
                _ => println!("{}", serde_json::to_string_pretty(&resp)?),
            }
            return Ok(0);
        }
        ["wallpaper", "next"] => {
            let _ = send_request(&Request::WallpaperStep {
                delta: 1,
                output: None,
            })?;
            let label = match send_request(&Request::WallpaperList) {
                Ok(Response::Wallpapers(w)) => PathBuf::from(&w.current_path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Wallpaper".into()),
                _ => "Wallpaper".into(),
            };
            let _ = send_request(&Request::UiShow {
                panel: "wall-cine".into(),
                title: Some(label),
                value: None,
            });
            return Ok(0);
        }
        ["wallpaper", "prev"] => {
            let _ = send_request(&Request::WallpaperStep {
                delta: -1,
                output: None,
            })?;
            let label = match send_request(&Request::WallpaperList) {
                Ok(Response::Wallpapers(w)) => PathBuf::from(&w.current_path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Wallpaper".into()),
                _ => "Wallpaper".into(),
            };
            let _ = send_request(&Request::UiShow {
                panel: "wall-cine".into(),
                title: Some(label),
                value: None,
            });
            return Ok(0);
        }
        ["wallpaper", "random"] => {
            let _ = send_request(&Request::WallpaperRandom { output: None })?;
            let label = match send_request(&Request::WallpaperList) {
                Ok(Response::Wallpapers(w)) => PathBuf::from(&w.current_path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Wallpaper".into()),
                _ => "Wallpaper".into(),
            };
            let _ = send_request(&Request::UiShow {
                panel: "wall-cine".into(),
                title: Some(label),
                value: None,
            });
            return Ok(0);
        }
        ["wallpaper", "apply", path] => {
            let _ = send_request(&Request::WallpaperApply {
                path: (*path).into(),
                output: None,
            })?;
            let label = PathBuf::from(path)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Wallpaper".into());
            let _ = send_request(&Request::UiShow {
                panel: "wall-cine".into(),
                title: Some(label),
                value: None,
            });
            return Ok(0);
        }
        ["wallpaper", "shader", shader] => {
            let cur_ms = match send_request(&Request::ConfigGet) {
                Ok(Response::Config(c)) => c.wallpaper_duration_ms,
                _ => 950,
            };
            let resp = send_request(&Request::WallpaperSetTransition {
                shader: (*shader).into(),
                duration_ms: cur_ms,
            })?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            return Ok(0);
        }
        ["wallpaper", "shader", shader, ms] => {
            let duration_ms: u32 = ms.parse().unwrap_or(950);
            let resp = send_request(&Request::WallpaperSetTransition {
                shader: (*shader).into(),
                duration_ms,
            })?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            return Ok(0);
        }
        ["display", "primary", target] => {
            let resp = send_request(&Request::DisplaySetPrimary {
                name: (*target).into(),
            })?;
            match resp {
                Response::DisplayState(snap) => {
                    show_osd(&format!("Primary: {}", snap.primary_output), None);
                    println!("primary_output={}", snap.primary_output);
                    return Ok(0);
                }
                Response::Error { message } => {
                    return Err(anyhow!(message));
                }
                other => {
                    println!("{}", serde_json::to_string_pretty(&other)?);
                    return Ok(0);
                }
            }
        }
        ["display", "brightness", target, val] => {
            let clean = val.trim().trim_end_matches('%');
            let (brightness, delta_brightness) = if clean.starts_with('+') || clean.starts_with('-')
            {
                let d: i16 = clean
                    .parse()
                    .with_context(|| format!("invalid brightness delta: {val}"))?;
                (None, Some(d))
            } else {
                let p: u8 = clean
                    .parse()
                    .with_context(|| format!("invalid brightness percent: {val}"))?;
                (Some(p), None)
            };
            let resp = send_request(&Request::DisplaySetColor {
                name: (*target).into(),
                brightness,
                delta_brightness,
                temp_k: None,
            })?;
            match resp {
                Response::DisplayState(snap) => {
                    let matched = if target.eq_ignore_ascii_case("external")
                        || target.eq_ignore_ascii_case("ext")
                        || target.eq_ignore_ascii_case("secondary")
                    {
                        snap.outputs
                            .iter()
                            .find(|o| !(o.name.starts_with("eDP") || o.name.starts_with("LVDS")))
                    } else {
                        snap.outputs
                            .iter()
                            .find(|o| o.name.eq_ignore_ascii_case(target))
                    };
                    if let Some(o) = matched {
                        show_osd(&format!("{} Brightness", o.name), Some(o.brightness));
                        println!("{} brightness={}%, temp={}K", o.name, o.brightness, o.temp_k);
                    } else {
                        println!("{}", serde_json::to_string_pretty(&snap)?);
                    }
                    return Ok(0);
                }
                Response::Error { message } => {
                    show_osd("No External Display", None);
                    return Err(anyhow!(message));
                }
                other => {
                    println!("{}", serde_json::to_string_pretty(&other)?);
                    return Ok(0);
                }
            }
        }
        ["display", "warmth", target, val] => {
            let clean = val.trim().trim_end_matches(['k', 'K']);
            let temp_k: u32 = match clean.to_ascii_lowercase().as_str() {
                "off" | "reset" | "normal" => 6500,
                _ => clean
                    .parse()
                    .with_context(|| format!("invalid kelvin value: {val}"))?,
            };
            let resp = send_request(&Request::DisplaySetColor {
                name: (*target).into(),
                brightness: None,
                delta_brightness: None,
                temp_k: Some(temp_k),
            })?;
            match resp {
                Response::DisplayState(snap) => {
                    let matched = if target.eq_ignore_ascii_case("external")
                        || target.eq_ignore_ascii_case("ext")
                        || target.eq_ignore_ascii_case("secondary")
                    {
                        snap.outputs
                            .iter()
                            .find(|o| !(o.name.starts_with("eDP") || o.name.starts_with("LVDS")))
                    } else {
                        snap.outputs
                            .iter()
                            .find(|o| o.name.eq_ignore_ascii_case(target))
                    };
                    if let Some(o) = matched {
                        show_osd(&format!("{} {}K", o.name, o.temp_k), None);
                        println!("{} brightness={}%, temp={}K", o.name, o.brightness, o.temp_k);
                    } else {
                        println!("{}", serde_json::to_string_pretty(&snap)?);
                    }
                    return Ok(0);
                }
                Response::Error { message } => return Err(anyhow!(message)),
                other => {
                    println!("{}", serde_json::to_string_pretty(&other)?);
                    return Ok(0);
                }
            }
        }
        _ => {}
    }

    let (req, raw_laptop_json) = match slice.as_slice() {
        ["ping"] => (Request::Ping, false),
        ["config", "get"] => (Request::ConfigGet, false),
        ["niri", "status"] => (Request::NiriSnapshot, false),
        ["niri", "focus-ws", id] => (Request::NiriFocusWorkspace { id: id.parse()? }, false),
        ["niri", "focus-win", id] => (Request::NiriFocusWindow { id: id.parse()? }, false),
        ["niri", "close-win", id] => (Request::NiriCloseWindow { id: id.parse()? }, false),
        ["laptop", "status"] => (Request::LaptopStatus, true),
        ["laptop", "set-mode", m] => (Request::LaptopSetMode { mode: (*m).into() }, true),
        ["laptop", "set-fan", f] => (Request::LaptopSetFan { fan_mode: (*f).into() }, true),
        ["laptop", "set-kbd", b, r, g, bl] => (
            Request::LaptopSetKbd {
                brightness: b.parse()?,
                r: r.parse()?,
                g: g.parse()?,
                b: bl.parse()?,
            },
            true,
        ),
        ["laptop", "set-fn-lock", v] => (Request::LaptopSetFnLock { enabled: parse_bool(v) }, true),
        ["laptop", "set-charge", s, e] => (
            Request::LaptopSetCharge {
                start: s.parse()?,
                end: e.parse()?,
            },
            true,
        ),
        ["laptop", "set-rapl", pl1, pl2] => (
            Request::LaptopSetPowerLimit {
                pl1_w: pl1.parse()?,
                pl2_w: pl2.parse()?,
            },
            true,
        ),
        ["laptop", "set-rapl", pl1, pl2, tau] => (
            Request::LaptopSetPowerLimitEx {
                pl1_w: pl1.parse()?,
                pl2_w: pl2.parse()?,
                tau_s: Some(tau.parse()?),
                mode: None,
            },
            true,
        ),
        ["laptop", "rapl-mode", scope, pl1, pl2] => (
            Request::LaptopSetPowerLimitEx {
                pl1_w: pl1.parse()?,
                pl2_w: pl2.parse()?,
                tau_s: None,
                mode: Some((*scope).into()),
            },
            true,
        ),
        ["laptop", "rapl-mode", scope, pl1, pl2, tau] => (
            Request::LaptopSetPowerLimitEx {
                pl1_w: pl1.parse()?,
                pl2_w: pl2.parse()?,
                tau_s: Some(tau.parse()?),
                mode: Some((*scope).into()),
            },
            true,
        ),
        ["laptop", "set-brightness", p] => {
            (Request::LaptopSetBrightness { percent: p.parse()? }, true)
        }
        ["laptop", "set-webcam", v] => {
            (Request::LaptopSetWebcam { enabled: parse_bool(v) }, true)
        }
        ["audio", "status"] => (Request::AudioStatus, false),
        ["audio", "bypass", v] => (
            Request::AudioSetEasyEffectsBypass {
                bypassed: parse_bool(v),
            },
            false,
        ),
        ["audio", "preset", name] => (
            Request::AudioLoadEasyEffectsPreset {
                name: (*name).into(),
            },
            false,
        ),
        ["audio", "recognize"] => (Request::MusicRecognize, false),
        ["sys", "status"] => (Request::SysControlStatus, false),
        ["sys", "wifi-scan"] => (Request::WifiScan, false),
        ["sys", "wifi-connect", ssid] => (
            Request::WifiConnect {
                ssid: (*ssid).into(),
                password: None,
            },
            false,
        ),
        ["sys", "wifi-connect", ssid, pw] => (
            Request::WifiConnect {
                ssid: (*ssid).into(),
                password: Some((*pw).into()),
            },
            false,
        ),
        ["sys", "bt-scan", v] => (Request::BtScan { enabled: parse_bool(v) }, false),
        ["sys", "night-light", "off"] => (
            Request::NightLightSet {
                enabled: false,
                temp_k: 6500,
            },
            false,
        ),
        ["sys", "night-light", k] => (
            Request::NightLightSet {
                enabled: true,
                temp_k: k.parse().unwrap_or(4200),
            },
            false,
        ),
        ["sys", "caffeine", v] => (
            Request::CaffeineSet {
                enabled: parse_bool(v),
            },
            false,
        ),
        ["theme", "palette"] => (Request::ThemePalette, false),
        ["theme", "sync"] => (Request::ThemeSync, false),
        ["theme", "preset", preset] => {
            let cur_mode = match send_request(&Request::ConfigGet) {
                Ok(Response::Config(c)) => c.theme_mode,
                _ => "dark".into(),
            };
            (
                Request::ThemeSetPreset {
                    preset: (*preset).into(),
                    mode: cur_mode,
                    custom_colors: None,
                },
                false,
            )
        }
        ["theme", "preset", preset, mode] => (
            Request::ThemeSetPreset {
                preset: (*preset).into(),
                mode: (*mode).into(),
                custom_colors: None,
            },
            false,
        ),
        ["theme", "mode", mode] => {
            let cur_preset = match send_request(&Request::ConfigGet) {
                Ok(Response::Config(c)) => c.theme_preset,
                _ => "matugen".into(),
            };
            (
                Request::ThemeSetPreset {
                    preset: cur_preset,
                    mode: (*mode).into(),
                    custom_colors: None,
                },
                false,
            )
        }
        ["lyrics", artist, title] => (
            Request::LyricsFetch {
                artist: (*artist).into(),
                title: (*title).into(),
                album: String::new(),
                duration_secs: 0,
                force: false,
            },
            false,
        ),
        ["wallhaven", query] => (
            Request::WallhavenSearch {
                query: (*query).into(),
                sort: "toplist".into(),
                category: "all".into(),
                page: 1,
            },
            false,
        ),
        ["wallhaven", query, sort] => (
            Request::WallhavenSearch {
                query: (*query).into(),
                sort: (*sort).into(),
                category: "all".into(),
                page: 1,
            },
            false,
        ),
        ["launcher", "list"] => (Request::LauncherList, false),
        ["launcher", "launch", id] => (Request::LauncherLaunch { id: (*id).into() }, false),
        ["notify", summary] => (
            Request::NotifySend {
                app_name: "Wibu-Shell".into(),
                summary: (*summary).into(),
                body: String::new(),
                urgency: 1,
                expire_ms: 5000,
            },
            false,
        ),
        ["notify", summary, body] => (
            Request::NotifySend {
                app_name: "Wibu-Shell".into(),
                summary: (*summary).into(),
                body: (*body).into(),
                urgency: 1,
                expire_ms: 5000,
            },
            false,
        ),
        ["notify", app, summary, body] => (
            Request::NotifySend {
                app_name: (*app).into(),
                summary: (*summary).into(),
                body: (*body).into(),
                urgency: 1,
                expire_ms: 5000,
            },
            false,
        ),
        ["notify-list"] => (Request::NotifyList, false),
        ["notify-clear"] => (Request::NotifyClear, false),
        ["dnd", v] => (Request::NotifySetDnd { enabled: parse_bool(v) }, false),
        ["polkit-demo"] => (Request::PolkitDemo, false),
        ["polkit-cancel"] => (
            Request::PolkitCancel {
                cookie: "demo-cookie".into(),
            },
            false,
        ),
        ["clip", "list"] => (Request::ClipList, false),
        ["clip", "clear"] => (Request::ClipClearUnpinned, false),
        ["tray", "list"] => (Request::TrayList, false),
        ["tray", "pin", id] => (Request::TrayTogglePin { id: (*id).into() }, false),
        ["privacy", "status"] => (Request::PrivacyStatus, false),
        ["updates", "status"] => (Request::UpdatesStatus, false),
        ["updates", "refresh"] => (Request::UpdatesRefresh, false),
        ["mode", "status"] => (Request::SmartModeStatus, false),
        ["mode", "game", v] => (
            Request::SmartModeSet {
                cinema: None,
                game: Some(parse_bool(v)),
                hud: None,
            },
            false,
        ),
        ["mode", "cinema", v] => (
            Request::SmartModeSet {
                cinema: Some(parse_bool(v)),
                game: None,
                hud: None,
            },
            false,
        ),
        ["mode", "hud", v] => (
            Request::SmartModeSet {
                cinema: None,
                game: None,
                hud: Some(parse_bool(v)),
            },
            false,
        ),
        ["ui", "pocket" | "pocketphone" | "wibuphone"] => (
            Request::UiShow {
                panel: "pocket".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "pocket" | "pocketphone" | "wibuphone", sub] => (
            Request::UiShow {
                panel: "pocket".into(),
                title: Some((*sub).into()),
                value: None,
            },
            false,
        ),
        ["ui", "clipboard"] => (
            Request::UiShow {
                panel: "clipboard".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "wallpapers"] => (
            Request::UiShow {
                panel: "wallpapers".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "wallpapers", tab] => (
            Request::UiShow {
                panel: "wallpapers".into(),
                title: Some((*tab).into()),
                value: None,
            },
            false,
        ),
        ["ui", "lyrics"] => (
            Request::UiShow {
                panel: "lyrics".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "lyrics", mode] => (
            Request::UiShow {
                panel: "lyrics".into(),
                title: Some((*mode).into()),
                value: None,
            },
            false,
        ),
        ["ui", "settings"] => (
            Request::UiShow {
                panel: "settings".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "desktop"] => (
            Request::UiShow {
                panel: "desktop".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "desktop", mode] => (
            Request::UiShow {
                panel: "desktop".into(),
                title: Some((*mode).into()),
                value: None,
            },
            false,
        ),
        ["ui", "desktop-edit"] => (
            Request::UiShow {
                panel: "desktop".into(),
                title: Some("edit".into()),
                value: None,
            },
            false,
        ),
        ["ui", "keybinds" | "cheatsheet"] => (
            Request::UiShow {
                panel: "keybinds".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "keybinds" | "cheatsheet", mode] => (
            Request::UiShow {
                panel: "keybinds".into(),
                title: Some((*mode).into()),
                value: None,
            },
            false,
        ),
        ["ui", "emoji" | "kaomoji"] => (
            Request::UiShow {
                panel: "emoji".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "settings", tab] => (
            Request::UiShow {
                panel: "settings".into(),
                title: Some((*tab).into()),
                value: None,
            },
            false,
        ),
        ["ui", "eqpad" | "eq-pad"] => (
            Request::UiShow {
                panel: "eqpad".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "switcher" | "alt-tab"] => (
            Request::UiShow {
                panel: "switcher".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "switcher" | "alt-tab", sub] => (
            Request::UiShow {
                panel: "switcher".into(),
                title: Some((*sub).into()),
                value: None,
            },
            false,
        ),
        ["ui", "monitor" | "sysmon" | "task-manager"] => (
            Request::UiShow {
                panel: "monitor".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "picker" | "color-picker"] => (
            Request::UiShow {
                panel: "picker".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "welcome" | "tour" | "onboarding"] => (
            Request::UiShow {
                panel: "welcome".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["niri", "outputs"] => (Request::NiriOutputs, false),
        ["niri", "switch-layout"] => (
            Request::NiriSwitchLayout {
                next: true,
                index: None,
            },
            false,
        ),
        ["sysmon"] => (Request::SysMonitorStatus, false),
        ["ui", "transition"] => (
            Request::UiShow {
                panel: "transition".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "transition", style] => (
            Request::UiShow {
                panel: "transition".into(),
                title: Some((*style).into()),
                value: None,
            },
            false,
        ),
        ["ui", "dock-files"] => (
            Request::UiShow {
                panel: "dock-files".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "dock-shelf"] => (
            Request::UiShow {
                panel: "dock-shelf".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "hud"] => (
            Request::UiShow {
                panel: "hud".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "hud", mode] => (
            Request::UiShow {
                panel: "hud".into(),
                title: Some((*mode).into()),
                value: None,
            },
            false,
        ),
        ["ui", "launcher"] => (
            Request::UiShow { panel: "launcher".into(), title: None, value: None },
            false,
        ),
        ["ui", "screenshot"] => (
            Request::UiShow { panel: "screenshot".into(), title: None, value: None },
            false,
        ),
        ["ui", "panel"] => (
            Request::UiShow { panel: "control".into(), title: None, value: None },
            false,
        ),
        ["ui", "panel", tab] => (
            Request::UiShow {
                panel: "control".into(),
                title: Some((*tab).into()),
                value: None,
            },
            false,
        ),
        ["ui", "phone"] => (
            Request::UiShow { panel: "phone".into(), title: None, value: None },
            false,
        ),
        ["ui", "mc"] => (
            Request::UiShow { panel: "mc".into(), title: None, value: None },
            false,
        ),
        ["ui", "dock"] => (
            Request::UiShow { panel: "dock".into(), title: None, value: None },
            false,
        ),
        ["ui", "dock-clipboard"] => (
            Request::UiShow {
                panel: "dock-clipboard".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "dock-timer"] => (
            Request::UiShow {
                panel: "dock-timer".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "bar"] => (
            Request::UiShow { panel: "bar".into(), title: None, value: None },
            false,
        ),
        ["ui", "bar-media", sub] => (
            Request::UiShow {
                panel: "bar-media".into(),
                title: Some((*sub).into()),
                value: None,
            },
            false,
        ),
        ["ui", p @ ("bar-media" | "bar-weather" | "bar-calendar" | "bar-battery" | "bar-resources" | "bar-notifications" | "bar-workspaces" | "bar-tray" | "bar-privacy" | "bar-updates")] => (
            Request::UiShow { panel: (*p).into(), title: None, value: None },
            false,
        ),
        ["ui", "powermenu"] => (
            Request::UiShow { panel: "powermenu".into(), title: None, value: None },
            false,
        ),
        ["ui", "wheel" | "radial" | "quickwheel"] => (
            Request::UiShow { panel: "wheel".into(), title: None, value: None },
            false,
        ),
        ["ui", "wheel" | "radial" | "quickwheel", sub] => (
            Request::UiShow {
                panel: "wheel".into(),
                title: Some((*sub).into()),
                value: None,
            },
            false,
        ),
        ["ui", "theme-wheel" | "themes-wheel" | "themewheel"] => (
            Request::UiShow { panel: "theme-wheel".into(), title: None, value: None },
            false,
        ),
        ["ui", "scene-wheel" | "scenes-wheel" | "scenewheel"] => (
            Request::UiShow { panel: "scene-wheel".into(), title: None, value: None },
            false,
        ),
        ["ui", "wall-strip" | "wall-stage" | "wallstage" | "wallstrip"] => (
            Request::UiShow { panel: "wall-strip".into(), title: None, value: None },
            false,
        ),
        ["ui", "display" | "displays" | "monitors" | "display-studio"] => (
            Request::UiShow { panel: "display".into(), title: None, value: None },
            false,
        ),
        ["display"] => (
            Request::UiShow { panel: "display".into(), title: None, value: None },
            false,
        ),
        ["display", "status"] => (Request::DisplayState, false),
        ["ui", "wall-cine", name] => (
            Request::UiShow {
                panel: "wall-cine".into(),
                title: Some((*name).into()),
                value: None,
            },
            false,
        ),
        ["ui", "stash" | "scratchpad"] => (
            Request::UiShow { panel: "stash".into(), title: None, value: None },
            false,
        ),
        ["ui", "osd", title] => (
            Request::UiShow {
                panel: "osd".into(),
                title: Some((*title).into()),
                value: None,
            },
            false,
        ),
        ["ui", "osd", title, val] => (
            Request::UiShow {
                panel: "osd".into(),
                title: Some((*title).into()),
                value: Some(val.parse()?),
            },
            false,
        ),
        ["ui", "close"] => (Request::UiClose { panel: None }, false),
        ["ui", "close", panel] => (
            Request::UiClose {
                panel: Some((*panel).into()),
            },
            false,
        ),
        _ => return Ok(usage()),
    };

    match send_request(&req)? {
        Response::LaptopStatus(st) if raw_laptop_json => {
            println!("{}", serde_json::to_string(&st)?);
            Ok(0)
        }
        Response::Error { message } => {
            if raw_laptop_json {
                println!("{}", serde_json::json!({ "error": message }));
                Ok(1)
            } else {
                Err(anyhow!(message))
            }
        }
        other => {
            println!("{}", serde_json::to_string_pretty(&other)?);
            Ok(0)
        }
    }
}

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("{err:#}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_ppm_hex;

    #[test]
    fn parses_ppm_rgb_pixel_hex() {
        let mut raw = b"P6\n# grim\n1 1\n255\n".to_vec();
        raw.extend_from_slice(&[0x80, 0xD5, 0xD3]);
        assert_eq!(parse_ppm_hex(&raw).as_deref(), Some("#80D5D3"));
    }
}
