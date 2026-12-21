use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use std::fs;
use std::path::Path;
use wibu_proto::{
    BacklightInfo, BatteryThresholds, KeyboardInfo, LaptopStatus, PowerSupplyInfo, TelemetryInfo,
    WebcamInfo,
};
use zbus::{Connection, OwnedVariant, Variant};

const TCC_BUS: &str = "com.tuxedocomputers.tccd";
const TCC_PATH: &str = "/com/tuxedocomputers/tccd";
const PPD_BUS: &str = "net.hadess.PowerProfiles";
const PPD_PATH: &str = "/net/hadess/PowerProfiles";

fn read_text(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn read_i64(path: impl AsRef<Path>, default: i64) -> i64 {
    read_text(path).parse::<i64>().unwrap_or(default)
}

pub fn read_backlight() -> BacklightInfo {
    let Ok(entries) = fs::read_dir("/sys/class/backlight") else {
        return BacklightInfo::default();
    };
    let mut dirs: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    dirs.sort();
    let Some(bp) = dirs.first() else {
        return BacklightInfo::default();
    };
    let cur = read_i64(bp.join("brightness"), 0);
    let max = read_i64(bp.join("max_brightness"), 100).max(1);
    BacklightInfo {
        available: true,
        percent: ((cur as f64) * 100.0 / (max as f64)).round() as i64,
    }
}

pub fn read_power_supply() -> PowerSupplyInfo {
    let mut ac_online = false;
    let mut bat_cap = -1;
    let mut bat_status = String::from("Unknown");
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        let mut paths: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        paths.sort();
        for p in &paths {
            if read_i64(p.join("online"), 0) == 1 {
                ac_online = true;
            }
            if let Some(name) = p.file_name().and_then(|n| n.to_str())
                && name.starts_with("BAT")
                && bat_cap < 0
            {
                bat_cap = read_i64(p.join("capacity"), -1);
                let st = read_text(p.join("status"));
                if !st.is_empty() {
                    bat_status = st;
                }
            }
        }
    }
    PowerSupplyInfo {
        ac_online,
        battery_capacity: bat_cap,
        battery_status: bat_status,
    }
}

pub fn classify_fan_mode(active_prof: &Value) -> String {
    let pid = active_prof.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let fan = active_prof.get("fan").unwrap_or(&Value::Null);
    let fp = fan.get("fanProfile").and_then(|v| v.as_str()).unwrap_or("Balanced");
    let min_sp = fan.get("minimumFanspeed").and_then(|v| v.as_i64()).unwrap_or(0);
    if pid == "__max_fan_profile__" || min_sp >= 95 {
        return "max".into();
    }
    if pid == "__legacy_powersave_extreme__" || fp.eq_ignore_ascii_case("silent") {
        return "silent".into();
    }
    if pid == "__battery_custom_profile__"
        || pid == "__legacy_cool_and_breezy__"
        || fp.eq_ignore_ascii_case("quiet")
    {
        return "quiet".into();
    }
    "balanced".into()
}

pub fn classify_power_mode(ppd_profile: &str, active_prof: &Value) -> String {
    let pid = active_prof.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let odm = active_prof
        .get("odmProfile")
        .and_then(|v| v.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if ppd_profile == "power-saver" || pid == "__battery_custom_profile__" || odm == "power_saving"
    {
        return "battery".into();
    }
    if ppd_profile == "performance" {
        return "performance".into();
    }
    "balanced".into()
}

fn extract_metric(entry: &Value, key: &str) -> i64 {
    entry
        .get(key)
        .and_then(|b| b.get("data"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
        .round() as i64
}

async fn tcc_call_string(conn: &Connection, method: &str) -> Result<String> {
    let msg = conn
        .call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), method, &())
        .await?;
    Ok(msg.body().deserialize::<String>()?)
}

async fn tcc_call_bool(conn: &Connection, method: &str) -> Result<bool> {
    let msg = conn
        .call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), method, &())
        .await?;
    Ok(msg.body().deserialize::<bool>()?)
}

async fn tcc_call_i32(conn: &Connection, method: &str) -> Result<i32> {
    let msg = conn
        .call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), method, &())
        .await?;
    Ok(msg.body().deserialize::<i32>()?)
}

async fn get_ppd_profile(conn: &Connection) -> String {
    let Ok(msg) = conn
        .call_method(
            Some(PPD_BUS),
            PPD_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(PPD_BUS, "ActiveProfile"),
        )
        .await
    else {
        return "balanced".into();
    };
    msg.body()
        .deserialize::<OwnedVariant>()
        .ok()
        .and_then(|v| String::try_from(v).ok())
        .unwrap_or_else(|| "balanced".into())
}

async fn set_ppd_profile(conn: &Connection, name: &str) -> bool {
    let val = Variant::from(name);
    if conn
        .call_method(
            Some(PPD_BUS),
            PPD_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Set",
            &(PPD_BUS, "ActiveProfile", val),
        )
        .await
        .is_ok()
    {
        return true;
    }
    tokio::process::Command::new("powerprofilesctl")
        .args(["set", name])
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

pub async fn gather_status() -> LaptopStatus {
    let epp = read_text("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference");
    let cur_max_khz = read_i64("/sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq", 0);
    let hw_max_khz = read_i64("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq", 0);
    let power_supply = read_power_supply();
    let backlight = read_backlight();

    let Ok(conn) = Connection::system().await else {
        return LaptopStatus {
            mode: "balanced".into(),
            ppd_profile: "balanced".into(),
            epp,
            fan_mode: "balanced".into(),
            power_supply,
            backlight,
            ..Default::default()
        };
    };

    let ppd_profile = get_ppd_profile(&conn).await;
    let Ok(active_str) = tcc_call_string(&conn, "GetActiveProfileJSON").await else {
        let mode = match ppd_profile.as_str() {
            "power-saver" => "battery",
            "performance" => "performance",
            _ => "balanced",
        };
        return LaptopStatus {
            tccd_available: false,
            mode: mode.into(),
            ppd_profile,
            epp,
            fan_mode: "balanced".into(),
            power_supply,
            backlight,
            ..Default::default()
        };
    };

    let active_prof: Value = serde_json::from_str(&active_str).unwrap_or(Value::Null);
    let tccd_version = tcc_call_string(&conn, "TccdVersion").await.unwrap_or_default();
    let fan_data: Value = serde_json::from_str(
        &tcc_call_string(&conn, "GetFanDataJSON").await.unwrap_or_default(),
    )
    .unwrap_or(Value::Null);
    let cpu_power: Value = serde_json::from_str(
        &tcc_call_string(&conn, "GetCpuPowerValuesJSON").await.unwrap_or_default(),
    )
    .unwrap_or(Value::Null);
    let dgpu_info: Value = serde_json::from_str(
        &tcc_call_string(&conn, "GetDGpuInfoValuesJSON").await.unwrap_or_default(),
    )
    .unwrap_or(Value::Null);
    let kbd_caps: Value = serde_json::from_str(
        &tcc_call_string(&conn, "GetKeyboardCapabilitiesJSON").await.unwrap_or_default(),
    )
    .unwrap_or(Value::Null);
    let kbd_states: Value = serde_json::from_str(
        &tcc_call_string(&conn, "GetKeyboardStatesJSON").await.unwrap_or_default(),
    )
    .unwrap_or(Value::Null);
    let kbd = kbd_states.as_array().and_then(|a| a.first()).unwrap_or(&Value::Null);

    let fn_supported = tcc_call_bool(&conn, "GetFnLockSupported").await.unwrap_or(false);
    let fn_lock = if fn_supported {
        tcc_call_bool(&conn, "GetFnLockStatus").await.unwrap_or(false)
    } else {
        false
    };
    let webcam_avail = tcc_call_bool(&conn, "WebcamSWAvailable").await.unwrap_or(false);
    let webcam_on = if webcam_avail {
        tcc_call_bool(&conn, "GetWebcamSWStatus").await.unwrap_or(false)
    } else {
        false
    };

    let charge_start = tcc_call_i32(&conn, "GetChargeStartThreshold").await.unwrap_or(70) as i64;
    let charge_end = tcc_call_i32(&conn, "GetChargeEndThreshold").await.unwrap_or(80) as i64;
    let start_choices: Vec<i64> = serde_json::from_str(
        &tcc_call_string(&conn, "GetChargeStartAvailableThresholds")
            .await
            .unwrap_or_else(|_| "[]".into()),
    )
    .unwrap_or_default();
    let end_choices: Vec<i64> = serde_json::from_str(
        &tcc_call_string(&conn, "GetChargeEndAvailableThresholds")
            .await
            .unwrap_or_else(|_| "[]".into()),
    )
    .unwrap_or_default();

    let cpu_block = fan_data.get("cpu").unwrap_or(&Value::Null);
    let gpu_block = fan_data.get("gpu1").unwrap_or(&Value::Null);
    let fan_cfg = active_prof.get("fan").unwrap_or(&Value::Null);

    let round1 = |x: f64| (x * 10.0).round() / 10.0;
    let round2 = |x: f64| (x * 100.0).round() / 100.0;

    LaptopStatus {
        tccd_available: true,
        tccd_version,
        mode: classify_power_mode(&ppd_profile, &active_prof),
        ppd_profile,
        epp,
        cpu_max_ghz: if cur_max_khz > 0 {
            round2(cur_max_khz as f64 / 1_000_000.0)
        } else {
            0.0
        },
        cpu_hw_max_ghz: if hw_max_khz > 0 {
            round2(hw_max_khz as f64 / 1_000_000.0)
        } else {
            0.0
        },
        active_profile_id: active_prof.get("id").and_then(|v| v.as_str()).unwrap_or("").into(),
        active_profile_name: active_prof.get("name").and_then(|v| v.as_str()).unwrap_or("").into(),
        odm_profile: active_prof
            .get("odmProfile")
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .into(),
        fan_mode: classify_fan_mode(&active_prof),
        fan_profile_name: fan_cfg
            .get("fanProfile")
            .and_then(|v| v.as_str())
            .unwrap_or("Balanced")
            .into(),
        fan_min_speed: fan_cfg.get("minimumFanspeed").and_then(|v| v.as_i64()).unwrap_or(0),
        telemetry: TelemetryInfo {
            cpu_temp: extract_metric(cpu_block, "temp"),
            cpu_fan: extract_metric(cpu_block, "speed"),
            cpu_power_w: round1(cpu_power.get("powerDraw").and_then(|v| v.as_f64()).unwrap_or(0.0)),
            cpu_max_w: cpu_power
                .get("maxPowerLimit")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as i64,
            gpu_temp: extract_metric(gpu_block, "temp"),
            gpu_fan: extract_metric(gpu_block, "speed"),
            gpu_power_w: round1(dgpu_info.get("powerDraw").and_then(|v| v.as_f64()).unwrap_or(0.0)),
            gpu_max_w: dgpu_info
                .get("enforcedPowerLimit")
                .or_else(|| dgpu_info.get("maxPowerLimit"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as i64,
            gpu_clock_mhz: dgpu_info.get("coreFrequency").and_then(|v| v.as_i64()).unwrap_or(0),
            gpu_max_clock_mhz: dgpu_info
                .get("maxCoreFrequency")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
        },
        keyboard: KeyboardInfo {
            available: !kbd_caps.as_object().map(|m| m.is_empty()).unwrap_or(true),
            max_brightness: kbd_caps.get("maxBrightness").and_then(|v| v.as_i64()).unwrap_or(255),
            brightness: kbd.get("brightness").and_then(|v| v.as_i64()).unwrap_or(0),
            red: kbd.get("red").and_then(|v| v.as_i64()).unwrap_or(255),
            green: kbd.get("green").and_then(|v| v.as_i64()).unwrap_or(255),
            blue: kbd.get("blue").and_then(|v| v.as_i64()).unwrap_or(255),
            mode: kbd.get("mode").and_then(|v| v.as_i64()).unwrap_or(0),
            fn_lock_supported: fn_supported,
            fn_lock,
        },
        battery: BatteryThresholds {
            charge_start,
            charge_end,
            start_choices,
            end_choices,
        },
        webcam: WebcamInfo {
            available: webcam_avail,
            enabled: webcam_on,
        },
        power_supply,
        backlight,
    }
}

pub async fn set_mode(mode: &str) -> Result<LaptopStatus> {
    let conn = Connection::system().await.context("system dbus")?;
    match mode.trim().to_ascii_lowercase().as_str() {
        "performance" => {
            set_ppd_profile(&conn, "performance").await;
            let cur_str = tcc_call_string(&conn, "GetActiveProfileJSON").await?;
            let cur: Value = serde_json::from_str(&cur_str).unwrap_or(Value::Null);
            let target_id = if classify_fan_mode(&cur) == "max" {
                "__max_fan_profile__"
            } else {
                "__default_custom_profile__"
            };
            conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetTempProfileById", &(target_id,))
                .await?;
        }
        "balanced" => {
            set_ppd_profile(&conn, "balanced").await;
            conn.call_method(
                Some(TCC_BUS),
                TCC_PATH,
                Some(TCC_BUS),
                "SetTempProfileById",
                &("__default_custom_profile__",),
            )
            .await?;
        }
        "battery" | "saver" | "power-saver" => {
            set_ppd_profile(&conn, "power-saver").await;
            conn.call_method(
                Some(TCC_BUS),
                TCC_PATH,
                Some(TCC_BUS),
                "SetTempProfileById",
                &("__battery_custom_profile__",),
            )
            .await?;
        }
        other => return Err(anyhow!("Unknown mode: {other}")),
    }
    Ok(gather_status().await)
}

pub async fn set_fan(fan_mode: &str) -> Result<LaptopStatus> {
    let conn = Connection::system().await.context("system dbus")?;
    let target_id = match fan_mode.trim().to_ascii_lowercase().as_str() {
        "balanced" => "__default_custom_profile__",
        "quiet" => "__legacy_cool_and_breezy__",
        "silent" => "__legacy_powersave_extreme__",
        "max" => "__max_fan_profile__",
        other => return Err(anyhow!("Unknown fan mode: {other}")),
    };
    conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetTempProfileById", &(target_id,))
        .await?;
    Ok(gather_status().await)
}

pub async fn set_kbd(brightness: u8, r: u8, g: u8, b: u8) -> Result<LaptopStatus> {
    let conn = Connection::system().await.context("system dbus")?;
    let payload = serde_json::json!([{
        "mode": 0,
        "brightness": brightness,
        "red": r,
        "green": g,
        "blue": b
    }])
    .to_string();
    conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetKeyboardStatesJSON", &(payload,))
        .await?;
    Ok(gather_status().await)
}

pub async fn set_fn_lock(enabled: bool) -> Result<LaptopStatus> {
    let conn = Connection::system().await.context("system dbus")?;
    conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetFnLockStatus", &(enabled,))
        .await?;
    Ok(gather_status().await)
}

pub async fn set_webcam(enabled: bool) -> Result<LaptopStatus> {
    let conn = Connection::system().await.context("system dbus")?;
    conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetWebcamSWStatus", &(enabled,))
        .await?;
    Ok(gather_status().await)
}

pub fn pick_charge_thresholds(start: i32, end: i32, s_choices: &[i32], e_choices: &[i32]) -> (i32, i32) {
    let e = if e_choices.is_empty() || e_choices.contains(&end) {
        end
    } else {
        e_choices.iter().min_by_key(|x| (**x - end).abs()).copied().unwrap_or(end)
    };
    let valid_starts: Vec<i32> = s_choices.iter().copied().filter(|&x| x < e).collect();
    let pool = if valid_starts.is_empty() { s_choices } else { &valid_starts };
    let mut s = if pool.is_empty() || pool.contains(&start) {
        start
    } else {
        pool.iter().min_by_key(|x| (**x - start).abs()).copied().unwrap_or(start)
    };
    if !pool.is_empty() && s >= e {
        s = pool[0];
    }
    (s, e)
}

pub async fn set_charge(start: u8, end: u8) -> Result<LaptopStatus> {
    let conn = Connection::system().await.context("system dbus")?;
    let mut s_choices: Vec<i32> = serde_json::from_str(
        &tcc_call_string(&conn, "GetChargeStartAvailableThresholds")
            .await
            .unwrap_or_else(|_| "[]".into()),
    )
    .unwrap_or_default();
    let mut e_choices: Vec<i32> = serde_json::from_str(
        &tcc_call_string(&conn, "GetChargeEndAvailableThresholds")
            .await
            .unwrap_or_else(|_| "[]".into()),
    )
    .unwrap_or_default();
    s_choices.sort();
    e_choices.sort();
    let (s, e) = pick_charge_thresholds(start as i32, end as i32, &s_choices, &e_choices);
    let cur_start = tcc_call_i32(&conn, "GetChargeStartThreshold").await.unwrap_or(70);
    let cur_end = tcc_call_i32(&conn, "GetChargeEndThreshold").await.unwrap_or(80);
    if s < cur_start {
        conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetChargeStartThreshold", &(s,))
            .await?;
        conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetChargeEndThreshold", &(e,))
            .await?;
    } else if e > cur_end {
        conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetChargeEndThreshold", &(e,))
            .await?;
        conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetChargeStartThreshold", &(s,))
            .await?;
    } else {
        conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetChargeStartThreshold", &(s,))
            .await?;
        conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetChargeEndThreshold", &(e,))
            .await?;
    }
    Ok(gather_status().await)
}

pub async fn set_brightness(percent: u8) -> Result<LaptopStatus> {
    let pct = percent.clamp(5, 100);
    // Try systemd-logind SetBrightness directly over System D-Bus first (no subprocess).
    let mut done = false;
    if let Ok(entries) = fs::read_dir("/sys/class/backlight") {
        let mut dirs: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        dirs.sort();
        if let Some(bp) = dirs.first()
            && let Some(dev_name) = bp.file_name().and_then(|n| n.to_str())
        {
            let max = read_i64(bp.join("max_brightness"), 100).max(1);
            let raw = ((pct as f64) / 100.0 * (max as f64)).round() as u32;
            if let Ok(conn) = Connection::system().await
                && conn
                    .call_method(
                        Some("org.freedesktop.login1"),
                        "/org/freedesktop/login1/session/auto",
                        Some("org.freedesktop.login1.Session"),
                        "SetBrightness",
                        &("backlight", dev_name, raw),
                    )
                    .await
                    .is_ok()
            {
                done = true;
            }
        }
    }
    if !done {
        let _ = tokio::process::Command::new("brightnessctl")
            .args(["set", &format!("{pct}%")])
            .output()
            .await;
    }
    Ok(gather_status().await)
}

/// Holds a `systemd-logind` `handle-power-key` block inhibitor over System D-Bus
/// for the lifetime of `wibud`.
///
/// With Niri's `disable-power-key-handling` enabled (so Niri forwards `XF86PowerOff`
/// to the Wibu Power Deck keybind instead of auto-suspending), `systemd-logind` would
/// otherwise power off the machine immediately on a short press of the physical power
/// button. Keeping the returned pipe FD open suppresses logind's short-press poweroff
/// while preserving hardware long-press and automatically releasing if `wibud` exits.
pub async fn run_power_key_inhibitor() {
    use std::time::Duration;
    use zbus::OwnedFd;
    use zbus::names::BusName;

    let mut held_fd: Option<OwnedFd> = None;
    let mut held_owner: Option<String> = None;

    loop {
        if let Ok(conn) = Connection::system().await {
            let cur_owner = if let Ok(proxy) = zbus::fdo::DBusProxy::new(&conn).await
                && let Ok(bn) = BusName::try_from("org.freedesktop.login1")
            {
                proxy.get_name_owner(bn).await.ok().map(|o| o.to_string())
            } else {
                None
            };

            let need_acquire = held_fd.is_none()
                || (cur_owner.is_some() && cur_owner != held_owner);

            if need_acquire
                && let Ok(reply) = conn
                    .call_method(
                        Some("org.freedesktop.login1"),
                        "/org/freedesktop/login1",
                        Some("org.freedesktop.login1.Manager"),
                        "Inhibit",
                        &(
                            "handle-power-key",
                            "Wibu-Shell",
                            "Power key opens Wibu Power Deck",
                            "block",
                        ),
                    )
                    .await
                && let Ok(fd) = reply.body().deserialize::<OwnedFd>()
            {
                held_fd = Some(fd);
                held_owner = cur_owner;
            }
        }

        let wait = if held_fd.is_some() {
            Duration::from_secs(30)
        } else {
            Duration::from_secs(3)
        };
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_modes_accurately() {
        let p = serde_json::json!({ "id": "__max_fan_profile__", "fan": { "fanProfile": "Max", "minimumFanspeed": 100 } });
        assert_eq!(classify_fan_mode(&p), "max");
        assert_eq!(classify_power_mode("performance", &p), "performance");

        let bat = serde_json::json!({ "id": "__battery_custom_profile__", "odmProfile": { "name": "power_saving" }, "fan": { "fanProfile": "Quiet" } });
        assert_eq!(classify_fan_mode(&bat), "quiet");
        assert_eq!(classify_power_mode("balanced", &bat), "battery");
    }

    #[test]
    fn picks_valid_charge_threshold_pair() {
        let (s, e) = pick_charge_thresholds(80, 80, &[40, 50, 60, 70, 80], &[60, 70, 80, 90, 100]);
        assert!(s < e);
        assert_eq!(e, 80);
    }
}
