use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::RwLock;
use tokio::time::{Duration, sleep};
use wibu_proto::{NiriSnapshot, NiriWindowInfo, NiriWorkspaceInfo};

pub async fn run_event_loop(state: Arc<RwLock<NiriSnapshot>>) {
    loop {
        let Some(sock) = std::env::var_os("NIRI_SOCKET") else {
            {
                let mut s = state.write().await;
                s.connected = false;
            }
            sleep(Duration::from_secs(2)).await;
            continue;
        };

        match UnixStream::connect(&sock).await {
            Ok(stream) => {
                let (reader, mut writer) = stream.into_split();
                if writer.write_all(b"\"EventStream\"\n").await.is_err() {
                    sleep(Duration::from_secs(1)).await;
                    continue;
                }
                {
                    let mut s = state.write().await;
                    s.connected = true;
                }
                let mut lines = BufReader::new(reader).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                        let mut s = state.write().await;
                        apply_event(&mut s, &val);
                    }
                }
                let mut s = state.write().await;
                s.connected = false;
            }
            Err(_) => {
                let mut s = state.write().await;
                s.connected = false;
            }
        }
        sleep(Duration::from_secs(1)).await;
    }
}

pub async fn send_action(action: Value) -> Result<(), String> {
    let sock = std::env::var_os("NIRI_SOCKET").ok_or_else(|| "NIRI_SOCKET not set".to_string())?;
    let mut stream = UnixStream::connect(&sock)
        .await
        .map_err(|e| format!("connect NIRI_SOCKET: {e}"))?;
    let payload = serde_json::json!({ "Action": action });
    let mut line = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .await
        .map_err(|e| format!("write NIRI_SOCKET: {e}"))?;
    let mut buf = String::new();
    let mut reader = BufReader::new(stream);
    let _ = reader.read_line(&mut buf).await;
    if buf.contains("\"Err\"") {
        return Err(buf.trim().to_string());
    }
    Ok(())
}

pub fn apply_event(snap: &mut NiriSnapshot, msg: &Value) {
    if let Some(obj) = msg.get("WorkspacesChanged") {
        if let Some(list) = obj.get("workspaces").and_then(|v| v.as_array()) {
            snap.workspaces = list.iter().filter_map(parse_workspace).collect();
            snap.workspaces.sort_by_key(|w| (w.output.clone(), w.idx));
            update_focused_output(snap);
        }
    } else if let Some(obj) = msg.get("WorkspaceActivated") {
        let id = obj.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
        let focused = obj.get("focused").and_then(|v| v.as_bool()).unwrap_or(false);
        let target_out = snap
            .workspaces
            .iter()
            .find(|w| w.id == id)
            .and_then(|w| w.output.clone());
        for w in &mut snap.workspaces {
            if w.output == target_out {
                w.is_active = w.id == id;
            }
            if focused {
                w.is_focused = w.id == id;
            }
        }
        update_focused_output(snap);
    } else if let Some(obj) = msg.get("WindowsChanged") {
        if let Some(list) = obj.get("windows").and_then(|v| v.as_array()) {
            snap.windows = list.iter().filter_map(parse_window).collect();
        }
    } else if let Some(obj) = msg.get("WindowOpenedOrChanged") {
        if let Some(win) = obj.get("window").and_then(parse_window) {
            if win.is_focused {
                for w in &mut snap.windows {
                    w.is_focused = false;
                }
            }
            if let Some(slot) = snap.windows.iter_mut().find(|w| w.id == win.id) {
                *slot = win;
            } else {
                snap.windows.push(win);
            }
        }
    } else if let Some(obj) = msg.get("WindowClosed") {
        if let Some(id) = obj.get("id").and_then(|v| v.as_u64()) {
            snap.windows.retain(|w| w.id != id);
        }
    } else if let Some(obj) = msg.get("WindowFocusChanged") {
        let id = obj.get("id").and_then(|v| v.as_u64());
        for w in &mut snap.windows {
            w.is_focused = id == Some(w.id);
        }
    } else if let Some(obj) = msg.get("OverviewOpenedOrClosed")
        && let Some(open) = obj.get("is_open").and_then(|v| v.as_bool())
    {
        snap.overview_open = open;
    }
}

fn update_focused_output(snap: &mut NiriSnapshot) {
    snap.focused_output = snap
        .workspaces
        .iter()
        .find(|w| w.is_focused)
        .or_else(|| snap.workspaces.iter().find(|w| w.is_active))
        .and_then(|w| w.output.clone());
}

fn parse_workspace(v: &Value) -> Option<NiriWorkspaceInfo> {
    Some(NiriWorkspaceInfo {
        id: v.get("id")?.as_u64()?,
        idx: v.get("idx").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
        name: v.get("name").and_then(|x| x.as_str()).map(String::from),
        output: v.get("output").and_then(|x| x.as_str()).map(String::from),
        is_active: v.get("is_active").and_then(|x| x.as_bool()).unwrap_or(false),
        is_focused: v.get("is_focused").and_then(|x| x.as_bool()).unwrap_or(false),
    })
}

fn parse_window(v: &Value) -> Option<NiriWindowInfo> {
    let win_sz = v
        .get("layout")
        .and_then(|l| l.get("window_size"))
        .and_then(|a| a.as_array());
    let is_fullscreen = win_sz
        .and_then(|arr| {
            let w = arr.first()?.as_i64()?;
            let h = arr.get(1)?.as_i64()?;
            // Standard 1080p/1440p/4K fullscreen fills the full vertical height (tiled windows leave >=48px for top bar + gaps).
            Some(w >= 1280 && (h >= 1070 || h == 720 || h == 1440 || h == 2160))
        })
        .unwrap_or(false);

    Some(NiriWindowInfo {
        id: v.get("id")?.as_u64()?,
        title: v.get("title").and_then(|x| x.as_str()).map(String::from),
        app_id: v.get("app_id").and_then(|x| x.as_str()).map(String::from),
        workspace_id: v.get("workspace_id").and_then(|x| x.as_u64()),
        is_focused: v.get("is_focused").and_then(|x| x.as_bool()).unwrap_or(false),
        is_floating: v.get("is_floating").and_then(|x| x.as_bool()).unwrap_or(false),
        is_urgent: v.get("is_urgent").and_then(|x| x.as_bool()).unwrap_or(false),
        is_fullscreen,
        pid: v.get("pid").and_then(|x| x.as_u64()).map(|p| p as u32),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_workspaces_and_windows() {
        let mut snap = NiriSnapshot::default();
        let ws_evt = serde_json::json!({
            "WorkspacesChanged": {
                "workspaces": [
                    { "id": 10, "idx": 2, "output": "eDP-1", "is_active": false, "is_focused": false },
                    { "id": 9, "idx": 1, "output": "eDP-1", "is_active": true, "is_focused": true }
                ]
            }
        });
        apply_event(&mut snap, &ws_evt);
        assert_eq!(snap.workspaces.len(), 2);
        assert_eq!(snap.workspaces[0].idx, 1);
        assert_eq!(snap.focused_output.as_deref(), Some("eDP-1"));

        let win_evt = serde_json::json!({
            "WindowsChanged": {
                "windows": [{ "id": 42, "title": "Alacritty", "app_id": "Alacritty", "workspace_id": 9, "is_focused": true }]
            }
        });
        apply_event(&mut snap, &win_evt);
        assert_eq!(snap.windows.len(), 1);
        assert_eq!(snap.windows[0].app_id.as_deref(), Some("Alacritty"));
    }
}
