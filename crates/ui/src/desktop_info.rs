//! Lightweight async system snapshot for the Floating Bar & Landscape Control Hub
//! (MPRIS media, PipeWire volume/mic, Wi-Fi SSID/signal, Bluetooth, recording, CPU/RAM, and weather).

use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct DesktopExtras {
    pub media_title: String,
    pub media_artist: String,
    pub media_playing: bool,
    pub volume_pct: u8,
    pub volume_muted: bool,
    pub mic_muted: bool,
    pub recording: bool,
    pub wifi_on: bool,
    pub wifi_ssid: String,
    pub wifi_signal: u8,
    pub bt_on: bool,
    pub weather_temp: String,
    pub weather_kind: String, // "sun" | "cloud" | "rain"
    pub weather_feels: String,
    pub weather_humidity: String,
    pub weather_wind: String,
    pub weather_label: String,
    pub cpu_pct: u8,
    pub ram_pct: u8,
}

fn read_cpu_sample() -> Option<(u64, u64)> {
    let raw = std::fs::read_to_string("/proc/stat").ok()?;
    let line = raw.lines().next()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != "cpu" {
        return None;
    }
    let vals: Vec<u64> = parts.filter_map(|s| s.parse().ok()).collect();
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
    let total: u64 = vals.iter().sum();
    Some((idle, total))
}

fn read_ram_pct() -> u8 {
    let Ok(raw) = std::fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    let mut total_kb: u64 = 0;
    let mut avail_kb: u64 = 0;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
        }
    }
    if total_kb == 0 {
        return 0;
    }
    let used = total_kb.saturating_sub(avail_kb);
    ((used as f64 / total_kb as f64) * 100.0).round().clamp(0.0, 100.0) as u8
}

fn run_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn is_wf_recorder_running() -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for ent in entries.flatten() {
        let name = ent.file_name();
        if !name.as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        if let Ok(comm) = std::fs::read_to_string(ent.path().join("comm"))
            && comm.trim() == "wf-recorder"
        {
            return true;
        }
    }
    false
}

fn read_cached_weather() -> (String, String, String, String, String, String) {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let cache_path = home.join(".cache/wibu-shell/weather.json");
    if let Ok(raw) = std::fs::read_to_string(&cache_path)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        let get = |k: &str, def: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or(def).to_string();
        return (
            get("temp", "--°C"),
            get("kind", "cloud"),
            get("feels", "--°C"),
            get("humidity", "--%"),
            get("wind", "-- km/h"),
            get("label", "Berawan"),
        );
    }
    (
        "--°C".into(),
        "cloud".into(),
        "--°C".into(),
        "--%".into(),
        "-- km/h".into(),
        "Berawan".into(),
    )
}

pub fn refresh_weather_cache_if_stale() {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let cache_path = home.join(".cache/wibu-shell/weather.json");
    if let Ok(meta) = std::fs::metadata(&cache_path)
        && let Ok(modified) = meta.modified()
        && modified.elapsed().map(|d| d.as_secs() < 900).unwrap_or(false)
        && let Ok(raw) = std::fs::read_to_string(&cache_path)
        && raw.contains("humidity")
    {
        return;
    }
    // Owabong Purbalingga (-7.392, 109.365) via Open-Meteo (fast, no API key)
    let url = "https://api.open-meteo.com/v1/forecast?latitude=-7.392&longitude=109.365&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code";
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
    let feels = cur
        .get("apparent_temperature")
        .and_then(|x| x.as_f64())
        .map(|t| format!("{}°C", t.round() as i32))
        .unwrap_or_else(|| temp_num.clone());
    let humidity = cur
        .get("relative_humidity_2m")
        .and_then(|x| x.as_f64())
        .map(|h| format!("{}%", h.round() as i32))
        .unwrap_or_else(|| "--%".into());
    let wind = cur
        .get("wind_speed_10m")
        .and_then(|x| x.as_f64())
        .map(|w| format!("{} km/h", w.round() as i32))
        .unwrap_or_else(|| "-- km/h".into());
    let code = cur.get("weather_code").and_then(|x| x.as_i64()).unwrap_or(3);
    let (kind, label) = match code {
        0 => ("sun", "Cerah"),
        1 => ("sun", "Cerah Berawan"),
        2 => ("cloud", "Berawan Sebagian"),
        3 => ("cloud", "Berawan"),
        45 | 48 => ("cloud", "Berkabut"),
        51..=57 => ("rain", "Gerimis"),
        61..=67 | 80..=82 => ("rain", "Hujan"),
        95..=99 => ("rain", "Badai Petir"),
        _ => ("cloud", "Berawan"),
    };
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = serde_json::json!({
        "temp": temp_num,
        "kind": kind,
        "feels": feels,
        "humidity": humidity,
        "wind": wind,
        "label": label,
    });
    let _ = std::fs::write(cache_path, payload.to_string());
}

pub fn gather_extras() -> DesktopExtras {
    let mut ex = DesktopExtras::default();

    // MPRIS via playerctl (preserve leading tab when artist is empty)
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

    // PipeWire speaker volume via wpctl
    if let Some(vol) = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        ex.volume_muted = vol.contains("[MUTED]");
        if let Some(num) = vol.split_whitespace().nth(1).and_then(|s| s.parse::<f32>().ok()) {
            ex.volume_pct = (num * 100.0).round().clamp(0.0, 150.0) as u8;
        }
    }

    // PipeWire microphone mute state via wpctl
    if let Some(mic) = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"]) {
        ex.mic_muted = mic.contains("[MUTED]");
    }

    ex.recording = is_wf_recorder_running();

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

    let (t, k, feels, hum, wind, label) = read_cached_weather();
    ex.weather_temp = t;
    ex.weather_kind = k;
    ex.weather_feels = feels;
    ex.weather_humidity = hum;
    ex.weather_wind = wind;
    ex.weather_label = label;

    // Zero-sleep CPU% delta across calls & RAM%
    static PREV_CPU: std::sync::Mutex<Option<(u64, u64)>> = std::sync::Mutex::new(None);
    if let Some((i2, t2)) = read_cpu_sample()
        && let Ok(mut guard) = PREV_CPU.lock()
    {
        if let Some((i1, t1)) = *guard {
            let dt = t2.saturating_sub(t1);
            let di = i2.saturating_sub(i1);
            if dt > 0 {
                ex.cpu_pct = (((dt.saturating_sub(di)) as f64 / dt as f64) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8;
            }
        }
        *guard = Some((i2, t2));
    }
    ex.ram_pct = read_ram_pct();

    ex
}
