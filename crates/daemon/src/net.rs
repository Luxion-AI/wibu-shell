//! System Control backend: Wi-Fi (`nmcli` with saved detection, WPA password connect & forget),
//! Bluetooth (`bluetoothctl` discovery scan, pair+trust+connect, disconnect & unpair),
//! Night Light (`wlsunset`), Caffeine (`systemd-inhibit`), and Airplane mode (`rfkill`).

use anyhow::{Result, anyhow};
use std::collections::{HashMap, HashSet};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use wibu_proto::{BtDevice, SystemControlSnapshot, WifiNetwork};

pub struct SysControlStore {
    wlsunset_child: Option<Child>,
    pub night_light_temp: u16,
    caffeine_child: Option<Child>,
    bt_scan_child: Option<Child>,
    bt_scan_until: Option<Instant>,
    pub status_msg: String,
}

impl Default for SysControlStore {
    fn default() -> Self {
        Self {
            wlsunset_child: None,
            night_light_temp: 4200,
            caffeine_child: None,
            bt_scan_child: None,
            bt_scan_until: None,
            status_msg: String::new(),
        }
    }
}

impl SysControlStore {
    fn is_night_light_alive(&mut self) -> bool {
        if let Some(ch) = self.wlsunset_child.as_mut() {
            match ch.try_wait() {
                Ok(None) => return true,
                _ => self.wlsunset_child = None,
            }
        }
        is_proc_running("wlsunset")
    }

    fn is_caffeine_alive(&mut self) -> bool {
        if let Some(ch) = self.caffeine_child.as_mut() {
            match ch.try_wait() {
                Ok(None) => return true,
                _ => self.caffeine_child = None,
            }
        }
        false
    }

    fn is_bt_scanning(&mut self) -> bool {
        if let Some(until) = self.bt_scan_until
            && Instant::now() >= until
        {
            self.stop_bt_scan();
            return false;
        }
        if let Some(ch) = self.bt_scan_child.as_mut() {
            match ch.try_wait() {
                Ok(None) => return true,
                _ => {
                    self.bt_scan_child = None;
                    self.bt_scan_until = None;
                }
            }
        }
        false
    }

    fn stop_bt_scan(&mut self) {
        if let Some(mut ch) = self.bt_scan_child.take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
        self.bt_scan_until = None;
        let _ = Command::new("bluetoothctl").args(["scan", "off"]).output();
    }
}

fn run_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn run_cmd_status(bin: &str, args: &[&str]) -> (bool, String) {
    match Command::new(bin).args(args).output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = if !stderr.is_empty() { stderr } else { stdout };
            (out.status.success(), msg)
        }
        Err(e) => (false, e.to_string()),
    }
}

fn is_proc_running(target: &str) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for ent in entries.flatten() {
        let name = ent.file_name();
        if !name.as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        if let Ok(comm) = std::fs::read_to_string(ent.path().join("comm"))
            && comm.trim() == target
        {
            return true;
        }
    }
    false
}

/// Parses `nmcli -t -f NAME,TYPE con show` to identify saved wireless profiles.
pub fn parse_saved_wifi(raw: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    for line in raw.lines() {
        if let Some((name, kind)) = line.rsplit_once(':')
            && kind.trim() == "802-11-wireless"
        {
            let clean = name.replace("\\:", ":").trim().to_string();
            if !clean.is_empty() {
                set.insert(clean);
            }
        }
    }
    set
}

/// Parses `nmcli -t -f SSID,SIGNAL,SECURITY,ACTIVE dev wifi list` deduplicated by SSID.
pub fn parse_nmcli_wifi(raw: &str, saved: &HashSet<String>) -> (String, Vec<WifiNetwork>) {
    let mut best: HashMap<String, WifiNetwork> = HashMap::new();
    let mut active_ssid = String::new();

    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        // Split from right because SSID itself may contain escaped colons.
        let parts: Vec<&str> = line.rsplitn(4, ':').collect();
        if parts.len() < 4 {
            continue;
        }
        let active = parts[0].trim().eq_ignore_ascii_case("yes");
        let security = parts[1].trim();
        let signal = parts[2].trim().parse::<u8>().unwrap_or(0).min(100);
        let ssid = parts[3].replace("\\:", ":").trim().to_string();
        if ssid.is_empty() || ssid == "--" {
            continue;
        }
        let secured = !security.is_empty() && security != "--";
        if active {
            active_ssid = ssid.clone();
        }
        let entry = WifiNetwork {
            saved: active || saved.contains(&ssid),
            ssid: ssid.clone(),
            signal,
            secured,
            active,
        };
        match best.get(&ssid) {
            Some(prev) if prev.active && !entry.active => {}
            Some(prev) if !entry.active && prev.signal >= entry.signal => {}
            _ => {
                best.insert(ssid, entry);
            }
        }
    }

    let mut list: Vec<WifiNetwork> = best.into_values().collect();
    list.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.saved.cmp(&a.saved))
            .then_with(|| b.signal.cmp(&a.signal))
    });
    list.truncate(16);
    (active_ssid, list)
}

/// Parses `bluetoothctl devices` output lines: `Device AA:BB:CC:DD:EE:FF Name`.
pub fn parse_bt_devices_list(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("Device ")?;
            let (mac, name) = rest.split_once(' ')?;
            Some((mac.trim().to_string(), name.trim().to_string()))
        })
        .collect()
}

pub fn looks_like_raw_mac(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() != 17 {
        return false;
    }
    bytes.iter().enumerate().all(|(i, &b)| {
        if i % 3 == 2 {
            b == b'-' || b == b':'
        } else {
            b.is_ascii_hexdigit()
        }
    })
}

pub fn parse_bt_info(raw: &str) -> (bool, bool, String, Option<u8>) {
    let mut connected = false;
    let mut paired = false;
    let mut icon = String::new();
    let mut battery: Option<u8> = None;
    for line in raw.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("Connected:") {
            connected = v.trim().eq_ignore_ascii_case("yes");
        } else if let Some(v) = t.strip_prefix("Paired:") {
            paired = v.trim().eq_ignore_ascii_case("yes");
        } else if let Some(v) = t.strip_prefix("Icon:") {
            icon = v.trim().to_string();
        } else if let Some(v) = t.strip_prefix("Battery Percentage:")
            && let Some(paren) = v.split('(').nth(1)
            && let Some(num) = paren.split(')').next()
            && let Ok(pct) = num.trim().parse::<u8>()
        {
            battery = Some(pct.min(100));
        }
    }
    (connected, paired, icon, battery)
}

pub fn gather_sys_control(store: &mut SysControlStore) -> SystemControlSnapshot {
    let wifi_enabled = run_cmd("nmcli", &["radio", "wifi"])
        .map(|s| s.eq_ignore_ascii_case("enabled"))
        .unwrap_or(false);

    let saved_wifi = run_cmd("nmcli", &["-t", "-f", "NAME,TYPE", "con", "show"])
        .map(|s| parse_saved_wifi(&s))
        .unwrap_or_default();

    let (wifi_ssid, wifi_networks) = if wifi_enabled {
        run_cmd(
            "nmcli",
            &[
                "-t",
                "-f",
                "SSID,SIGNAL,SECURITY,ACTIVE",
                "dev",
                "wifi",
                "list",
                "--rescan",
                "no",
            ],
        )
        .map(|s| parse_nmcli_wifi(&s, &saved_wifi))
        .unwrap_or_default()
    } else {
        (String::new(), Vec::new())
    };

    let bt_enabled = run_cmd("bluetoothctl", &["show"])
        .map(|s| s.lines().any(|l| l.trim().eq_ignore_ascii_case("Powered: yes")))
        .unwrap_or(false);
    let bt_scanning = if bt_enabled {
        store.is_bt_scanning()
    } else {
        store.stop_bt_scan();
        false
    };

    // Enumerate BOTH paired devices AND nearby discovered devices!
    let mut bt_devices = Vec::new();
    if let Some(raw) = run_cmd("bluetoothctl", &["devices"]) {
        let mut raw_named = Vec::new();
        let mut raw_unnamed = Vec::new();
        for (mac, name) in parse_bt_devices_list(&raw) {
            if looks_like_raw_mac(&name) {
                raw_unnamed.push((mac, name));
            } else {
                raw_named.push((mac, name));
            }
        }
        // Prefer named devices; include unnamed only if few named devices exist.
        let candidates = raw_named
            .into_iter()
            .chain(raw_unnamed.into_iter().take(4))
            .take(18);
        for (mac, name) in candidates {
            let (connected, paired, icon, battery_pct) = run_cmd("bluetoothctl", &["info", &mac])
                .map(|s| parse_bt_info(&s))
                .unwrap_or((false, false, String::new(), None));
            if !bt_enabled && !paired {
                continue;
            }
            bt_devices.push(BtDevice {
                mac,
                name,
                connected,
                paired,
                icon,
                battery_pct,
            });
        }
        bt_devices.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then_with(|| b.paired.cmp(&a.paired))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        bt_devices.truncate(16);
    }

    let night_light_on = store.is_night_light_alive();
    let caffeine_on = store.is_caffeine_alive();
    let airplane_on = !wifi_enabled && !bt_enabled;

    SystemControlSnapshot {
        wifi_enabled,
        wifi_ssid,
        wifi_networks,
        bt_enabled,
        bt_scanning,
        bt_devices,
        night_light_on,
        night_light_temp: store.night_light_temp,
        caffeine_on,
        airplane_on,
        status_msg: store.status_msg.clone(),
    }
}

pub fn wifi_set_enabled(store: &mut SysControlStore, enabled: bool) -> Result<SystemControlSnapshot> {
    let arg = if enabled { "on" } else { "off" };
    let _ = Command::new("nmcli").args(["radio", "wifi", arg]).status();
    store.status_msg = if enabled {
        "Wi-Fi diaktifkan".into()
    } else {
        "Wi-Fi dimatikan".into()
    };
    Ok(gather_sys_control(store))
}

pub fn wifi_scan(store: &mut SysControlStore) -> Result<SystemControlSnapshot> {
    let _ = Command::new("nmcli").args(["radio", "wifi", "on"]).status();
    let _ = Command::new("nmcli").args(["dev", "wifi", "rescan"]).status();
    store.status_msg = "Daftar Wi-Fi diperbarui".into();
    Ok(gather_sys_control(store))
}

pub fn wifi_connect(
    store: &mut SysControlStore,
    ssid: &str,
    password: Option<&str>,
) -> Result<SystemControlSnapshot> {
    let pass = password.map(str::trim).filter(|s| !s.is_empty());
    let (ok, msg) = if let Some(pw) = pass {
        // Delete stale broken profile first if re-entering a new password
        let _ = Command::new("nmcli").args(["con", "delete", ssid]).output();
        run_cmd_status("nmcli", &["dev", "wifi", "connect", ssid, "password", pw])
    } else {
        let (up_ok, up_msg) = run_cmd_status("nmcli", &["con", "up", ssid]);
        if up_ok {
            (true, up_msg)
        } else {
            run_cmd_status("nmcli", &["dev", "wifi", "connect", ssid])
        }
    };
    store.status_msg = if ok {
        format!("Terhubung ke {ssid}")
    } else {
        let short = msg.lines().next().unwrap_or("gagal konek");
        format!("Gagal konek {ssid}: {short}")
    };
    Ok(gather_sys_control(store))
}

pub fn wifi_disconnect(store: &mut SysControlStore) -> Result<SystemControlSnapshot> {
    if let Some(dev) = run_cmd("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "dev"])
        .and_then(|raw| {
            raw.lines()
                .find(|l| l.contains(":wifi:connected"))
                .and_then(|l| l.split(':').next())
                .map(str::to_string)
        })
    {
        let _ = Command::new("nmcli").args(["dev", "disconnect", &dev]).status();
        store.status_msg = "Wi-Fi diputuskan".into();
    }
    Ok(gather_sys_control(store))
}

pub fn wifi_forget(store: &mut SysControlStore, ssid: &str) -> Result<SystemControlSnapshot> {
    let (ok, _) = run_cmd_status("nmcli", &["con", "delete", ssid]);
    store.status_msg = if ok {
        format!("Profil Wi-Fi '{ssid}' dihapus")
    } else {
        format!("Gagal menghapus '{ssid}'")
    };
    Ok(gather_sys_control(store))
}

pub fn bt_set_enabled(store: &mut SysControlStore, enabled: bool) -> Result<SystemControlSnapshot> {
    if enabled {
        let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).status();
    } else {
        store.stop_bt_scan();
    }
    let arg = if enabled { "on" } else { "off" };
    let _ = Command::new("bluetoothctl").args(["power", arg]).status();
    store.status_msg = if enabled {
        "Bluetooth diaktifkan".into()
    } else {
        "Bluetooth dimatikan".into()
    };
    Ok(gather_sys_control(store))
}

pub fn bt_scan(store: &mut SysControlStore, enabled: bool) -> Result<SystemControlSnapshot> {
    if !enabled {
        store.stop_bt_scan();
        store.status_msg = "Scan Bluetooth dihentikan".into();
        return Ok(gather_sys_control(store));
    }
    // Auto-power Bluetooth ON when user taps Scan!
    let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).status();
    let _ = Command::new("bluetoothctl").args(["power", "on"]).output();
    store.stop_bt_scan();
    match Command::new("bluetoothctl")
        .args(["--timeout", "12", "scan", "on"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => {
            store.bt_scan_child = Some(child);
            store.bt_scan_until = Some(Instant::now() + Duration::from_secs(12));
            store.status_msg = "Memindai Bluetooth sekitar (12 dtk)...".into();
        }
        Err(e) => {
            store.status_msg = format!("Gagal scan BT: {e}");
        }
    }
    Ok(gather_sys_control(store))
}

pub fn bt_toggle_device(
    store: &mut SysControlStore,
    mac: &str,
    connect: bool,
) -> Result<SystemControlSnapshot> {
    if !connect {
        let (ok, _) = run_cmd_status("bluetoothctl", &["disconnect", mac]);
        store.status_msg = if ok {
            "Perangkat Bluetooth diputuskan".into()
        } else {
            "Gagal memutus perangkat Bluetooth".into()
        };
        return Ok(gather_sys_control(store));
    }

    // Ensure controller is powered ON
    let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).status();
    let _ = Command::new("bluetoothctl").args(["power", "on"]).output();

    let (_, paired, _, _) = run_cmd("bluetoothctl", &["info", mac])
        .map(|s| parse_bt_info(&s))
        .unwrap_or((false, false, String::new(), None));

    if !paired {
        let (p_ok, p_msg) = run_cmd_status("bluetoothctl", &["pair", mac]);
        if !p_ok && !p_msg.to_ascii_lowercase().contains("already exists") {
            store.status_msg = format!(
                "Gagal pair BT: {}",
                p_msg.lines().last().unwrap_or("timeout")
            );
            return Ok(gather_sys_control(store));
        }
        let _ = Command::new("bluetoothctl").args(["trust", mac]).output();
    }

    let (ok, msg) = run_cmd_status("bluetoothctl", &["connect", mac]);
    store.status_msg = if ok {
        "Perangkat Bluetooth terhubung".into()
    } else {
        format!(
            "Gagal konek BT: {}",
            msg.lines().last().unwrap_or("periksa mode pairing")
        )
    };
    Ok(gather_sys_control(store))
}

pub fn bt_remove_device(store: &mut SysControlStore, mac: &str) -> Result<SystemControlSnapshot> {
    let (ok, _) = run_cmd_status("bluetoothctl", &["remove", mac]);
    store.status_msg = if ok {
        "Perangkat Bluetooth dihapus (unpair)".into()
    } else {
        "Gagal menghapus perangkat Bluetooth".into()
    };
    Ok(gather_sys_control(store))
}

pub fn night_light_set(
    store: &mut SysControlStore,
    enabled: bool,
    temp_k: u16,
) -> Result<SystemControlSnapshot> {
    let clamped = temp_k.clamp(2500, 6500);
    store.night_light_temp = clamped;
    if let Some(mut ch) = store.wlsunset_child.take() {
        let _ = ch.kill();
        let _ = ch.wait();
    }
    let _ = Command::new("pkill").args(["-x", "wlsunset"]).status();

    if enabled && clamped < 6500 {
        let low = clamped.to_string();
        let high = (clamped + 100).min(6500).to_string();
        let child = Command::new("wlsunset")
            .args(["-t", &low, "-T", &high])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| anyhow!("failed spawning wlsunset: {e}"))?;
        store.wlsunset_child = Some(child);
    }
    Ok(gather_sys_control(store))
}

pub fn caffeine_set(store: &mut SysControlStore, enabled: bool) -> Result<SystemControlSnapshot> {
    if let Some(mut ch) = store.caffeine_child.take() {
        let _ = ch.kill();
        let _ = ch.wait();
    }
    if enabled {
        let child = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=Wibu-Shell",
                "--why=Caffeine mode active",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| anyhow!("failed spawning systemd-inhibit: {e}"))?;
        store.caffeine_child = Some(child);
    }
    Ok(gather_sys_control(store))
}

pub fn airplane_set(store: &mut SysControlStore, enabled: bool) -> Result<SystemControlSnapshot> {
    if enabled {
        store.stop_bt_scan();
        let _ = Command::new("nmcli").args(["radio", "wifi", "off"]).status();
        let _ = Command::new("bluetoothctl").args(["power", "off"]).status();
        let _ = Command::new("rfkill").args(["block", "all"]).status();
    } else {
        let _ = Command::new("rfkill").args(["unblock", "all"]).status();
        let _ = Command::new("nmcli").args(["radio", "wifi", "on"]).status();
    }
    Ok(gather_sys_control(store))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nmcli_saved_and_deduplicates_ssids() {
        let saved = parse_saved_wifi("HomeNet:802-11-wireless\nWired:802-3-ethernet\n");
        assert!(saved.contains("HomeNet"));
        assert!(!saved.contains("Wired"));

        let raw = "HomeNet:45:WPA2:no\nHomeNet:78:WPA2:yes\nCafe_5G:62:WPA2:no\n:90:WPA2:no\n";
        let (active, nets) = parse_nmcli_wifi(raw, &saved);
        assert_eq!(active, "HomeNet");
        assert_eq!(nets.len(), 2);
        assert_eq!(nets[0].ssid, "HomeNet");
        assert!(nets[0].active);
        assert!(nets[0].saved);
        assert_eq!(nets[1].ssid, "Cafe_5G");
        assert!(!nets[1].saved);
    }

    #[test]
    fn parses_bluetoothctl_devices_info_and_raw_mac_filter() {
        let devs = parse_bt_devices_list("Device AA:BB:CC:DD:EE:FF Sony WH-1000XM5\n");
        assert_eq!(devs, vec![("AA:BB:CC:DD:EE:FF".into(), "Sony WH-1000XM5".into())]);
        assert!(looks_like_raw_mac("AA-BB-CC-DD-EE-FF"));
        assert!(!looks_like_raw_mac("Sony WH-1000XM5"));

        let info = "\tPaired: yes\n\tConnected: yes\n\tIcon: audio-headphones\n\tBattery Percentage: 0x55 (85)\n";
        let (conn, paired, icon, bat) = parse_bt_info(info);
        assert!(conn);
        assert!(paired);
        assert_eq!(icon, "audio-headphones");
        assert_eq!(bat, Some(85));
    }
}
