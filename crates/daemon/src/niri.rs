use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::RwLock;
use tokio::time::{Duration, sleep};
use wibu_proto::{NiriSnapshot, NiriWindowInfo, NiriWorkspaceInfo};

fn detect_niri_socket() -> Option<PathBuf> {
    if let Some(env_sock) = std::env::var_os("NIRI_SOCKET") {
        let p = PathBuf::from(env_sock);
        if p.exists() {
            return Some(p);
        }
    }
    let rt = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let rd = std::fs::read_dir(rt).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with("niri.") && name.ends_with(".sock") {
            let p = ent.path();
            let mtime = ent
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime >= *t) {
                best = Some((mtime, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub async fn run_event_loop(state: Arc<RwLock<NiriSnapshot>>) {
    loop {
        let Some(sock) = detect_niri_socket() else {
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
    let sock = detect_niri_socket().ok_or_else(|| "NIRI_SOCKET not found".to_string())?;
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
        if focused {
            for win in &mut snap.windows {
                if win.workspace_id == Some(id) {
                    win.is_urgent = false;
                }
            }
        }
        update_focused_output(snap);
    } else if let Some(obj) = msg.get("WorkspaceUrgencyChanged") {
        if let Some(id) = obj.get("id").and_then(|v| v.as_u64())
            && let Some(urgent) = obj.get("urgent").and_then(|v| v.as_bool())
            && !urgent
        {
            for win in &mut snap.windows {
                if win.workspace_id == Some(id) {
                    win.is_urgent = false;
                }
            }
        }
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
            let foc = id == Some(w.id);
            w.is_focused = foc;
            if foc {
                w.is_urgent = false;
            }
        }
    } else if let Some(obj) = msg.get("WindowUrgencyChanged") {
        if let Some(id) = obj.get("id").and_then(|v| v.as_u64())
            && let Some(urgent) = obj.get("urgent").and_then(|v| v.as_bool())
            && let Some(w) = snap.windows.iter_mut().find(|w| w.id == id)
        {
            w.is_urgent = urgent;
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

fn is_standard_fullscreen_size(w: i64, h: i64) -> bool {
    // Tiled windows under Wibu-Shell lose >= 52px (top bar) + 32px (gaps) = ~84px of height,
    // so matching exact standard monitor heights avoids false positives on 1440p/4K tiled windows
    // (e.g. 1352px on 1440p or 2072px on 4K) while accurately matching 720p..4K fullscreen.
    const STD_HEIGHTS: &[i64] = &[720, 768, 800, 900, 1080, 1200, 1440, 1600, 1800, 2160];
    w >= 1280 && w * 3 >= h * 4 && STD_HEIGHTS.iter().any(|&sh| (h - sh).abs() <= 2)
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
            Some(is_standard_fullscreen_size(w, h))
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

        let urg_evt = serde_json::json!({
            "WindowUrgencyChanged": { "id": 42, "urgent": true }
        });
        apply_event(&mut snap, &urg_evt);
        assert!(snap.windows[0].is_urgent);

        let foc_evt = serde_json::json!({
            "WindowFocusChanged": { "id": 42 }
        });
        apply_event(&mut snap, &foc_evt);
        assert!(!snap.windows[0].is_urgent);

        // Fullscreen check must accept standard monitor sizes and reject tiled 1440p/4K sizes
        assert!(is_standard_fullscreen_size(1920, 1080));
        assert!(is_standard_fullscreen_size(2560, 1440));
        assert!(is_standard_fullscreen_size(1366, 768));
        assert!(!is_standard_fullscreen_size(1888, 992));
        assert!(!is_standard_fullscreen_size(2528, 1352));
        assert!(!is_standard_fullscreen_size(3808, 2072));
    }
}
