use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::RwLock;
use tokio::time::{Duration, sleep};
use wibu_proto::{
    DisplayOutputSpec, NiriOutputInfo, NiriOutputMode, NiriSnapshot, NiriWindowInfo,
    NiriWorkspaceInfo,
};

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
    } else if let Some(obj) = msg.get("KeyboardLayoutsChanged")
        && let Some(kl) = obj.get("keyboard_layouts")
    {
        if let Some(names) = kl.get("names").and_then(|v| v.as_array()) {
            snap.keyboard_layouts = names
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
        }
        if let Some(idx) = kl.get("current_idx").and_then(|v| v.as_u64()) {
            snap.current_layout_idx = idx as usize;
        }
    } else if let Some(obj) = msg.get("KeyboardLayoutSwitched")
        && let Some(idx) = obj.get("idx").and_then(|v| v.as_u64())
    {
        snap.current_layout_idx = idx as usize;
    }
}

pub async fn switch_layout(next: bool, index: Option<usize>) -> Result<(), String> {
    let layout = if let Some(i) = index {
        serde_json::json!({ "Index": i })
    } else if next {
        serde_json::json!("Next")
    } else {
        serde_json::json!("Prev")
    };
    send_action(serde_json::json!({ "SwitchLayout": { "layout": layout } })).await
}

pub fn parse_outputs_json(raw: &str) -> Result<Vec<NiriOutputInfo>, String> {
    let map: serde_json::Map<String, Value> =
        serde_json::from_str(raw).map_err(|e| format!("parse outputs json: {e}"))?;
    let mut out = Vec::new();
    for (key, v) in map {
        let name = v
            .get("name")
            .and_then(|s| s.as_str())
            .unwrap_or(&key)
            .to_string();
        let make = v
            .get("make")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string();
        let model = v
            .get("model")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string();
        let modes: Vec<NiriOutputMode> = v
            .get("modes")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| {
                        Some(NiriOutputMode {
                            width: m.get("width")?.as_u64()? as u32,
                            height: m.get("height")?.as_u64()? as u32,
                            refresh_mhz: m.get("refresh_rate")?.as_u64()? as u32,
                            is_preferred: m
                                .get("is_preferred")
                                .and_then(|b| b.as_bool())
                                .unwrap_or(false),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let current_mode = v
            .get("current_mode")
            .and_then(|m| m.as_u64())
            .map(|m| m as usize);
        let vrr_supported = v
            .get("vrr_supported")
            .and_then(|b| b.as_bool())
            .unwrap_or(false);
        let vrr_enabled = v
            .get("vrr_enabled")
            .and_then(|b| b.as_bool())
            .unwrap_or(false);
        let logical = v.get("logical").filter(|l| l.is_object());
        let enabled = logical.is_some();
        let scale = logical
            .and_then(|l| l.get("scale"))
            .and_then(|s| s.as_f64())
            .unwrap_or(1.0);
        let x = logical
            .and_then(|l| l.get("x"))
            .and_then(|s| s.as_i64())
            .unwrap_or(0) as i32;
        let y = logical
            .and_then(|l| l.get("y"))
            .and_then(|s| s.as_i64())
            .unwrap_or(0) as i32;
        let logical_w = logical
            .and_then(|l| l.get("width"))
            .and_then(|s| s.as_u64())
            .unwrap_or(0) as u32;
        let logical_h = logical
            .and_then(|l| l.get("height"))
            .and_then(|s| s.as_u64())
            .unwrap_or(0) as u32;
        let transform = logical
            .and_then(|l| l.get("transform"))
            .and_then(|s| s.as_str())
            .unwrap_or("Normal")
            .to_string();
        let (physical_w_mm, physical_h_mm) = v
            .get("physical_size")
            .and_then(|a| a.as_array())
            .map(|arr| {
                let pw = arr.first().and_then(|n| n.as_u64()).unwrap_or(0) as u32;
                let ph = arr.get(1).and_then(|n| n.as_u64()).unwrap_or(0) as u32;
                (pw, ph)
            })
            .unwrap_or((0, 0));
        let serial = v
            .get("serial")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string();

        out.push(NiriOutputInfo {
            name,
            make,
            model,
            enabled,
            modes,
            current_mode,
            vrr_supported,
            vrr_enabled,
            scale,
            x,
            y,
            logical_w,
            logical_h,
            transform,
            physical_w_mm,
            physical_h_mm,
            serial,
            brightness: 100,
            temp_k: 6500,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn query_outputs() -> Result<Vec<NiriOutputInfo>, String> {
    let out = Command::new("niri")
        .args(["msg", "-j", "outputs"])
        .output()
        .map_err(|e| format!("failed running niri msg outputs: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    parse_outputs_json(&String::from_utf8_lossy(&out.stdout))
}

fn transform_kdl_name(t: &str) -> &'static str {
    match t.to_ascii_lowercase().as_str() {
        "90" => "90",
        "180" => "180",
        "270" => "270",
        "flipped" => "flipped",
        "flipped-90" | "flipped90" => "flipped-90",
        "flipped-180" | "flipped180" => "flipped-180",
        "flipped-270" | "flipped270" => "flipped-270",
        _ => "normal",
    }
}

pub fn render_display_kdl(outputs: &[NiriOutputInfo]) -> String {
    let mut s = String::from(
        "// ────────────── Output Configuration ──────────────\n\
         // Managed by Wibu Settings Studio (Display Manager)\n\n",
    );
    for o in outputs {
        s.push_str(&format!("output \"{}\" {{\n", o.name));
        if !o.enabled {
            s.push_str("    off\n");
        } else {
            if let Some(idx) = o.current_mode
                && let Some(m) = o.modes.get(idx)
            {
                let hz = (m.refresh_mhz as f64) / 1000.0;
                s.push_str(&format!("    mode \"{}x{}@{:.3}\"\n", m.width, m.height, hz));
            }
            s.push_str(&format!("    scale {:.2}\n", o.scale.clamp(0.5, 4.0)));
            s.push_str(&format!("    position x={} y={}\n", o.x, o.y));
            let tr = transform_kdl_name(&o.transform);
            if tr != "normal" {
                s.push_str(&format!("    transform \"{tr}\"\n"));
            }
            if o.vrr_enabled {
                s.push_str("    variable-refresh-rate\n");
            }
        }
        s.push_str("}\n\n");
    }
    s
}

#[allow(clippy::too_many_arguments)]
pub fn apply_output(
    name: &str,
    mode: Option<&str>,
    scale: Option<f64>,
    x: Option<i32>,
    y: Option<i32>,
    transform: Option<&str>,
    vrr: Option<&str>,
    persist: bool,
) -> Result<Vec<NiriOutputInfo>, String> {
    let run_niri = |args: &[&str]| -> Result<(), String> {
        let out = Command::new("niri")
            .args(args)
            .output()
            .map_err(|e| format!("running niri msg output: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "niri msg output failed".into()
            } else {
                err
            });
        }
        Ok(())
    };

    if let Some(m) = mode {
        run_niri(&["msg", "output", name, "mode", m])?;
    }
    if let Some(sc) = scale {
        let sc_s = format!("{:.2}", sc.clamp(0.5, 4.0));
        run_niri(&["msg", "output", name, "scale", &sc_s])?;
    }
    if let (Some(px), Some(py)) = (x, y) {
        let xs = px.to_string();
        let ys = py.to_string();
        run_niri(&["msg", "output", name, "position", "set", "--", &xs, &ys])?;
    }
    if let Some(tr) = transform {
        run_niri(&["msg", "output", name, "transform", transform_kdl_name(tr)])?;
    }
    if let Some(v) = vrr {
        match v.to_ascii_lowercase().as_str() {
            "on" => run_niri(&["msg", "output", name, "vrr", "on"])?,
            "on-demand" => run_niri(&["msg", "output", name, "vrr", "on", "--on-demand"])?,
            _ => run_niri(&["msg", "output", name, "vrr", "off"])?,
        }
    }

    let updated = query_outputs()?;
    if persist {
        persist_display_kdl(&updated)?;
    }
    Ok(updated)
}

pub fn persist_display_kdl(outputs: &[NiriOutputInfo]) -> Result<(), String> {
    let cfg_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    let path = cfg_dir.join("niri/cfg/display.kdl");
    let backup = std::fs::read_to_string(&path).ok();
    let kdl = render_display_kdl(outputs);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, &kdl).map_err(|e| format!("write display.kdl: {e}"))?;
    let valid = Command::new("niri")
        .arg("validate")
        .status()
        .map(|st| st.success())
        .unwrap_or(false);
    if !valid {
        if let Some(old) = backup {
            let _ = std::fs::write(&path, old);
        }
        return Err("Validasi niri gagal — display.kdl dikembalikan ke semula".into());
    }
    Ok(())
}

/// Applies an entire multi-monitor layout safely:
/// 1. Guarantees at least one display stays enabled (never leaves user with black screens!).
/// 2. Enables and configures all active displays BEFORE disabling turned-off displays.
/// 3. Triggers Niri's smooth screen transition & optionally validates/saves `display.kdl`.
pub fn apply_outputs_batch(
    specs: &[DisplayOutputSpec],
    persist: bool,
) -> Result<Vec<NiriOutputInfo>, String> {
    if specs.is_empty() {
        return query_outputs();
    }
    let mut safe_specs = specs.to_vec();
    if !safe_specs.iter().any(|s| s.enabled) {
        if let Some(edp) = safe_specs
            .iter_mut()
            .find(|s| s.name.starts_with("eDP") || s.name.starts_with("LVDS"))
        {
            edp.enabled = true;
        } else if let Some(first) = safe_specs.first_mut() {
            first.enabled = true;
        }
    }

    // Trigger smooth Niri transition right before geometry swap
    let _ = Command::new("niri")
        .args(["msg", "action", "do-screen-transition", "--delay-ms", "220"])
        .status();

    let run_niri = |args: &[&str]| -> Result<(), String> {
        let out = Command::new("niri")
            .args(args)
            .output()
            .map_err(|e| format!("running niri msg output: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "niri msg output failed".into()
            } else {
                err
            });
        }
        Ok(())
    };

    // Phase 1: Turn ON and configure all enabled monitors first
    for s in safe_specs.iter().filter(|s| s.enabled) {
        run_niri(&["msg", "output", &s.name, "on"])?;
        if let Some(m) = s.mode.as_deref()
            && !m.trim().is_empty()
        {
            run_niri(&["msg", "output", &s.name, "mode", m])?;
        }
        let sc_s = format!("{:.2}", s.scale.clamp(0.5, 4.0));
        run_niri(&["msg", "output", &s.name, "scale", &sc_s])?;
        let xs = s.x.to_string();
        let ys = s.y.to_string();
        run_niri(&["msg", "output", &s.name, "position", "set", "--", &xs, &ys])?;
        let tr = transform_kdl_name(&s.transform);
        run_niri(&["msg", "output", &s.name, "transform", tr])?;
        match s.vrr.to_ascii_lowercase().as_str() {
            "on" => {
                let _ = run_niri(&["msg", "output", &s.name, "vrr", "on"]);
            }
            "on-demand" => {
                let _ = run_niri(&["msg", "output", &s.name, "vrr", "on", "--on-demand"]);
            }
            "off" => {
                let _ = run_niri(&["msg", "output", &s.name, "vrr", "off"]);
            }
            _ => {}
        }
    }

    // Phase 2: Turn OFF disabled monitors safely after active ones are live
    for s in safe_specs.iter().filter(|s| !s.enabled) {
        run_niri(&["msg", "output", &s.name, "off"])?;
    }

    let updated = query_outputs()?;
    if persist {
        persist_display_kdl(&updated)?;
    }
    Ok(updated)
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
    let (width, height) = win_sz
        .and_then(|arr| {
            let w = arr.first()?.as_i64()? as i32;
            let h = arr.get(1)?.as_i64()? as i32;
            Some((w, h))
        })
        .unwrap_or((0, 0));
    let is_fullscreen = width > 0 && height > 0 && is_standard_fullscreen_size(i64::from(width), i64::from(height));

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
        width,
        height,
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

        let kl_evt = serde_json::json!({
            "KeyboardLayoutsChanged": {
                "keyboard_layouts": { "names": ["English (US)", "Japanese"], "current_idx": 0 }
            }
        });
        apply_event(&mut snap, &kl_evt);
        assert_eq!(snap.keyboard_layouts, vec!["English (US)", "Japanese"]);
        assert_eq!(snap.current_layout_idx, 0);
        apply_event(&mut snap, &serde_json::json!({ "KeyboardLayoutSwitched": { "idx": 1 } }));
        assert_eq!(snap.current_layout_idx, 1);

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

    #[test]
    fn parses_outputs_json_and_renders_display_kdl() {
        let raw = r#"{"eDP-1":{"name":"eDP-1","make":"Innolux","model":"N156","modes":[{"width":1920,"height":1080,"refresh_rate":144000,"is_preferred":true}],"current_mode":0,"vrr_supported":true,"vrr_enabled":false,"logical":{"x":0,"y":0,"width":1920,"height":1080,"scale":1.0,"transform":"Normal"}}}"#;
        let outs = parse_outputs_json(raw).expect("outputs json");
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].name, "eDP-1");
        assert_eq!(outs[0].modes[0].refresh_mhz, 144000);
        let kdl = render_display_kdl(&outs);
        assert!(kdl.contains("output \"eDP-1\""));
        assert!(kdl.contains("mode \"1920x1080@144.000\""));
        assert!(kdl.contains("scale 1.00"));
    }
}
