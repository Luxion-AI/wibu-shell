//! Lightweight async system snapshot for the SekaiPop-faithful Bar, Popups & Control Hub
//! (MPRIS metadata + cached album art, PipeWire volume/mic, Wi-Fi/BT, recording, CPU/RAM GB, weather + forecast).

use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct ForecastDay {
    pub day: String,
    pub kind: String, // "sun" | "cloud" | "rain" | "storm"
    pub high: i32,
    pub low: i32,
    pub precip_pct: u8,
}

#[derive(Debug, Clone, Default)]
pub struct ForecastHour {
    pub hour: String,
    pub kind: String,
    pub temp: i32,
    pub precip_pct: u8,
}

#[derive(Debug, Clone, Default)]
pub struct DesktopExtras {
    pub media_players: Vec<String>,
    pub media_player: String,
    pub media_title: String,
    pub media_artist: String,
    pub media_playing: bool,
    pub media_art_path: Option<String>,
    pub media_pos_secs: u64,
    pub media_len_secs: u64,
    pub volume_pct: u8,
    pub volume_muted: bool,
    pub mic_muted: bool,
    pub recording: bool,
    pub recording_secs: u64,
    pub caffeine_on: bool,
    pub night_light_on: bool,
    pub wifi_on: bool,
    pub wifi_ssid: String,
    pub wifi_signal: u8,
    pub bt_on: bool,
    pub weather_temp: String,
    pub weather_kind: String, // "sun" | "cloud" | "rain" | "storm"
    pub weather_feels: String,
    pub weather_humidity: u8,
    pub weather_wind: String,
    pub weather_wind_dir_deg: f32,
    pub weather_wind_dir: String,
    pub weather_uv: f32,
    pub weather_pressure_hpa: u32,
    pub weather_visibility_km: f32,
    pub weather_updated: String,
    pub weather_label: String,
    pub weather_high: String,
    pub weather_low: String,
    pub forecast: Vec<ForecastDay>,
    pub hourly: Vec<ForecastHour>,
    pub aqi: u16,
    pub pm25: f32,
    pub pm10: f32,
    pub ozone: f32,
    pub cpu_pct: u8,
    pub ram_pct: u8,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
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

fn read_ram_stats() -> (u8, f32, f32) {
    let Ok(raw) = std::fs::read_to_string("/proc/meminfo") else {
        return (0, 0.0, 0.0);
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
        return (0, 0.0, 0.0);
    }
    let used_kb = total_kb.saturating_sub(avail_kb);
    let pct = ((used_kb as f64 / total_kb as f64) * 100.0).round().clamp(0.0, 100.0) as u8;
    let used_gb = (used_kb as f32) / (1024.0 * 1024.0);
    let total_gb = (total_kb as f32) / (1024.0 * 1024.0);
    (pct, used_gb, total_gb)
}

fn run_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn detect_runtime_procs() -> (bool, u64, bool, bool) {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return (false, 0, false, false);
    };
    let mut rec_on = false;
    let mut rec_secs = 0u64;
    let mut night_light = false;
    let mut caffeine = false;
    for ent in entries.flatten() {
        let name = ent.file_name();
        if !name.as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        let Ok(comm) = std::fs::read_to_string(ent.path().join("comm")) else {
            continue;
        };
        match comm.trim() {
            "wf-recorder" if !rec_on => {
                rec_on = true;
                if let (Ok(stat), Ok(up)) = (
                    std::fs::read_to_string(ent.path().join("stat")),
                    std::fs::read_to_string("/proc/uptime"),
                ) && let Some(after_comm) = stat.rsplit_once(')')
                {
                    let fields: Vec<&str> = after_comm.1.split_whitespace().collect();
                    // Field 22 (1-based) = starttime in clock ticks -> index 19 after ')'.
                    if let (Some(st_s), Some(up_s)) = (fields.get(19), up.split_whitespace().next())
                        && let (Ok(start_ticks), Ok(up_secs)) =
                            (st_s.parse::<u64>(), up_s.parse::<f64>())
                    {
                        // SAFETY: sysconf(_SC_CLK_TCK) is a pure read-only POSIX query.
                        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
                        let start_secs = (start_ticks as f64) / hz;
                        rec_secs = (up_secs - start_secs).max(0.0).floor() as u64;
                    }
                }
            }
            "wlsunset" => {
                night_light = true;
            }
            "systemd-inhibit" if !caffeine => {
                if let Ok(raw) = std::fs::read(ent.path().join("cmdline")) {
                    let s = String::from_utf8_lossy(&raw);
                    if s.contains("Wibu-Shell") || s.contains("Caffeine") {
                        caffeine = true;
                    }
                }
            }
            _ => {}
        }
        if rec_on && night_light && caffeine {
            break;
        }
    }
    (rec_on, rec_secs, caffeine, night_light)
}

fn cache_album_art(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(local) = trimmed.strip_prefix("file://") {
        let p = std::path::Path::new(local);
        if p.is_file() {
            return Some(local.to_string());
        }
        return None;
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return None;
    }
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
    let dir = home.join(".cache/wibu-shell/art");
    let _ = std::fs::create_dir_all(&dir);
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in trimmed.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let dest = dir.join(format!("{hash:016x}.img"));
    if dest.is_file()
        && dest.metadata().map(|m| m.len() > 256).unwrap_or(false)
    {
        return Some(dest.to_string_lossy().to_string());
    }
    let tmp = dir.join(format!("{hash:016x}.tmp"));
    let ok = Command::new("curl")
        .args(["-sfL", "--max-time", "4", "-o"])
        .arg(&tmp)
        .arg(trimmed)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok && tmp.metadata().map(|m| m.len() > 256).unwrap_or(false) {
        let _ = std::fs::rename(&tmp, &dest);
        return Some(dest.to_string_lossy().to_string());
    }
    let _ = std::fs::remove_file(&tmp);
    None
}

fn wmo_kind_and_label(code: i64) -> (&'static str, &'static str) {
    match code {
        0 => ("sun", "Cerah"),
        1 => ("sun", "Cerah Berawan"),
        2 => ("cloud", "Berawan Sebagian"),
        3 => ("cloud", "Berawan"),
        45 | 48 => ("cloud", "Berkabut"),
        51..=57 => ("rain", "Gerimis"),
        61..=67 | 80..=82 => ("rain", "Hujan"),
        95..=99 => ("storm", "Badai Petir"),
        _ => ("cloud", "Berawan"),
    }
}

fn wind_cardinal(deg: f64) -> &'static str {
    let dirs = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let idx = (((deg % 360.0) + 360.0) % 360.0 / 45.0).round() as usize % 8;
    dirs[idx]
}

fn day_short_from_iso(iso: &str) -> String {
    // Expects YYYY-MM-DD -> e.g. "Mon 21"
    let mut parts = iso.split('-');
    let (Some(ys), Some(ms), Some(ds)) = (parts.next(), parts.next(), parts.next()) else {
        return iso.to_string();
    };
    let (Ok(y), Ok(m), Ok(d)) = (ys.parse::<i32>(), ms.parse::<i32>(), ds.parse::<i32>()) else {
        return iso.to_string();
    };
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let yy = if m < 3 { y - 1 } else { y };
    let idx = ((yy + yy / 4 - yy / 100 + yy / 400 + t[(m - 1).clamp(0, 11) as usize] + d) % 7) as usize;
    let wd = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][idx.min(6)];
    format!("{wd} {d}")
}

fn read_cached_weather(ex: &mut DesktopExtras) {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let cache_path = home.join(".cache/wibu-shell/weather.json");
    if let Ok(raw) = std::fs::read_to_string(&cache_path)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        let get = |k: &str, def: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or(def).to_string();
        ex.weather_temp = get("temp", "--°C");
        ex.weather_kind = get("kind", "cloud");
        ex.weather_feels = get("feels", "--°C");
        ex.weather_humidity = v.get("humidity_num").and_then(|x| x.as_u64()).unwrap_or(0) as u8;
        ex.weather_wind = get("wind", "0 km/h");
        ex.weather_wind_dir_deg = v.get("wind_dir_deg").and_then(|x| x.as_f64()).unwrap_or(180.0) as f32;
        ex.weather_wind_dir = get("wind_dir", "S");
        ex.weather_uv = v.get("uv").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
        ex.weather_pressure_hpa = v.get("pressure_hpa").and_then(|x| x.as_u64()).unwrap_or(1011) as u32;
        ex.weather_visibility_km = v.get("visibility_km").and_then(|x| x.as_f64()).unwrap_or(10.0) as f32;
        ex.weather_updated = get("updated", "");
        ex.weather_label = get("label", "Berawan");
        ex.weather_high = get("high", "--°");
        ex.weather_low = get("low", "--°");
        ex.aqi = v.get("aqi").and_then(|x| x.as_u64()).unwrap_or(28) as u16;
        ex.pm25 = v.get("pm25").and_then(|x| x.as_f64()).unwrap_or(6.5) as f32;
        ex.pm10 = v.get("pm10").and_then(|x| x.as_f64()).unwrap_or(12.0) as f32;
        ex.ozone = v.get("ozone").and_then(|x| x.as_f64()).unwrap_or(42.0) as f32;
        if let Some(arr) = v.get("forecast").and_then(|x| x.as_array()) {
            ex.forecast = arr
                .iter()
                .take(4)
                .filter_map(|item| {
                    Some(ForecastDay {
                        day: item.get("day")?.as_str()?.to_string(),
                        kind: item.get("kind")?.as_str()?.to_string(),
                        high: item.get("high")?.as_i64()? as i32,
                        low: item.get("low")?.as_i64()? as i32,
                        precip_pct: item.get("precip_pct").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
                    })
                })
                .collect();
        }
        if let Some(arr) = v.get("hourly").and_then(|x| x.as_array()) {
            ex.hourly = arr
                .iter()
                .take(4)
                .filter_map(|item| {
                    Some(ForecastHour {
                        hour: item.get("hour")?.as_str()?.to_string(),
                        kind: item.get("kind")?.as_str()?.to_string(),
                        temp: item.get("temp")?.as_i64()? as i32,
                        precip_pct: item.get("precip_pct").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
                    })
                })
                .collect();
        }
        return;
    }
    ex.weather_temp = "--°C".into();
    ex.weather_kind = "cloud".into();
    ex.weather_feels = "--°C".into();
    ex.weather_wind = "-- km/h".into();
    ex.weather_wind_dir = "S".into();
    ex.weather_pressure_hpa = 1011;
    ex.weather_visibility_km = 10.0;
    ex.weather_label = "Berawan".into();
    ex.weather_high = "--°".into();
    ex.weather_low = "--°".into();
}

pub fn refresh_weather_cache_if_stale() {
    refresh_weather_cache(false);
}

pub fn refresh_weather_cache(force: bool) {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let cache_path = home.join(".cache/wibu-shell/weather.json");
    if !force
        && let Ok(meta) = std::fs::metadata(&cache_path)
        && let Ok(modified) = meta.modified()
        && modified.elapsed().map(|d| d.as_secs() < 900).unwrap_or(false)
        && let Ok(raw) = std::fs::read_to_string(&cache_path)
        && raw.contains("pressure_hpa")
        && raw.contains("hourly")
    {
        return;
    }
    // Owabong Purbalingga (-7.392, 109.365) via Open-Meteo (full telemetry + hourly + 4-day daily)
    let url = "https://api.open-meteo.com/v1/forecast?latitude=-7.392&longitude=109.365&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,wind_direction_10m,surface_pressure,weather_code&hourly=temperature_2m,weather_code,precipitation_probability,visibility,uv_index&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&forecast_days=4&timezone=auto";
    let Some(body) = run_cmd("curl", &["-sf", "--max-time", "5", url]) else {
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
    let humidity_num = cur
        .get("relative_humidity_2m")
        .and_then(|x| x.as_f64())
        .map(|h| h.round().clamp(0.0, 100.0) as u64)
        .unwrap_or(0);
    let wind = cur
        .get("wind_speed_10m")
        .and_then(|x| x.as_f64())
        .map(|w| format!("{} km/h", w.round() as i32))
        .unwrap_or_else(|| "0 km/h".into());
    let wind_dir_deg = cur
        .get("wind_direction_10m")
        .and_then(|x| x.as_f64())
        .unwrap_or(180.0);
    let wind_dir = wind_cardinal(wind_dir_deg);
    let pressure_hpa = cur
        .get("surface_pressure")
        .and_then(|x| x.as_f64())
        .map(|p| p.round() as u64)
        .unwrap_or(1011);
    let code = cur.get("weather_code").and_then(|x| x.as_i64()).unwrap_or(3);
    let (kind, label) = wmo_kind_and_label(code);
    let cur_time_str = cur.get("time").and_then(|x| x.as_str()).unwrap_or("");
    let updated = cur_time_str
        .split('T')
        .nth(1)
        .unwrap_or("")
        .chars()
        .take(5)
        .collect::<String>();

    // Extract current UV, visibility, and next 4 hourly slots from hourly array
    let mut uv_now: f64 = 0.0;
    let mut vis_km: f64 = 10.0;
    let mut hourly = Vec::new();
    if let Some(hobj) = v.get("hourly")
        && let (Some(htimes), Some(htemps), Some(hcodes)) = (
            hobj.get("time").and_then(|x| x.as_array()),
            hobj.get("temperature_2m").and_then(|x| x.as_array()),
            hobj.get("weather_code").and_then(|x| x.as_array()),
        )
    {
        let hprec = hobj.get("precipitation_probability").and_then(|x| x.as_array());
        let hvis = hobj.get("visibility").and_then(|x| x.as_array());
        let huv = hobj.get("uv_index").and_then(|x| x.as_array());
        let cur_hour_prefix = cur_time_str.get(..13).unwrap_or("");
        let start_idx = htimes
            .iter()
            .position(|t| t.as_str().unwrap_or("").starts_with(cur_hour_prefix))
            .unwrap_or(0);
        if let Some(u) = huv.and_then(|a| a.get(start_idx)).and_then(|x| x.as_f64()) {
            uv_now = u;
        }
        if let Some(vm) = hvis.and_then(|a| a.get(start_idx)).and_then(|x| x.as_f64()) {
            vis_km = (vm / 1000.0).clamp(0.1, 50.0);
        }
        for step in 1..=4 {
            let idx = start_idx + step * 2;
            if let (Some(tval), Some(tempv), Some(wcv)) = (
                htimes.get(idx).and_then(|x| x.as_str()),
                htemps.get(idx).and_then(|x| x.as_f64()),
                hcodes.get(idx).and_then(|x| x.as_i64()),
            ) {
                let hhmm = tval.split('T').nth(1).unwrap_or("00:00");
                let (hk, _) = wmo_kind_and_label(wcv);
                let pp = hprec
                    .and_then(|a| a.get(idx))
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0);
                hourly.push(serde_json::json!({
                    "hour": hhmm,
                    "kind": hk,
                    "temp": tempv.round() as i32,
                    "precip_pct": pp,
                }));
            }
        }
    }

    let mut forecast = Vec::new();
    let mut high_today = "--°".to_string();
    let mut low_today = "--°".to_string();
    if let Some(daily) = v.get("daily")
        && let (Some(times), Some(codes), Some(maxs), Some(mins)) = (
            daily.get("time").and_then(|x| x.as_array()),
            daily.get("weather_code").and_then(|x| x.as_array()),
            daily.get("temperature_2m_max").and_then(|x| x.as_array()),
            daily.get("temperature_2m_min").and_then(|x| x.as_array()),
        )
    {
        let precs = daily.get("precipitation_probability_max").and_then(|x| x.as_array());
        for (i, t_val) in times.iter().enumerate().take(4) {
            let iso = t_val.as_str().unwrap_or("");
            let hi = maxs.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0).round() as i32;
            let lo = mins.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0).round() as i32;
            let wc = codes.get(i).and_then(|x| x.as_i64()).unwrap_or(3);
            let pp = precs.and_then(|a| a.get(i)).and_then(|x| x.as_u64()).unwrap_or(0);
            let (dk, _) = wmo_kind_and_label(wc);
            if i == 0 {
                high_today = format!("{hi}°");
                low_today = format!("{lo}°");
            }
            forecast.push(serde_json::json!({
                "day": if i == 0 { "Today".to_string() } else { day_short_from_iso(iso) },
                "kind": dk,
                "high": hi,
                "low": lo,
                "precip_pct": pp,
            }));
        }
    }

    // Air quality from Open-Meteo Air Quality API (best-effort)
    let mut aqi: u64 = 24;
    let mut pm25: f64 = 6.2;
    let mut pm10: f64 = 11.4;
    let mut ozone: f64 = 38.0;
    let aq_url = "https://air-quality-api.open-meteo.com/v1/air-quality?latitude=-7.392&longitude=109.365&current=us_aqi,pm2_5,pm10,ozone";
    if let Some(aq_body) = run_cmd("curl", &["-sf", "--max-time", "4", aq_url])
        && let Ok(aqv) = serde_json::from_str::<serde_json::Value>(&aq_body)
        && let Some(ac) = aqv.get("current")
    {
        aqi = ac.get("us_aqi").and_then(|x| x.as_f64()).map(|n| n.round() as u64).unwrap_or(aqi);
        pm25 = ac.get("pm2_5").and_then(|x| x.as_f64()).unwrap_or(pm25);
        pm10 = ac.get("pm10").and_then(|x| x.as_f64()).unwrap_or(pm10);
        ozone = ac.get("ozone").and_then(|x| x.as_f64()).unwrap_or(ozone);
    }

    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = serde_json::json!({
        "temp": temp_num,
        "kind": kind,
        "feels": feels,
        "humidity_num": humidity_num,
        "wind": wind,
        "wind_dir_deg": wind_dir_deg,
        "wind_dir": wind_dir,
        "uv": (uv_now * 10.0).round() / 10.0,
        "pressure_hpa": pressure_hpa,
        "visibility_km": (vis_km * 10.0).round() / 10.0,
        "updated": updated,
        "label": label,
        "high": high_today,
        "low": low_today,
        "forecast": forecast,
        "hourly": hourly,
        "aqi": aqi,
        "pm25": (pm25 * 10.0).round() / 10.0,
        "pm10": (pm10 * 10.0).round() / 10.0,
        "ozone": (ozone * 10.0).round() / 10.0,
    });
    let _ = std::fs::write(cache_path, payload.to_string());
}

pub fn gather_extras() -> DesktopExtras {
    gather_extras_for_player(None)
}

pub fn gather_extras_for_player(preferred_player: Option<&str>) -> DesktopExtras {
    let mut ex = DesktopExtras::default();

    // Enumerate active MPRIS players so Now Playing can cycle between e.g. Spotify & Firefox
    if let Some(list) = run_cmd("playerctl", &["-l"]) {
        ex.media_players = list
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
    }

    // MPRIS via playerctl (preserve empty leading fields)
    let mut meta_cmd = Command::new("playerctl");
    if let Some(pref) = preferred_player
        && !pref.is_empty()
        && ex.media_players.iter().any(|p| p == pref)
    {
        meta_cmd.args(["-p", pref]);
    }
    if let Ok(out) = meta_cmd
        .args([
            "metadata",
            "--format",
            "{{playerName}}\t{{artist}}\t{{title}}\t{{status}}\t{{mpris:artUrl}}\t{{mpris:length}}\t{{position}}",
        ])
        .output()
        && out.status.success()
    {
        let raw = String::from_utf8_lossy(&out.stdout);
        let line = raw.trim_end_matches(&['\r', '\n'][..]);
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= 4 {
            ex.media_player = parts[0].trim().to_string();
            ex.media_artist = parts[1].trim().to_string();
            ex.media_title = parts[2].trim().to_string();
            ex.media_playing = parts[3].trim().eq_ignore_ascii_case("playing");
            if let Some(art_url) = parts.get(4) {
                ex.media_art_path = cache_album_art(art_url);
            }
            if let Some(len_us) = parts.get(5).and_then(|s| s.trim().parse::<u64>().ok()) {
                ex.media_len_secs = len_us / 1_000_000;
            }
            if let Some(pos_us) = parts.get(6).and_then(|s| s.trim().parse::<u64>().ok()) {
                ex.media_pos_secs = pos_us / 1_000_000;
            }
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

    let (rec_on, rec_secs, caff_on, nl_on) = detect_runtime_procs();
    ex.recording = rec_on;
    ex.recording_secs = rec_secs;
    ex.caffeine_on = caff_on;
    ex.night_light_on = nl_on;

    // Cache Wi-Fi & Bluetooth CLI probes for 10s so background refreshes stay ultra-light (<1% CPU).
    type NetCacheSlot = (std::time::Instant, bool, String, u8, bool);
    static NET_CACHE: std::sync::Mutex<Option<NetCacheSlot>> = std::sync::Mutex::new(None);
    let now_inst = std::time::Instant::now();
    let cached_net = NET_CACHE.lock().ok().and_then(|g| {
        g.as_ref().and_then(|(ts, w, ssid, sig, bt)| {
            if now_inst.saturating_duration_since(*ts) < std::time::Duration::from_secs(10) {
                Some((*w, ssid.clone(), *sig, *bt))
            } else {
                None
            }
        })
    });
    if let Some((w, ssid, sig, bt)) = cached_net {
        ex.wifi_on = w;
        ex.wifi_ssid = ssid;
        ex.wifi_signal = sig;
        ex.bt_on = bt;
    } else {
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
        if let Some(bt) = run_cmd("bluetoothctl", &["show"]) {
            ex.bt_on = bt.lines().any(|l| l.trim() == "Powered: yes");
        }
        if let Ok(mut g) = NET_CACHE.lock() {
            *g = Some((
                now_inst,
                ex.wifi_on,
                ex.wifi_ssid.clone(),
                ex.wifi_signal,
                ex.bt_on,
            ));
        }
    }

    read_cached_weather(&mut ex);

    // Zero-sleep CPU% delta across calls & RAM GB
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
    let (rp, used, total) = read_ram_stats();
    ex.ram_pct = rp;
    ex.mem_used_gb = used;
    ex.mem_total_gb = total;

    ex
}
