use anyhow::{Context, Result, anyhow};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use wibu_proto::{Request, Response, daemon_socket_path};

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
    let resp: Response = serde_json::from_str(reply.trim())?;
    Ok(resp)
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

fn run_screenshot(annotate: bool) -> Result<i32> {
    let slurp = Command::new("slurp").output().context("running slurp")?;
    if !slurp.status.success() {
        return Ok(0); // user cancelled selection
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
    if annotate {
        let _ = Command::new("satty")
            .args(["-f", &path.to_string_lossy()])
            .spawn()
            .or_else(|_| Command::new("swappy").args(["-f", &path.to_string_lossy()]).spawn());
    }
    println!("{}", path.display());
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
           niri status | focus-ws <id> | focus-win <id>\n\
           laptop status | set-mode <mode> | set-fan <fan> | set-kbd <b r g bl> |\n\
                  set-fn-lock <bool> | set-charge <start> <end> | set-brightness <pct>\n\
           theme palette | sync\n\
           launcher list | launch <id>\n\
           notify <summary> [body] | notify-list | notify-clear | dnd <on|off>\n\
           polkit-demo | screenshot [--annotate] | pick-color | record | lock | wallpaper\n\
           ui panel | phone | mc | dock | dock-clipboard | dock-timer | bar | powermenu | osd <title> [value] | close"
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
        ["screenshot"] => return run_screenshot(false),
        ["screenshot", "--annotate"] => return run_screenshot(true),
        ["pick-color"] => return run_pick_color(),
        ["record"] => return run_record_toggle(),
        ["lock"] => {
            let _ = Command::new("wibu-lock").spawn().or_else(|_| {
                Command::new("qs")
                    .args(["-c", "sekaipop", "ipc", "call", "lock", "lock"])
                    .spawn()
            });
            return Ok(0);
        }
        ["wallpaper"] => {
            let _ = Command::new("skwd-wall-v2").spawn().or_else(|_| {
                Command::new("qs")
                    .args(["-c", "sekaipop", "ipc", "call", "wallpaperpicker", "toggle"])
                    .spawn()
            });
            return Ok(0);
        }
        _ => {}
    }

    let (req, raw_laptop_json) = match slice.as_slice() {
        ["ping"] => (Request::Ping, false),
        ["niri", "status"] => (Request::NiriSnapshot, false),
        ["niri", "focus-ws", id] => (Request::NiriFocusWorkspace { id: id.parse()? }, false),
        ["niri", "focus-win", id] => (Request::NiriFocusWindow { id: id.parse()? }, false),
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
        ["laptop", "set-brightness", p] => {
            (Request::LaptopSetBrightness { percent: p.parse()? }, true)
        }
        ["theme", "palette"] => (Request::ThemePalette, false),
        ["theme", "sync"] => (Request::ThemeSync, false),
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
        ["ui", "panel"] => (
            Request::UiShow { panel: "control".into(), title: None, value: None },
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
        ["ui", p @ ("bar-media" | "bar-weather" | "bar-calendar" | "bar-battery" | "bar-resources" | "bar-notifications")] => (
            Request::UiShow { panel: (*p).into(), title: None, value: None },
            false,
        ),
        ["ui", "powermenu"] => (
            Request::UiShow { panel: "powermenu".into(), title: None, value: None },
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
