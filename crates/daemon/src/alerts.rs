//! Smart System Alerts watchdog inside `wibud` (runs every 20s with anti-spam cooldowns):
//! - Low battery (<= cfg.battery_low_pct discharging) & critical battery (<= 10%)
//! - Charge Guard threshold reached
//! - High CPU thermal warning (sustained >= cfg.thermal_warn_c)
//! - Newly connected Bluetooth audio device toast (with battery % if available)

use crate::config;
use crate::display_gamma::GammaHandle;
use crate::hardware;
use crate::net::SysControlStore;
use crate::notifications::{self, NotifyStore};
use crate::sfx;
use std::collections::HashSet;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use wibu_proto::{LaptopStatus, ShellConfig};

#[derive(Debug, Default)]
pub struct AlertTracker {
    low_bat_warned: bool,
    crit_bat_warned: bool,
    charge_guard_notified: bool,
    hot_streak: u8,
    last_thermal_alert: Option<Instant>,
    connected_bt: HashSet<String>,
    bt_seeded: bool,
    last_ac: Option<bool>,
    auto_night_applied: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertEvent {
    pub summary: String,
    pub body: String,
    pub urgency: u8,
}

impl AlertTracker {
    pub fn evaluate_hardware(
        &mut self,
        st: &LaptopStatus,
        cfg: &ShellConfig,
        now: Instant,
    ) -> Vec<AlertEvent> {
        let mut out = Vec::new();
        let pct = st.power_supply.battery_capacity;
        let ac = st.power_supply.ac_online;

        if pct >= 0 {
            if ac {
                self.low_bat_warned = false;
                self.crit_bat_warned = false;
                let guard = st.battery.charge_end;
                let stopped = !st
                    .power_supply
                    .battery_status
                    .eq_ignore_ascii_case("Charging");
                if guard > 0
                    && guard < 100
                    && pct >= guard.saturating_sub(1)
                    && stopped
                    && !self.charge_guard_notified
                {
                    self.charge_guard_notified = true;
                    out.push(AlertEvent {
                        summary: format!("Charge Guard Tercapai ({pct}%)"),
                        body: format!("Pengisian dihentikan di batas {guard}% untuk menjaga kesehatan baterai."),
                        urgency: 0,
                    });
                }
            } else {
                self.charge_guard_notified = false;
                if pct <= 10 && !self.crit_bat_warned {
                    self.crit_bat_warned = true;
                    self.low_bat_warned = true;
                    out.push(AlertEvent {
                        summary: format!("Baterai Kritis ({pct}%)!"),
                        body: "Segera sambungkan charger atau pindah ke mode Saver.".into(),
                        urgency: 2,
                    });
                } else if pct <= i64::from(cfg.battery_low_pct) && !self.low_bat_warned {
                    self.low_bat_warned = true;
                    out.push(AlertEvent {
                        summary: format!("Baterai Lemah ({pct}%)"),
                        body: "Pertimbangkan pindah ke mode Saver di Control Hub.".into(),
                        urgency: 1,
                    });
                }
            }
        }

        let cpu_t = st.telemetry.cpu_temp;
        if cpu_t >= i64::from(cfg.thermal_warn_c) && cpu_t < 125 {
            self.hot_streak = self.hot_streak.saturating_add(1);
            let cooled_down = self
                .last_thermal_alert
                .map(|t| now.saturating_duration_since(t) > Duration::from_secs(180))
                .unwrap_or(true);
            if self.hot_streak >= 2 && cooled_down {
                self.last_thermal_alert = Some(now);
                out.push(AlertEvent {
                    summary: format!("Peringatan Suhu CPU ({cpu_t}°C)"),
                    body: "Suhu tinggi terdeteksi — aktifkan Fan Boost bila diperlukan.".into(),
                    urgency: 1,
                });
            }
        } else {
            self.hot_streak = 0;
        }

        out
    }
}

fn poll_connected_bt_devices() -> Vec<(String, String, Option<u8>)> {
    let Ok(out) = Command::new("bluetoothctl")
        .args(["devices", "Connected"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let mut res = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some(rest) = line.strip_prefix("Device ") else {
            continue;
        };
        let mut parts = rest.splitn(2, ' ');
        let Some(mac) = parts.next() else {
            continue;
        };
        let name = parts.next().unwrap_or(mac).trim().to_string();
        let bat = Command::new("bluetoothctl")
            .args(["info", mac])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let s = String::from_utf8_lossy(&o.stdout);
                for l in s.lines() {
                    if let Some(p) = l.trim().strip_prefix("Battery Percentage:")
                        && let Some(start) = p.find('(')
                        && let Some(end) = p[start + 1..].find(')')
                        && let Ok(v) = p[start + 1..start + 1 + end].trim().parse::<u8>()
                    {
                        return Some(v.min(100));
                    }
                }
                None
            });
        res.push((mac.to_string(), name, bat));
    }
    res
}

fn local_hour_now() -> Option<u32> {
    let out = Command::new("date").arg("+%H").output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<u32>().ok()
}

pub async fn run_alerts_loop(
    cfg_lock: Arc<RwLock<ShellConfig>>,
    notifs: Arc<RwLock<NotifyStore>>,
    gamma: GammaHandle,
    sysctl: Arc<Mutex<SysControlStore>>,
) {
    let mut tracker = AlertTracker::default();
    tokio::time::sleep(Duration::from_secs(12)).await;

    loop {
        let cfg = cfg_lock.read().await.clone();
        let st = hardware::gather_status().await;
        let mut alerts = tracker.evaluate_hardware(&st, &cfg, Instant::now());

        // Charger plug / unplug tactile chime
        let ac_now = st.power_supply.ac_online;
        if let Some(prev_ac) = tracker.last_ac
            && prev_ac != ac_now
        {
            sfx::play("chime", cfg.ui_sfx_enabled);
        }
        tracker.last_ac = Some(ac_now);

        // Optional scheduled Auto Night Light (19:00–05:59 -> 4000K, 06:00–18:59 -> off)
        if cfg.auto_night_light {
            if let Some(hour) = local_hour_now() {
                let want_warm = !(6..19).contains(&hour);
                if tracker.auto_night_applied != Some(want_warm) {
                    tracker.auto_night_applied = Some(want_warm);
                    let temp = if want_warm { 4000u16 } else { 6500u16 };
                    let sys_clone = sysctl.clone();
                    let g_clone = gamma.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let mut g = sys_clone.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = crate::net::night_light_set(&mut g, want_warm, temp, &g_clone);
                    })
                    .await;
                }
            }
        } else {
            tracker.auto_night_applied = None;
        }

        // Keep config module referenced for hot-reload helper hygiene
        let _ = config::load_config;

        if cfg.bt_connect_toast {
            let bt_now = tokio::task::spawn_blocking(poll_connected_bt_devices)
                .await
                .unwrap_or_default();
            let now_macs: HashSet<String> = bt_now.iter().map(|(m, _, _)| m.clone()).collect();
            if tracker.bt_seeded {
                for (mac, name, bat) in &bt_now {
                    if !tracker.connected_bt.contains(mac) {
                        let body = match bat {
                            Some(p) => format!("Tersambung · Baterai {p}%"),
                            None => "Perangkat Bluetooth tersambung.".into(),
                        };
                        alerts.push(AlertEvent {
                            summary: name.clone(),
                            body,
                            urgency: 0,
                        });
                    }
                }
            } else {
                tracker.bt_seeded = true;
            }
            tracker.connected_bt = now_macs;
        }

        if !alerts.is_empty() {
            let mut should_pop = false;
            {
                let mut store = notifs.write().await;
                for a in alerts {
                    let _ = store.push(
                        0,
                        "Wibu Alert".into(),
                        String::new(),
                        a.summary,
                        a.body,
                        a.urgency,
                        5000,
                    );
                    if !store.dnd || a.urgency >= 2 {
                        should_pop = true;
                    }
                }
            }
            if should_pop {
                tokio::spawn(notifications::trigger_ui_notify());
            }
        }

        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triggers_low_battery_and_thermal_with_cooldown() {
        let mut tr = AlertTracker::default();
        let cfg = ShellConfig::default();
        let now = Instant::now();

        let mut st = LaptopStatus::default();
        st.power_supply.ac_online = false;
        st.power_supply.battery_capacity = 18;
        st.telemetry.cpu_temp = 94;

        let e1 = tr.evaluate_hardware(&st, &cfg, now);
        assert_eq!(e1.len(), 1); // low battery only (thermal needs 2 consecutive ticks)
        assert!(e1[0].summary.contains("18%"));

        let e2 = tr.evaluate_hardware(&st, &cfg, now + Duration::from_secs(20));
        assert_eq!(e2.len(), 1); // thermal triggers on 2nd hot tick; battery doesn't spam!
        assert!(e2[0].summary.contains("94"));

        // Immediate 3rd tick stays silent due to cooldown
        let e3 = tr.evaluate_hardware(&st, &cfg, now + Duration::from_secs(40));
        assert!(e3.is_empty());
    }
}
