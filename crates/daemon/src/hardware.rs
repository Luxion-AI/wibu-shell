use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use std::fs;
use std::path::Path;
use wibu_proto::{
    BacklightInfo, BatteryThresholds, KeyboardInfo, LaptopStatus, PowerSupplyInfo, RaplInfo,
    TelemetryInfo, WebcamInfo,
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

fn webcam_state_path() -> std::path::PathBuf {
    let base = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    Path::new(&base).join("wibu-webcam-usb.state")
}

fn find_usb_webcam_dir() -> Option<std::path::PathBuf> {
    let usb_root = Path::new("/sys/bus/usb/devices");
    let state_file = webcam_state_path();

    // 1. Live detection via USB Video Class interface (0e)
    if let Ok(entries) = fs::read_dir(usb_root) {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();

        for name in &names {
            if !name.contains(':') {
                continue;
            }
            let cls = read_text(usb_root.join(name).join("bInterfaceClass"));
            if cls == "0e"
                && let Some(dev_name) = name.split(':').next()
            {
                let dev_dir = usb_root.join(dev_name);
                if dev_dir.join("authorized").exists() {
                    let vid = read_text(dev_dir.join("idVendor"));
                    let pid = read_text(dev_dir.join("idProduct"));
                    let _ = fs::write(&state_file, format!("{dev_name} {vid}:{pid}\n"));
                    return Some(dev_dir);
                }
            }
        }

        // 2. Fallback when webcam is currently unauthorized (interfaces disappear):
        //    match cached device name & vid:pid so it can always be re-enabled.
        if let Ok(cached) = fs::read_to_string(&state_file) {
            let mut parts = cached.split_whitespace();
            if let (Some(dev_name), Some(vp)) = (parts.next(), parts.next()) {
                let dev_dir = usb_root.join(dev_name);
                let cur_vp = format!(
                    "{}:{}",
                    read_text(dev_dir.join("idVendor")),
                    read_text(dev_dir.join("idProduct"))
                );
                if dev_dir.join("authorized").exists() && cur_vp == vp {
                    return Some(dev_dir);
                }
            }
        }

        // 3. Last-resort fallback by USB product string when disabled before caching
        for name in &names {
            if name.contains(':') || name.starts_with("usb") {
                continue;
            }
            let dev_dir = usb_root.join(name);
            let prod = read_text(dev_dir.join("product")).to_ascii_lowercase();
            if (prod.contains("camera") || prod.contains("webcam"))
                && dev_dir.join("authorized").exists()
            {
                return Some(dev_dir);
            }
        }
    }
    None
}

struct NvidiaTelemetry {
    temp: Option<i64>,
    power_w: Option<f64>,
    clock_mhz: Option<i64>,
    max_clock_mhz: Option<i64>,
}

/// Non-intrusive check for whether an Optimus NVIDIA dGPU is currently awake (`D0` / `active`)
/// so `gather_status()` NEVER wakes a suspended RTX dGPU from D3cold!
fn nvidia_dgpu_is_awake() -> bool {
    let Ok(rd) = fs::read_dir("/sys/bus/pci/devices") else {
        return false;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let vendor = fs::read_to_string(p.join("vendor")).unwrap_or_default();
        if vendor.trim().eq_ignore_ascii_case("0x10de") {
            let class = fs::read_to_string(p.join("class")).unwrap_or_default();
            if class.trim().starts_with("0x030") {
                let status = fs::read_to_string(p.join("power/runtime_status"))
                    .unwrap_or_else(|_| "active".into());
                if status.trim() == "active" {
                    return true;
                }
            }
        }
    }
    false
}

fn query_nvidia_smi_telemetry() -> Option<NvidiaTelemetry> {
    let out = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=temperature.gpu,power.draw,clocks.current.graphics,clocks.max.graphics",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_string();
    let mut parts = line.split(',').map(|s| s.trim());
    let temp = parts
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|&v| v > 0.0 && v < 120.0)
        .map(|v| v.round() as i64);
    // Guard against bogus idle readings (e.g. 590 W on RTX 4050 Mobile)
    let power_w = parts
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|&v| v > 0.0 && v < 200.0);
    let clock_mhz = parts
        .next()
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|&v| v >= 0);
    let max_clock_mhz = parts
        .next()
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|&v| v > 0);
    Some(NvidiaTelemetry {
        temp,
        power_w,
        clock_mhz,
        max_clock_mhz,
    })
}

fn read_usb_webcam_status() -> Option<(std::path::PathBuf, bool)> {
    let dev_dir = find_usb_webcam_dir()?;
    let auth = read_text(dev_dir.join("authorized"));
    let enabled = match auth.as_str() {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    Some((dev_dir, enabled))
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
    if matches!(pid, "__max_fan_profile__" | "__balanced_max_fan__" | "__battery_max_fan__")
        || min_sp >= 95
    {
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
    if matches!(pid, "__battery_custom_profile__" | "__battery_max_fan__")
        || odm == "power_saving"
    {
        return "battery".into();
    }
    if matches!(pid, "__max_fan_profile__" | "__performance_custom_profile__") {
        return "performance".into();
    }
    if matches!(pid, "__default_custom_profile__" | "__balanced_max_fan__") {
        return "balanced".into();
    }
    if odm == "performance" {
        return "performance".into();
    }
    if ppd_profile == "power-saver" {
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

const RAPL_BASES: [&str; 2] = [
    "/sys/class/powercap/intel-rapl:0",
    "/sys/class/powercap/intel-rapl-mmio:0",
];

fn rapl_config_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    base.join("wibu-shell/rapl.conf")
}

fn webcam_pref_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    base.join("wibu-shell/webcam.pref")
}

fn save_webcam_pref(enabled: bool) {
    let p = webcam_pref_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&p, if enabled { "on\n" } else { "off\n" });
}

fn enforce_webcam_pref() {
    let pref = read_text(webcam_pref_path());
    if pref != "off" {
        return;
    }
    if let Some((dev_dir, enabled)) = read_usb_webcam_status()
        && enabled
    {
        let _ = fs::write(dev_dir.join("authorized"), "0");
    }
}

fn spawn_webcam_reapply() {
    if read_text(webcam_pref_path()) != "off" {
        return;
    }
    tokio::spawn(async {
        use std::time::Duration;
        for secs in [1, 2] {
            tokio::time::sleep(Duration::from_secs(secs)).await;
            enforce_webcam_pref();
        }
    });
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct RaplEntry {
    pl1_w: u8,
    pl2_w: u8,
    tau_s: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct RaplPlan {
    global: Option<RaplEntry>,
    per_mode: std::collections::HashMap<String, RaplEntry>,
}

impl RaplPlan {
    fn for_mode(&self, mode: &str) -> Option<&RaplEntry> {
        let k = mode.trim().to_ascii_lowercase();
        let norm = match k.as_str() {
            "saver" | "power-saver" | "battery" => "battery",
            "perf" | "performance" => "performance",
            "balanced" => "balanced",
            _ => k.as_str(),
        };
        self.per_mode.get(norm).or(self.global.as_ref())
    }

    fn render(&self) -> String {
        let fmt = |e: &RaplEntry| match e.tau_s {
            Some(t) => format!("{} {} {t}", e.pl1_w, e.pl2_w),
            None => format!("{} {}", e.pl1_w, e.pl2_w),
        };
        let mut lines = Vec::new();
        if let Some(ref g) = self.global {
            lines.push(fmt(g));
        }
        let mut keys: Vec<&String> = self.per_mode.keys().collect();
        keys.sort();
        for k in keys {
            if let Some(e) = self.per_mode.get(k) {
                lines.push(format!("{k}={}", fmt(e)));
            }
        }
        let mut out = lines.join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }
}

fn parse_rapl_entry(raw: &str) -> Option<RaplEntry> {
    let mut parts = raw.split_whitespace();
    let pl1 = parts.next()?.parse::<u8>().ok()?;
    let pl2 = parts.next()?.parse::<u8>().ok()?;
    let tau_s = match parts.next() {
        Some(t) => {
            let v = t.parse::<u8>().ok()?;
            if !(1..=120).contains(&v) {
                return None;
            }
            Some(v)
        }
        None => None,
    };
    if (15..=65).contains(&pl1) && (pl1..=115).contains(&pl2) {
        Some(RaplEntry {
            pl1_w: pl1,
            pl2_w: pl2,
            tau_s,
        })
    } else {
        None
    }
}

fn parse_rapl_plan(raw: &str) -> RaplPlan {
    let mut plan = RaplPlan::default();
    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = s.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let norm = match key.as_str() {
                "global" | "default" => "global",
                "saver" | "power-saver" | "battery" => "battery",
                "perf" | "performance" => "performance",
                "balanced" => "balanced",
                _ => continue,
            };
            if let Some(e) = parse_rapl_entry(v.trim()) {
                if norm == "global" {
                    plan.global = Some(e);
                } else {
                    plan.per_mode.insert(norm.into(), e);
                }
            }
        } else if let Some(e) = parse_rapl_entry(s) {
            plan.global = Some(e);
        }
    }
    plan
}

#[cfg(test)]
fn parse_rapl_conf(raw: &str) -> Option<(u8, u8)> {
    let plan = parse_rapl_plan(raw);
    plan.global.map(|e| (e.pl1_w, e.pl2_w))
}

fn current_tcc_mode_sync() -> Option<String> {
    let out = std::process::Command::new("busctl")
        .args([
            "--system",
            "call",
            TCC_BUS,
            TCC_PATH,
            TCC_BUS,
            "GetActiveProfileJSON",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    // Extract JSON string payload from busctl `s "..."` output
    let txt = String::from_utf8_lossy(&out.stdout);
    let inner = txt.trim().strip_prefix("s \"")?.strip_suffix('"')?;
    let unesc = inner.replace("\\\"", "\"").replace("\\\\", "\\");
    let v: Value = serde_json::from_str(&unesc).ok()?;
    Some(classify_power_mode("", &v))
}

fn enforce_rapl_pref() {
    let Ok(raw) = fs::read_to_string(rapl_config_path()) else {
        return;
    };
    let plan = parse_rapl_plan(&raw);
    let entry = if plan.per_mode.is_empty() {
        plan.global.as_ref()
    } else {
        let mode = current_tcc_mode_sync().unwrap_or_else(|| "balanced".into());
        plan.for_mode(&mode)
    };
    if let Some(e) = entry
        && !rapl_all_bases_match(e.pl1_w, e.pl2_w, e.tau_s)
    {
        let _ = apply_rapl_raw(e.pl1_w, e.pl2_w, e.tau_s);
    }
}

fn spawn_rapl_reapply() {
    if !rapl_config_path().is_file() {
        return;
    }
    tokio::spawn(async {
        use std::time::Duration;
        for secs in [1, 2, 4] {
            tokio::time::sleep(Duration::from_secs(secs)).await;
            enforce_rapl_pref();
        }
    });
}

// Superseded by parse_rapl_plan above (retained helper kept directly in parse_rapl_plan block)

pub fn read_rapl() -> RaplInfo {
    let mut found_any = false;
    let mut all_writable = true;
    let mut max_pl1_w = 0i64;
    let mut max_pl2_w = 0i64;
    let mut max_tau_s = 0u8;
    let mut tau_writable = false;
    for base_str in RAPL_BASES {
        let base = Path::new(base_str);
        let p0 = base.join("constraint_0_power_limit_uw");
        let p1 = base.join("constraint_1_power_limit_uw");
        let tw0 = base.join("constraint_0_time_window_us");
        if !p0.exists() {
            continue;
        }
        found_any = true;
        let pl1 = (read_i64(&p0, 0) as f64 / 1_000_000.0).round() as i64;
        let pl2 = (read_i64(&p1, 0) as f64 / 1_000_000.0).round() as i64;
        if tw0.exists() {
            let ts = (read_i64(&tw0, 0) as f64 / 1_000_000.0).round().clamp(0.0, 255.0) as u8;
            max_tau_s = max_tau_s.max(ts);
            if fs::OpenOptions::new().write(true).open(&tw0).is_ok() {
                tau_writable = true;
            }
        }
        // Report the highest active limit across MSR & MMIO so silent MMIO drift is never hidden!
        max_pl1_w = max_pl1_w.max(pl1);
        max_pl2_w = max_pl2_w.max(pl2);
        let w_ok = fs::OpenOptions::new().write(true).open(&p0).is_ok()
            && (!p1.exists() || fs::OpenOptions::new().write(true).open(&p1).is_ok());
        all_writable &= w_ok;
    }
    if !found_any {
        return RaplInfo::default();
    }
    RaplInfo {
        available: max_pl1_w > 0 || max_pl2_w > 0,
        writable: all_writable,
        pl1_w: max_pl1_w,
        pl2_w: max_pl2_w,
        tau_s: max_tau_s,
        tau_writable,
    }
}

fn rapl_all_bases_match(pl1_w: u8, pl2_w: u8, tau_s: Option<u8>) -> bool {
    let mut checked = false;
    for base_str in RAPL_BASES {
        let base = Path::new(base_str);
        let p0 = base.join("constraint_0_power_limit_uw");
        let p1 = base.join("constraint_1_power_limit_uw");
        let tw0 = base.join("constraint_0_time_window_us");
        if p0.exists() {
            checked = true;
            let cur0 = (read_i64(&p0, 0) as f64 / 1_000_000.0).round() as i64;
            if cur0 != i64::from(pl1_w) {
                return false;
            }
        }
        if p1.exists() {
            checked = true;
            let cur1 = (read_i64(&p1, 0) as f64 / 1_000_000.0).round() as i64;
            if cur1 != i64::from(pl2_w) {
                return false;
            }
        }
        if let Some(t) = tau_s
            && tw0.exists()
            && fs::OpenOptions::new().write(true).open(&tw0).is_ok()
        {
            let cur_t = (read_i64(&tw0, 0) as f64 / 1_000_000.0).round() as i64;
            if (cur_t - i64::from(t)).abs() > 2 {
                return false;
            }
        }
    }
    checked
}

fn apply_rapl_raw(pl1_w: u8, pl2_w: u8, tau_s: Option<u8>) -> Result<()> {
    if !(15..=65).contains(&pl1_w) || !(pl1_w..=115).contains(&pl2_w) {
        return Err(anyhow!(
            "Safe range for i5-12450H: PL1 15..65 W and PL2 PL1..115 W"
        ));
    }
    if let Some(t) = tau_s
        && !(1..=120).contains(&t)
    {
        return Err(anyhow!("Safe tau time window: 1..120 seconds"));
    }
    let pl1_uw = (u64::from(pl1_w) * 1_000_000).to_string();
    let pl2_uw = (u64::from(pl2_w) * 1_000_000).to_string();
    let tau_us = tau_s.map(|t| (u64::from(t) * 1_000_000).to_string());
    let mut wrote_any = false;
    let mut last_err = None;
    for base in RAPL_BASES {
        let p0 = Path::new(base).join("constraint_0_power_limit_uw");
        let p1 = Path::new(base).join("constraint_1_power_limit_uw");
        let tw0 = Path::new(base).join("constraint_0_time_window_us");
        if p0.exists() {
            match fs::write(&p0, &pl1_uw) {
                Ok(()) => wrote_any = true,
                Err(e) => last_err = Some(e),
            }
        }
        if p1.exists() {
            match fs::write(&p1, &pl2_uw) {
                Ok(()) => wrote_any = true,
                Err(e) => last_err = Some(e),
            }
        }
        if let Some(ref ts) = tau_us
            && tw0.exists()
        {
            // Optional: ignore permission error if udev rule does not expose time_window_us
            let _ = fs::write(&tw0, ts);
        }
    }
    if !wrote_any {
        return Err(anyhow!(
            "RAPL write access not enabled ({}). Run once: sudo ~/.local/bin/gaming-system-setup.sh",
            last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "permission denied".into())
        ));
    }
    Ok(())
}

pub async fn set_power_limit(pl1_w: u8, pl2_w: u8) -> Result<LaptopStatus> {
    set_power_limit_for_mode(None, pl1_w, pl2_w, None).await
}

pub async fn set_power_limit_for_mode(
    mode: Option<&str>,
    pl1_w: u8,
    pl2_w: u8,
    tau_s: Option<u8>,
) -> Result<LaptopStatus> {
    if !(15..=65).contains(&pl1_w) || !(pl1_w..=115).contains(&pl2_w) {
        return Err(anyhow!(
            "Safe range for i5-12450H: PL1 15..65 W and PL2 PL1..115 W"
        ));
    }
    if let Some(t) = tau_s
        && !(1..=120).contains(&t)
    {
        return Err(anyhow!("Safe tau time window: 1..120 seconds"));
    }

    let cfg = rapl_config_path();
    let mut plan = fs::read_to_string(&cfg)
        .map(|s| parse_rapl_plan(&s))
        .unwrap_or_default();
    let scope = mode
        .map(|m| m.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let new_entry = RaplEntry {
        pl1_w,
        pl2_w,
        tau_s,
    };
    let apply_now = match scope.as_str() {
        "" | "global" | "default" => {
            plan.global = Some(new_entry);
            true
        }
        "battery" | "saver" | "power-saver" => {
            plan.per_mode.insert("battery".into(), new_entry);
            current_tcc_mode_sync().as_deref() == Some("battery")
        }
        "balanced" => {
            plan.per_mode.insert("balanced".into(), new_entry);
            current_tcc_mode_sync().as_deref() == Some("balanced")
        }
        "performance" | "perf" => {
            plan.per_mode.insert("performance".into(), new_entry);
            current_tcc_mode_sync().as_deref() == Some("performance")
        }
        other => return Err(anyhow!("Unknown RAPL mode scope: {other}")),
    };
    if apply_now {
        apply_rapl_raw(pl1_w, pl2_w, tau_s)?;
    }
    if let Some(parent) = cfg.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&cfg, plan.render());
    Ok(gather_status().await)
}

pub async fn run_rapl_sync_loop() {
    use std::time::Duration;
    // Wait briefly so tccd/thermald finish boot initialization, then strictly enforce saved RAPL & webcam prefs.
    tokio::time::sleep(Duration::from_secs(2)).await;
    loop {
        enforce_rapl_pref();
        enforce_webcam_pref();
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

pub async fn gather_status() -> LaptopStatus {
    let epp = read_text("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference");
    let cur_max_khz = read_i64("/sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq", 0);
    let hw_max_khz = read_i64("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq", 0);
    let power_supply = read_power_supply();
    let backlight = read_backlight();
    let rapl = read_rapl();

    let Ok(conn) = Connection::system().await else {
        return LaptopStatus {
            mode: "balanced".into(),
            ppd_profile: "balanced".into(),
            epp,
            fan_mode: "balanced".into(),
            power_supply,
            backlight,
            rapl,
            ..Default::default()
        };
    };

    let Ok(active_str) = tcc_call_string(&conn, "GetActiveProfileJSON").await else {
        let ppd_profile = get_ppd_profile(&conn).await;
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
            rapl,
            ..Default::default()
        };
    };

    let active_prof: Value = serde_json::from_str(&active_str).unwrap_or(Value::Null);
    let mode = classify_power_mode("", &active_prof);
    let ppd_profile = match mode.as_str() {
        "battery" => "power-saver",
        "performance" => "performance",
        _ => "balanced",
    }
    .to_string();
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
    let (webcam_avail, webcam_on) = if let Some((_, enabled)) = read_usb_webcam_status() {
        (true, enabled)
    } else {
        let avail = tcc_call_bool(&conn, "WebcamSWAvailable").await.unwrap_or(false);
        let on = if avail {
            tcc_call_bool(&conn, "GetWebcamSWStatus").await.unwrap_or(false)
        } else {
            false
        };
        (avail, on)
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

    let mut gpu_temp = extract_metric(gpu_block, "temp");
    let mut gpu_power_w = round1(dgpu_info.get("powerDraw").and_then(|v| v.as_f64()).unwrap_or(0.0));
    let mut gpu_clock_mhz = dgpu_info.get("coreFrequency").and_then(|v| v.as_i64()).unwrap_or(0);
    let mut gpu_max_clock_mhz = dgpu_info
        .get("maxCoreFrequency")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    // Fallback to nvidia-smi ONLY when the dGPU is already awake (never wake a suspended Optimus dGPU!)
    if nvidia_dgpu_is_awake()
        && (gpu_clock_mhz < 0 || gpu_temp <= 20 || gpu_power_w < 0.0)
        && let Some(nv) = query_nvidia_smi_telemetry()
    {
        if let Some(t) = nv.temp
            && (gpu_temp <= 20 || gpu_clock_mhz < 0)
        {
            gpu_temp = t;
        }
        if let Some(p) = nv.power_w
            && gpu_power_w < 0.0
        {
            gpu_power_w = round1(p);
        }
        if let Some(c) = nv.clock_mhz
            && gpu_clock_mhz < 0
        {
            gpu_clock_mhz = c;
        }
        if let Some(mc) = nv.max_clock_mhz
            && gpu_max_clock_mhz <= 0
        {
            gpu_max_clock_mhz = mc;
        }
    }

    LaptopStatus {
        tccd_available: true,
        tccd_version,
        mode,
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
            gpu_temp,
            gpu_fan: extract_metric(gpu_block, "speed"),
            gpu_power_w,
            gpu_max_w: dgpu_info
                .get("enforcedPowerLimit")
                .or_else(|| dgpu_info.get("maxPowerLimit"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as i64,
            gpu_clock_mhz,
            gpu_max_clock_mhz,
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
        rapl,
    }
}

async fn has_custom_tcc_profile(conn: &Connection, id: &str) -> bool {
    let Ok(raw) = tcc_call_string(conn, "GetCustomProfilesJSON").await else {
        return false;
    };
    let Ok(list) = serde_json::from_str::<Vec<Value>>(&raw) else {
        return false;
    };
    list.iter()
        .any(|p| p.get("id").and_then(|v| v.as_str()) == Some(id))
}

pub async fn set_mode(mode: &str) -> Result<LaptopStatus> {
    let conn = Connection::system().await.context("system dbus")?;
    let active_res = tcc_call_string(&conn, "GetActiveProfileJSON").await;

    match mode.trim().to_ascii_lowercase().as_str() {
        "performance" => {
            if let Ok(cur_str) = active_res {
                let cur: Value = serde_json::from_str(&cur_str).unwrap_or(Value::Null);
                let target_id = if classify_fan_mode(&cur) == "max" {
                    "__max_fan_profile__"
                } else if has_custom_tcc_profile(&conn, "__performance_custom_profile__").await {
                    "__performance_custom_profile__"
                } else {
                    "__max_fan_profile__"
                };
                conn.call_method(
                    Some(TCC_BUS),
                    TCC_PATH,
                    Some(TCC_BUS),
                    "SetTempProfileById",
                    &(target_id,),
                )
                .await?;
            } else {
                set_ppd_profile(&conn, "performance").await;
            }
        }
        "balanced" => {
            if let Ok(cur_str) = active_res {
                let cur: Value = serde_json::from_str(&cur_str).unwrap_or(Value::Null);
                let cur_fan = classify_fan_mode(&cur);
                let target_id = if cur_fan == "max"
                    && has_custom_tcc_profile(&conn, "__balanced_max_fan__").await
                {
                    "__balanced_max_fan__"
                } else if cur_fan == "silent"
                    && has_custom_tcc_profile(&conn, "__silent_custom_profile__").await
                {
                    "__silent_custom_profile__"
                } else {
                    "__default_custom_profile__"
                };
                conn.call_method(
                    Some(TCC_BUS),
                    TCC_PATH,
                    Some(TCC_BUS),
                    "SetTempProfileById",
                    &(target_id,),
                )
                .await?;
            } else {
                set_ppd_profile(&conn, "balanced").await;
            }
        }
        "battery" | "saver" | "power-saver" => {
            if let Ok(cur_str) = active_res {
                let cur: Value = serde_json::from_str(&cur_str).unwrap_or(Value::Null);
                let cur_fan = classify_fan_mode(&cur);
                let target_id = if cur_fan == "max"
                    && has_custom_tcc_profile(&conn, "__battery_max_fan__").await
                {
                    "__battery_max_fan__"
                } else if cur_fan == "silent"
                    && has_custom_tcc_profile(&conn, "__silent_custom_profile__").await
                {
                    "__silent_custom_profile__"
                } else {
                    "__battery_custom_profile__"
                };
                conn.call_method(
                    Some(TCC_BUS),
                    TCC_PATH,
                    Some(TCC_BUS),
                    "SetTempProfileById",
                    &(target_id,),
                )
                .await?;
            } else {
                set_ppd_profile(&conn, "power-saver").await;
            }
        }
        other => return Err(anyhow!("Unknown mode: {other}")),
    }
    spawn_webcam_reapply();
    spawn_rapl_reapply();
    Ok(gather_status().await)
}

pub async fn set_fan(fan_mode: &str) -> Result<LaptopStatus> {
    let conn = Connection::system().await.context("system dbus")?;
    let cur: Value = tcc_call_string(&conn, "GetActiveProfileJSON")
        .await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let power_mode = classify_power_mode("", &cur);

    let target_id = match fan_mode.trim().to_ascii_lowercase().as_str() {
        "balanced" | "auto" => match power_mode.as_str() {
            "battery" => "__battery_custom_profile__",
            "performance" if has_custom_tcc_profile(&conn, "__performance_custom_profile__").await => {
                "__performance_custom_profile__"
            }
            _ => "__default_custom_profile__",
        },
        // Avoid legacy __legacy_cool_and_breezy__ which drops custom fan curves & ODM sync!
        "quiet" => "__battery_custom_profile__",
        "silent" => {
            if has_custom_tcc_profile(&conn, "__silent_custom_profile__").await {
                "__silent_custom_profile__"
            } else {
                // Avoid __legacy_powersave_extreme__ which locks CPU to 400 MHz
                "__battery_custom_profile__"
            }
        }
        "max" | "boost" => match power_mode.as_str() {
            "battery" if has_custom_tcc_profile(&conn, "__battery_max_fan__").await => {
                "__battery_max_fan__"
            }
            "balanced" if has_custom_tcc_profile(&conn, "__balanced_max_fan__").await => {
                "__balanced_max_fan__"
            }
            _ => "__max_fan_profile__",
        },
        other => return Err(anyhow!("Unknown fan mode: {other}")),
    };
    conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetTempProfileById", &(target_id,))
        .await?;
    spawn_webcam_reapply();
    spawn_rapl_reapply();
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
    let val = if enabled { "1" } else { "0" };

    // Preferred path: toggle real USB webcam device via sysfs `authorized`.
    // (tccd v3.2.0 does not expose a SetWebcamSWStatus D-Bus method.)
    if let Some(dev_dir) = find_usb_webcam_dir() {
        let auth_path = dev_dir.join("authorized");
        if fs::write(&auth_path, val).is_ok() {
            save_webcam_pref(enabled);
            return Ok(gather_status().await);
        }
        // Fallback: ask polkit once if udev rule granting video group write is not installed yet
        let auth_str = auth_path.to_string_lossy().into_owned();
        let status = tokio::process::Command::new("pkexec")
            .args([
                "sh",
                "-c",
                "printf '%s' \"$1\" > \"$2\"",
                "--",
                val,
                &auth_str,
            ])
            .status()
            .await
            .context("pkexec webcam toggle")?;
        if !status.success() {
            return Err(anyhow!(
                "Gagal mengubah status webcam (install udev rule via gaming-system-setup.sh untuk toggle tanpa password)"
            ));
        }
        save_webcam_pref(enabled);
        return Ok(gather_status().await);
    }

    // Fallback for older tccd versions that still expose SetWebcamSWStatus
    let conn = Connection::system().await.context("system dbus")?;
    conn.call_method(Some(TCC_BUS), TCC_PATH, Some(TCC_BUS), "SetWebcamSWStatus", &(enabled,))
        .await?;
    save_webcam_pref(enabled);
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
    let pct = percent.clamp(1, 100);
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

async fn acquire_sleep_delay_inhibitor(conn: &Connection) -> Option<zbus::OwnedFd> {
    let reply = conn
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &(
                "sleep",
                "Wibu-Shell",
                "Lock screen smoothly before suspend",
                "delay",
            ),
        )
        .await
        .ok()?;
    reply.body().deserialize::<zbus::OwnedFd>().ok()
}

fn is_wibu_lock_running() -> bool {
    std::process::Command::new("pgrep")
        .args(["-x", "wibu-lock"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Holds a systemd-logind `"sleep"` delay inhibitor so closing the lid or triggering
/// suspend ALWAYS launches `wibu-lock` cleanly before the system enters sleep.
pub async fn run_sleep_lock_watcher() {
    use futures_util::StreamExt;
    use std::time::Duration;

    loop {
        let Ok(conn) = Connection::system().await else {
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        };
        let Ok(proxy) = zbus::Proxy::new(
            &conn,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .await
        else {
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        };
        let Ok(mut stream) = proxy.receive_signal("PrepareForSleep").await else {
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        };

        let mut held_fd = acquire_sleep_delay_inhibitor(&conn).await;

        while let Some(sig) = stream.next().await {
            let going_to_sleep = sig.body().deserialize::<bool>().unwrap_or(false);
            if going_to_sleep {
                if !is_wibu_lock_running() {
                    let _ = std::process::Command::new("wibu-lock")
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                    // Give ext-session-lock-v1 time to lock compositor before suspend proceeds.
                    tokio::time::sleep(Duration::from_millis(380)).await;
                }
                held_fd = None;
            } else if held_fd.is_none() {
                held_fd = acquire_sleep_delay_inhibitor(&conn).await;
            }
        }

        tokio::time::sleep(Duration::from_secs(3)).await;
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

        let def_sticky = serde_json::json!({ "id": "__default_custom_profile__", "odmProfile": { "name": "performance" } });
        assert_eq!(classify_power_mode("", &def_sticky), "balanced");

        let perf = serde_json::json!({ "id": "__performance_custom_profile__", "odmProfile": { "name": "performance" } });
        assert_eq!(classify_power_mode("", &perf), "performance");

        let bal_max = serde_json::json!({ "id": "__balanced_max_fan__", "odmProfile": { "name": "entertainment" }, "fan": { "fanProfile": "Custom", "minimumFanspeed": 100 } });
        assert_eq!(classify_fan_mode(&bal_max), "max");
        assert_eq!(classify_power_mode("", &bal_max), "balanced");

        let bat_max = serde_json::json!({ "id": "__battery_max_fan__", "odmProfile": { "name": "power_saving" }, "fan": { "fanProfile": "Custom", "minimumFanspeed": 100 } });
        assert_eq!(classify_fan_mode(&bat_max), "max");
        assert_eq!(classify_power_mode("", &bat_max), "battery");
    }

    #[test]
    fn picks_valid_charge_threshold_pair() {
        let (s, e) = pick_charge_thresholds(80, 80, &[40, 50, 60, 70, 80], &[60, 70, 80, 90, 100]);
        assert!(s < e);
        assert_eq!(e, 80);
    }

    #[test]
    fn parses_rapl_conf_safely() {
        assert_eq!(parse_rapl_conf("15 25\n"), Some((15, 25)));
        assert_eq!(parse_rapl_conf("45 65\n"), Some((45, 65)));
        assert_eq!(parse_rapl_conf("35 50"), Some((35, 50)));
        assert_eq!(parse_rapl_conf("10 65"), None);
        assert_eq!(parse_rapl_conf("65 40"), None);
        assert_eq!(parse_rapl_conf("65 200"), None);
    }

    #[test]
    fn parses_rapl_plan_with_tau_and_per_mode_overrides() {
        let raw = "35 55 8\nbalanced=30 45 6\nperformance=45 65 28\nbattery=20 30\n";
        let plan = parse_rapl_plan(raw);
        assert_eq!(
            plan.for_mode("balanced"),
            Some(&RaplEntry { pl1_w: 30, pl2_w: 45, tau_s: Some(6) })
        );
        assert_eq!(
            plan.for_mode("performance"),
            Some(&RaplEntry { pl1_w: 45, pl2_w: 65, tau_s: Some(28) })
        );
        assert_eq!(
            plan.for_mode("saver"),
            Some(&RaplEntry { pl1_w: 20, pl2_w: 30, tau_s: None })
        );
        assert_eq!(
            plan.for_mode("unknown"),
            Some(&RaplEntry { pl1_w: 35, pl2_w: 55, tau_s: Some(8) })
        );
        assert!(parse_rapl_entry("35 55 200").is_none());
        let rt = parse_rapl_plan(&plan.render());
        assert_eq!(rt, plan);
    }
}
