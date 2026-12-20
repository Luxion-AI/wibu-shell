//! System Control backend: Wi-Fi (`nmcli`), Bluetooth (`bluetoothctl`), Night Light (`wlsunset`),
//! Caffeine (`systemd-inhibit`), and Airplane mode (`rfkill`).

use anyhow::{Result, anyhow};
use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use wibu_proto::{BtDevice, SystemControlSnapshot, WifiNetwork};

pub struct SysControlStore {
    wlsunset_child: Option<Child>,
    pub night_light_temp: u16,
    caffeine_child: Option<Child>,
}

impl Default for SysControlStore {
    fn default() -> Self {
        Self {
            wlsunset_child: None,
            night_light_temp: 4200,
            caffeine_child: None,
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
}

fn run_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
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

/// Parses `nmcli -t -f SSID,SIGNAL,SECURITY,ACTIVE dev wifi list` deduplicated by SSID.
pub fn parse_nmcli_wifi(raw: &str) -> (String, Vec<WifiNetwork>) {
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
    list.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| b.signal.cmp(&a.signal)));
    list.truncate(8);
    (active_ssid, list)
}

/// Parses `bluetoothctl devices Paired` output lines: `Device AA:BB:CC:DD:EE:FF Name`.
pub fn parse_bt_devices_list(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("Device ")?;
            let (mac, name) = rest.split_once(' ')?;
            Some((mac.trim().to_string(), name.trim().to_string()))
        })
        .collect()
}

pub fn parse_bt_info(raw: &str) -> (bool, Option<u8>) {
    let mut connected = false;
    let mut battery: Option<u8> = None;
    for line in raw.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("Connected:") {
            connected = v.trim().eq_ignore_ascii_case("yes");
        } else if let Some(v) = t.strip_prefix("Battery Percentage:")
            && let Some(paren) = v.split('(').nth(1)
            && let Some(num) = paren.split(')').next()
            && let Ok(pct) = num.trim().parse::<u8>()
        {
            battery = Some(pct.min(100));
        }
    }
    (connected, battery)
}

pub fn gather_sys_control(store: &mut SysControlStore) -> SystemControlSnapshot {
    let wifi_enabled = run_cmd("nmcli", &["radio", "wifi"])
        .map(|s| s.eq_ignore_ascii_case("enabled"))
        .unwrap_or(false);

    let (wifi_ssid, wifi_networks) = if wifi_enabled {
        run_cmd(
            "nmcli",
            &["-t", "-f", "SSID,SIGNAL,SECURITY,ACTIVE", "dev", "wifi", "list", "--rescan", "no"],
        )
        .map(|s| parse_nmcli_wifi(&s))
        .unwrap_or_default()
    } else {
        (String::new(), Vec::new())
    };

    let bt_enabled = run_cmd("bluetoothctl", &["show"])
        .map(|s| s.lines().any(|l| l.trim().eq_ignore_ascii_case("Powered: yes")))
        .unwrap_or(false);

    let mut bt_devices = Vec::new();
    if let Some(raw) = run_cmd("bluetoothctl", &["devices", "Paired"]) {
        for (mac, name) in parse_bt_devices_list(&raw).into_iter().take(6) {
            let (connected, battery_pct) = run_cmd("bluetoothctl", &["info", &mac])
                .map(|s| parse_bt_info(&s))
                .unwrap_or((false, None));
            bt_devices.push(BtDevice {
                mac,
                name,
                connected,
                battery_pct,
            });
        }
        bt_devices.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| a.name.cmp(&b.name)));
    }

    let night_light_on = store.is_night_light_alive();
    let caffeine_on = store.is_caffeine_alive();
    let airplane_on = !wifi_enabled && !bt_enabled;

    SystemControlSnapshot {
        wifi_enabled,
        wifi_ssid,
        wifi_networks,
        bt_enabled,
        bt_devices,
        night_light_on,
        night_light_temp: store.night_light_temp,
        caffeine_on,
        airplane_on,
    }
}

pub fn wifi_set_enabled(store: &mut SysControlStore, enabled: bool) -> Result<SystemControlSnapshot> {
    let arg = if enabled { "on" } else { "off" };
    let _ = Command::new("nmcli").args(["radio", "wifi", arg]).status();
    Ok(gather_sys_control(store))
}

pub fn wifi_scan(store: &mut SysControlStore) -> Result<SystemControlSnapshot> {
    let _ = Command::new("nmcli").args(["dev", "wifi", "rescan"]).status();
    Ok(gather_sys_control(store))
}

pub fn wifi_connect(store: &mut SysControlStore, ssid: &str) -> Result<SystemControlSnapshot> {
    let st = Command::new("nmcli")
        .args(["dev", "wifi", "connect", ssid])
        .status();
    if st.map(|s| !s.success()).unwrap_or(true) {
        // Fallback: try activating saved connection profile by name.
        let _ = Command::new("nmcli").args(["con", "up", ssid]).status();
    }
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
    }
    Ok(gather_sys_control(store))
}

pub fn bt_set_enabled(store: &mut SysControlStore, enabled: bool) -> Result<SystemControlSnapshot> {
    if enabled {
        let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).status();
    }
    let arg = if enabled { "on" } else { "off" };
    let _ = Command::new("bluetoothctl").args(["power", arg]).status();
    Ok(gather_sys_control(store))
}

pub fn bt_toggle_device(
    store: &mut SysControlStore,
    mac: &str,
    connect: bool,
) -> Result<SystemControlSnapshot> {
    let verb = if connect { "connect" } else { "disconnect" };
    let _ = Command::new("bluetoothctl").args([verb, mac]).status();
    Ok(gather_sys_control(store))
}

pub fn night_light_set(
    store: &mut SysControlStore,
    enabled: bool,
    temp_k: u16,
) -> Result<SystemControlSnapshot> {
    let clamped = temp_k.clamp(2500, 6500);
    store.night_light_temp = clamped;
    // Stop any previous wlsunset instance cleanly.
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
    fn parses_nmcli_and_deduplicates_ssids() {
        let raw = "HomeNet:45:WPA2:no\nHomeNet:78:WPA2:yes\nCafe_5G:62:WPA2:no\n:90:WPA2:no\n";
        let (active, nets) = parse_nmcli_wifi(raw);
        assert_eq!(active, "HomeNet");
        assert_eq!(nets.len(), 2);
        assert_eq!(nets[0].ssid, "HomeNet");
        assert!(nets[0].active);
        assert_eq!(nets[0].signal, 78);
        assert_eq!(nets[1].ssid, "Cafe_5G");
    }

    #[test]
    fn parses_bluetoothctl_devices_and_info() {
        let devs = parse_bt_devices_list("Device AA:BB:CC:DD:EE:FF Sony WH-1000XM5\n");
        assert_eq!(devs, vec![("AA:BB:CC:DD:EE:FF".into(), "Sony WH-1000XM5".into())]);
        let info = "\tConnected: yes\n\tBattery Percentage: 0x55 (85)\n";
        let (conn, bat) = parse_bt_info(info);
        assert!(conn);
        assert_eq!(bat, Some(85));
    }
}
