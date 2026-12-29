//! PipeWire Privacy Guard inside `wibud`.
//!
//! Inspects active PipeWire streams via `pw-dump` (zero extra crate dependencies) to detect:
//! - Microphone recording streams (`Stream/Input/Audio`, excluding muted mic & passive meters)
//! - Desktop audio capture streams (`stream.capture.sink == true`, excluding Wibu-Shell's own FFT tap)
//! - Screen share / Portal screencast streams (`Stream/Input/Video` or active portal video capture)

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use wibu_proto::PrivacySnapshot;

fn read_default_mic_muted() -> bool {
    let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&out.stdout).contains("MUTED")
}

fn pretty_app_name(props: &Value) -> String {
    let raw = props
        .get("application.name")
        .or_else(|| props.get("application.process.binary"))
        .or_else(|| props.get("node.description"))
        .or_else(|| props.get("node.nick"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if raw.is_empty() {
        return "App".into();
    }
    if raw == raw.to_ascii_lowercase() {
        let mut chars = raw.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
        }
    }
    raw.to_string()
}

fn is_meter_or_self(props: &Value, app: &str) -> bool {
    let mon = props
        .get("stream.monitor")
        .and_then(|v| v.as_str())
        .map(|s| s.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        || props
            .get("stream.monitor")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    let passive = props
        .get("node.passive")
        .and_then(|v| v.as_str())
        .map(|s| s.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        || props
            .get("node.passive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    if mon || passive {
        return true;
    }
    let bin = props
        .get("application.process.binary")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let media = props
        .get("media.name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let app_l = app.to_ascii_lowercase();
    // Ignore our own PipeWire FFT visualizer tap (`pw-cat`) and level meters.
    bin == "pw-cat"
        || bin == "wibu-ui"
        || bin == "cava"
        || app_l.contains("pw-cat")
        || app_l.contains("wibu")
        || app_l.contains("pavucontrol")
        || app_l.contains("wireplumber")
        || app_l.contains("easyeffects")
        || media.contains("peak detect")
}

pub fn parse_pw_dump_privacy(raw: &str, mic_muted: bool) -> PrivacySnapshot {
    let Ok(items) = serde_json::from_str::<Vec<Value>>(raw) else {
        return PrivacySnapshot {
            mic_muted,
            ..Default::default()
        };
    };

    let mut sink_keys: HashSet<String> = HashSet::new();
    let mut node_classes: HashMap<u64, String> = HashMap::new();
    for obj in &items {
        if obj.get("type").and_then(|v| v.as_str()) != Some("PipeWire:Interface:Node") {
            continue;
        }
        let props = obj.pointer("/info/props").unwrap_or(&Value::Null);
        let mc = props
            .get("media.class")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if let Some(id) = obj.get("id").and_then(|v| v.as_u64()) {
            node_classes.insert(id, mc.to_string());
            if mc == "Audio/Sink" {
                sink_keys.insert(id.to_string());
                if let Some(nn) = props.get("node.name").and_then(|v| v.as_str()) {
                    sink_keys.insert(nn.to_string());
                }
            }
        }
    }

    let mut mic_apps = Vec::new();
    let mut audio_apps = Vec::new();
    let mut screen_apps = Vec::new();
    let mut seen_mic = HashSet::new();
    let mut seen_audio = HashSet::new();
    let mut seen_screen = HashSet::new();
    let mut discord_voice = false;
    let mut discord_app = String::new();

    for obj in &items {
        if obj.get("type").and_then(|v| v.as_str()) != Some("PipeWire:Interface:Node") {
            continue;
        }
        let state = obj
            .pointer("/info/state")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if state != "running" {
            continue;
        }
        let props = obj.pointer("/info/props").unwrap_or(&Value::Null);
        let mc = props
            .get("media.class")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let app = pretty_app_name(props);

        if mc == "Stream/Input/Audio" {
            if is_meter_or_self(props, &app) {
                continue;
            }
            let cap_sink = props
                .get("stream.capture.sink")
                .and_then(|v| v.as_str())
                .map(|s| s.eq_ignore_ascii_case("true"))
                .unwrap_or(false)
                || props
                    .get("stream.capture.sink")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                || props
                    .get("target.object")
                    .or_else(|| props.get("node.target"))
                    .and_then(|v| v.as_str())
                    .map(|t| sink_keys.contains(t))
                    .unwrap_or(false);
            if cap_sink {
                if seen_audio.insert(app.clone()) {
                    audio_apps.push(app);
                }
            } else {
                let app_low = app.to_ascii_lowercase();
                if app_low.contains("vesktop")
                    || app_low.contains("discord")
                    || app_low.contains("webcord")
                    || app_low.contains("armcord")
                    || app_low.contains("dorion")
                    || app_low.contains("equibop")
                {
                    discord_voice = true;
                    if discord_app.is_empty() {
                        discord_app = app.clone();
                    }
                }
                if !mic_muted && seen_mic.insert(app.clone()) {
                    mic_apps.push(app);
                }
            }
        } else if mc == "Stream/Input/Video" {
            let nname = props
                .get("node.name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let media = props
                .get("media.name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            // Ignore webcams if explicitly v4l2-only; highlight screencast/portal/browser/OBS captures.
            if (!nname.contains("v4l2") || media.contains("screen") || media.contains("portal"))
                && seen_screen.insert(app.clone())
            {
                screen_apps.push(app);
            }
        }
    }

    mic_apps.sort();
    audio_apps.sort();
    screen_apps.sort();

    PrivacySnapshot {
        mic_apps,
        audio_apps,
        screen_apps,
        mic_muted,
        discord_voice,
        discord_app,
    }
}

pub fn gather_privacy_sync() -> PrivacySnapshot {
    let mic_muted = read_default_mic_muted();
    let Ok(out) = Command::new("pw-dump").output() else {
        return PrivacySnapshot {
            mic_muted,
            ..Default::default()
        };
    };
    if !out.status.success() {
        return PrivacySnapshot {
            mic_muted,
            ..Default::default()
        };
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    parse_pw_dump_privacy(&raw, mic_muted)
}

pub async fn run_privacy_loop(store: Arc<RwLock<PrivacySnapshot>>) {
    loop {
        if let Ok(snap) = tokio::task::spawn_blocking(gather_privacy_sync).await {
            let changed = {
                let mut g = store.write().await;
                let diff = *g != snap;
                *g = snap;
                diff
            };
            if changed {
                crate::events::emit("privacy");
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_mic_desktop_audio_and_screen_streams() {
        let sample = r#"[
            {
                "id": 40,
                "type": "PipeWire:Interface:Node",
                "info": { "state": "running", "props": { "media.class": "Audio/Sink", "node.name": "alsa_out" } }
            },
            {
                "id": 51,
                "type": "PipeWire:Interface:Node",
                "info": { "state": "running", "props": { "media.class": "Stream/Input/Audio", "application.name": "vesktop" } }
            },
            {
                "id": 52,
                "type": "PipeWire:Interface:Node",
                "info": { "state": "running", "props": { "media.class": "Stream/Input/Audio", "application.name": "OBS Studio", "stream.capture.sink": true } }
            },
            {
                "id": 53,
                "type": "PipeWire:Interface:Node",
                "info": { "state": "running", "props": { "media.class": "Stream/Input/Audio", "application.process.binary": "pw-cat", "stream.capture.sink": true } }
            },
            {
                "id": 54,
                "type": "PipeWire:Interface:Node",
                "info": { "state": "running", "props": { "media.class": "Stream/Input/Video", "application.name": "Firefox", "media.name": "Screen Share" } }
            }
        ]"#;
        let snap = parse_pw_dump_privacy(sample, false);
        assert_eq!(snap.mic_apps, vec!["Vesktop"]);
        assert_eq!(snap.audio_apps, vec!["OBS Studio"]);
        assert_eq!(snap.screen_apps, vec!["Firefox"]);

        // Muted mic hides mic_apps while preserving desktop audio & screen share
        let muted = parse_pw_dump_privacy(sample, true);
        assert!(muted.mic_apps.is_empty());
        assert_eq!(muted.audio_apps, vec!["OBS Studio"]);
        assert_eq!(muted.screen_apps, vec!["Firefox"]);
    }
}
