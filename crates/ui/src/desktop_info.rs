//! Lightweight async system snapshot for the Floating Bar & Landscape Control Hub
//! (MPRIS media, PipeWire volume, Wi-Fi SSID/signal, Bluetooth power, and cached weather).

use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct DesktopExtras {
    pub media_title: String,
    pub media_artist: String,
    pub media_playing: bool,
    pub volume_pct: u8,
    pub volume_muted: bool,
    pub wifi_on: bool,
    pub wifi_ssid: String,
    pub wifi_signal: u8,
    pub bt_on: bool,
    pub weather_temp: String,
    pub weather_kind: String, // "sun" | "cloud" | "rain"
}

fn run_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn read_cached_weather() -> (String, String) {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let cache_path = home.join(".cache/wibu-shell/weather.json");
    if let Ok(raw) = std::fs::read_to_string(&cache_path)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        let temp = v
            .get("temp")
            .and_then(|x| x.as_str())
            .unwrap_or("--")
            .to_string();
        let kind = v
            .get("kind")
            .and_then(|x| x.as_str())
            .unwrap_or("cloud")
            .to_string();
        return (temp, kind);
    }
    ("--°C".into(), "cloud".into())
}

pub fn refresh_weather_cache_if_stale() {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let cache_path = home.join(".cache/wibu-shell/weather.json");
    if let Ok(meta) = std::fs::metadata(&cache_path)
        && let Ok(modified) = meta.modified()
        && modified.elapsed().map(|d| d.as_secs() < 900).unwrap_or(false)
    {
        return;
    }
    // Owabong Purbalingga (-7.392, 109.365) via Open-Meteo (fast, no API key)
    let url = "https://api.open-meteo.com/v1/forecast?latitude=-7.392&longitude=109.365&current=temperature_2m,weather_code";
    let Some(body) = run_cmd("curl", &["-sf", "--max-time", "4", url]) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) else {
        return;
    };
    let Some(cur) = v.get("current") else {
        return;
    };
    let temp_num = cur
        .get("temperature_2m")
        .and_then(|x| x.as_f64())
        .map(|t| format!("{}°C", t.round() as i32))
        .unwrap_or_else(|| "--°C".into());
    let code = cur
        .get("weather_code")
        .and_then(|x| x.as_i64())
        .unwrap_or(3);
    let kind = match code {
        0 | 1 => "sun",
        51..=67 | 80..=99 => "rain",
        _ => "cloud",
    };
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = serde_json::json!({ "temp": temp_num, "kind": kind });
    let _ = std::fs::write(cache_path, payload.to_string());
}

pub fn gather_extras() -> DesktopExtras {
    let mut ex = DesktopExtras::default();

    // MPRIS via playerctl (preserve leading tab when artist is empty!)
    if let Ok(out) = Command::new("playerctl")
        .args(["metadata", "--format", "{{artist}}\t{{title}}\t{{status}}"])
        .output()
        && out.status.success()
    {
        let raw = String::from_utf8_lossy(&out.stdout);
        let line = raw.trim_end_matches(&['\r', '\n'][..]);
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= 3 {
            ex.media_artist = parts[0].trim().to_string();
            ex.media_title = parts[1].trim().to_string();
            ex.media_playing = parts[2].trim().eq_ignore_ascii_case("playing");
        }
    }

    // PipeWire volume via wpctl
    if let Some(vol) = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        ex.volume_muted = vol.contains("[MUTED]");
        if let Some(num) = vol.split_whitespace().nth(1).and_then(|s| s.parse::<f32>().ok()) {
            ex.volume_pct = (num * 100.0).round().clamp(0.0, 150.0) as u8;
        }
    }

    // Wi-Fi via nmcli
    if let Some(wifi) = run_cmd("nmcli", &["-t", "-f", "ACTIVE,SSID,SIGNAL", "dev", "wifi"]) {
        for line in wifi.lines() {
            if let Some(rest) = line.strip_prefix("yes:") {
                let mut it = rest.rsplitn(2, ':');
                let sig = it.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                let ssid = it.next().unwrap_or("").to_string();
                ex.wifi_on = true;
                ex.wifi_ssid = ssid;
                ex.wifi_signal = sig;
                break;
            }
        }
    }

    // Bluetooth power via bluetoothctl
    if let Some(bt) = run_cmd("bluetoothctl", &["show"]) {
        ex.bt_on = bt.lines().any(|l| l.trim() == "Powered: yes");
    }

    let (t, k) = read_cached_weather();
    ex.weather_temp = t;
    ex.weather_kind = k;

    ex
}
