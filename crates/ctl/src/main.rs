use anyhow::{Context, Result, anyhow};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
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

fn parse_bool(s: &str) -> bool {
    matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes")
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
           ui panel | phone | mc | osd <title> [value] | close"
    );
    2
}

fn run() -> Result<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Ok(usage());
    }

    let (req, raw_laptop_json) = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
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
        ["ui", "panel"] => (
            Request::UiShow {
                panel: "control".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "phone"] => (
            Request::UiShow {
                panel: "phone".into(),
                title: None,
                value: None,
            },
            false,
        ),
        ["ui", "mc"] => (
            Request::UiShow {
                panel: "mc".into(),
                title: None,
                value: None,
            },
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
