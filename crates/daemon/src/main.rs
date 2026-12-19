mod apps;
mod hardware;
mod niri;
mod theming;

use anyhow::Result;
use serde_json::json;
use std::sync::Arc;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::RwLock;
use wibu_proto::{NiriSnapshot, Request, Response, daemon_socket_path, ui_socket_path};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let sock_path = daemon_socket_path();
    if std::os::unix::net::UnixStream::connect(&sock_path).is_ok() {
        eprintln!("wibud: already running at {}", sock_path.display());
        return Ok(());
    }
    let _ = std::fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path)?;

    let started = Instant::now();
    let niri_state = Arc::new(RwLock::new(NiriSnapshot::default()));
    tokio::spawn(niri::run_event_loop(niri_state.clone()));

    loop {
        let (stream, _) = listener.accept().await?;
        let st = niri_state.clone();
        tokio::spawn(async move {
            let _ = handle_client(stream, st, started).await;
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

async fn dispatch(req: Request, niri_state: &Arc<RwLock<NiriSnapshot>>, started: Instant) -> Response {
    match req {
        Request::Ping => Response::Pong {
            version: env!("CARGO_PKG_VERSION").into(),
            uptime_secs: started.elapsed().as_secs(),
        },
        Request::NiriSnapshot => Response::NiriSnapshot(niri_state.read().await.clone()),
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
        req @ (Request::UiShow { .. } | Request::UiClose { .. }) => forward_to_ui(&req).await,
    }
}

async fn handle_client(
    stream: UnixStream,
    niri_state: Arc<RwLock<NiriSnapshot>>,
    started: Instant,
) -> Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Request>(trimmed) {
            Ok(req) => dispatch(req, &niri_state, started).await,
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
