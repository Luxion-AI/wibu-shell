//! Lightweight local Unix-socket broadcast bus for instant `wibud` → `wibu-ui` invalidations.
//!
//! Emits compact topic tokens (`"theme"`, `"config"`, `"notify"`, `"tray"`, `"privacy"`,
//! `"updates"`, `"display"`, `"power"`, `"media"`, `"modes"`) so `wibu-ui` refreshes on demand
//! rather than hammering polling timers while idle.

use std::sync::OnceLock;
use tokio::io::AsyncWriteExt;
use tokio::net::UnixListener;
use tokio::sync::broadcast;
use wibu_proto::events_socket_path;

static EVENTS_TX: OnceLock<broadcast::Sender<String>> = OnceLock::new();

pub fn init() {
    let _ = EVENTS_TX.get_or_init(|| {
        let (tx, _) = broadcast::channel::<String>(64);
        tx
    });
}

pub fn emit(topic: &str) {
    if let Some(tx) = EVENTS_TX.get() {
        let _ = tx.send(topic.to_string());
    }
}

pub async fn run_events_server() {
    init();
    let Some(tx) = EVENTS_TX.get().cloned() else {
        return;
    };
    let sock = events_socket_path();
    if let Some(parent) = sock.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(&sock);
    let Ok(listener) = UnixListener::bind(&sock) else {
        eprintln!("wibud: failed binding events socket at {}", sock.display());
        return;
    };
    loop {
        let Ok((mut stream, _)) = listener.accept().await else {
            continue;
        };
        let mut rx = tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(topic) => {
                        let mut line = topic;
                        line.push('\n');
                        if stream.write_all(line.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }
}
