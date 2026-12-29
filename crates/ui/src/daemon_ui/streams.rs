use super::*;

/// Watches matugen wallpaper palette AND `config.toml` so changing wallpaper or theme preset/mode
/// (from GUI or `wibu-ctl theme ...`) hot-reloads EVERY open surface instantly.
pub(super) fn theme_watch_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        8,
        |mut tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let cache = std::env::var_os("XDG_CACHE_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| home.join(".cache"));
            let cfg_dir = std::env::var_os("XDG_CONFIG_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            let colors_path = cache.join("wibu-shell/matugen/colors.json");
            let config_path = cfg_dir.join("wibu-shell/config.toml");
            let sample = || {
                (
                    std::fs::metadata(&colors_path).ok().and_then(|m| m.modified().ok()),
                    std::fs::metadata(&config_path).ok().and_then(|m| m.modified().ok()),
                )
            };
            let mut last = sample();
            loop {
                tokio::time::sleep(Duration::from_millis(1000)).await;
                let now = sample();
                if now != last {
                    last = now;
                    if tx.send(DaemonMsg::ThemeChanged).await.is_err() {
                        break;
                    }
                }
            }
        },
    )
}

pub(super) fn mc_ws_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        64,
        |tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            let (sync_tx, mut rx) = tokio::sync::mpsc::channel::<StreamEvent>(128);
            std::thread::spawn(move || {
                run_stream(move |ev| sync_tx.blocking_send(ev).is_ok());
            });
            let mut tx = tx;
            while let Some(ev) = rx.recv().await {
                if tx.send(DaemonMsg::McStream(ev)).await.is_err() {
                    break;
                }
            }
        },
    )
}

pub(super) fn find_niri_socket() -> Option<String> {
    if let Ok(s) = std::env::var("NIRI_SOCKET")
        && !s.is_empty()
        && std::path::Path::new(&s).exists()
    {
        return Some(s);
    }
    let runtime = std::env::var("XDG_RUNTIME_DIR").ok()?;
    let entries = std::fs::read_dir(runtime).ok()?;
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("niri.") && name.ends_with(".sock") {
            let mtime = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime >= *t) {
                best = Some((mtime, e.path().to_string_lossy().to_string()));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Real-time push stream straight from Niri's IPC EventStream (coalesced 18ms so wibud's snapshot
/// is 100% up-to-date on bursts like WorkspaceActivated + WindowFocusChanged + UrgencyChanged).
pub(super) fn niri_event_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        32,
        |mut tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            loop {
                let Some(path) = find_niri_socket() else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                };
                let Ok(stream) = tokio::net::UnixStream::connect(&path).await else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                };
                let (rx_half, mut tx_half) = stream.into_split();
                if tx_half.write_all(b"\"EventStream\"\n").await.is_err()
                    || tx_half.flush().await.is_err()
                {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                }
                let mut reader = BufReader::new(rx_half);
                let mut line = String::new();
                while let Ok(n) = reader.read_line(&mut line).await {
                    if n == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.starts_with("{\"Workspace") || trimmed.starts_with("{\"Window") {
                        // Brief yield lets wibud finish applying this event before we RPC NiriSnapshot.
                        tokio::time::sleep(Duration::from_millis(18)).await;
                        let _ = tx.send(DaemonMsg::NiriEvent).await;
                    }
                    line.clear();
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        },
    )
}

pub(super) fn daemon_event_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        32,
        |mut tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            let sock = wibu_proto::events_socket_path();
            loop {
                let Ok(stream) = tokio::net::UnixStream::connect(&sock).await else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                };
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                while let Ok(n) = reader.read_line(&mut line).await {
                    if n == 0 {
                        break;
                    }
                    let topic = line.trim();
                    if !topic.is_empty() && tx.send(DaemonMsg::DaemonEvent(topic.to_string())).await.is_err() {
                        return;
                    }
                    line.clear();
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        },
    )
}

pub(super) fn ui_ipc_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        64,
        |tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            let sock = ui_socket_path();
            if let Some(parent) = sock.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::remove_file(&sock);
            let Ok(listener) = UnixListener::bind(&sock) else {
                return;
            };
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let mut tx_client = tx.clone();
                tokio::spawn(async move {
                    let (rx_half, mut tx_half) = stream.into_split();
                    let mut reader = BufReader::new(rx_half);
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.is_ok()
                        && let Ok(req) = serde_json::from_str::<Request>(line.trim())
                    {
                        let _ = tx_client.send(DaemonMsg::IpcRequest(req)).await;
                        if let Ok(ok_json) = serde_json::to_string(&Response::Ok {
                            message: "ok".into(),
                        }) {
                            let _ = tx_half.write_all(ok_json.as_bytes()).await;
                            let _ = tx_half.write_all(b"\n").await;
                            let _ = tx_half.flush().await;
                        }
                    }
                });
            }
        },
    )
}

pub fn run_serve() -> Result<(), iced_layershell::Error> {
    let sock = ui_socket_path();
    if std::os::unix::net::UnixStream::connect(&sock).is_ok() {
        eprintln!("wibu-ui: resident UI service already running at {}", sock.display());
        return Ok(());
    }
    iced_layershell::disable_clipboard();
    daemon(
        WibuUiDaemon::new,
        WibuUiDaemon::namespace,
        WibuUiDaemon::update,
        WibuUiDaemon::view,
    )
    .style(|_app, _theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .subscription(WibuUiDaemon::subscription)
    .settings(Settings {
        id: Some("wibu-ui".into()),
        layer_settings: LayerShellSettings {
            start_mode: StartMode::Background,
            ..Default::default()
        },
        default_font: iced::Font {
            family: iced::font::Family::Name("Google Sans Flex"),
            weight: iced::font::Weight::Bold,
            ..Default::default()
        },
        antialiasing: true,
        ..Default::default()
    })
    .run()
}
