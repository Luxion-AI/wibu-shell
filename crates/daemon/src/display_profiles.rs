//! Persistent Multi-Display Hotplug Profiles & Automatic Monitor Plug/Unplug Watcher.
//!
//! Stores per-topology monitor layouts in `~/.config/wibu-shell/display-profiles.json`.
//! Whenever monitors are plugged in or unplugged:
//! 1. **Black-screen unplug guard**: if all remaining connected monitors are disabled
//!    (e.g. HDMI unplugged while laptop panel was off), immediately wakes `eDP-1`!
//! 2. **Auto-restore**: if a saved profile matches the connected hardware fingerprint,
//!    restores resolution, Hz, scale, position, rotation, VRR & on/off automatically!
//! 3. **New monitor assist**: notifies the user (and optionally opens Display Studio).

use crate::config;
use crate::display_gamma::GammaTarget;
use crate::hardware;
use crate::niri;
use crate::notifications::NotifyStore;
use crate::sfx;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use wibu_proto::{
    DisplayManagerSnapshot, DisplayOutputSpec, DisplayProfile, NiriOutputInfo, Request,
    ui_socket_path,
};

const fn default_true() -> bool {
    true
}

const fn default_100() -> u8 {
    100
}

const fn default_6500() -> u32 {
    6500
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutputColorPref {
    #[serde(default = "default_100")]
    pub brightness: u8,
    #[serde(default = "default_6500")]
    pub temp_k: u32,
}

impl Default for OutputColorPref {
    fn default() -> Self {
        Self {
            brightness: 100,
            temp_k: 6500,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayProfileStore {
    #[serde(default = "default_true")]
    pub auto_hotplug: bool,
    #[serde(default)]
    pub auto_open_on_new: bool,
    #[serde(default)]
    pub primary_output: String,
    #[serde(default)]
    pub profiles: Vec<DisplayProfile>,
    #[serde(default)]
    pub output_colors: HashMap<String, OutputColorPref>,
}

impl Default for DisplayProfileStore {
    fn default() -> Self {
        Self {
            auto_hotplug: true,
            auto_open_on_new: false,
            primary_output: String::new(),
            profiles: Vec::new(),
            output_colors: HashMap::new(),
        }
    }
}

pub fn is_internal_output(name: &str) -> bool {
    name.starts_with("eDP") || name.starts_with("LVDS") || name.starts_with("DSI")
}

/// Resolves the active Primary display:
/// 1. User's preferred `primary_output` if currently connected & enabled.
/// 2. First connected & enabled internal laptop panel (`eDP*` / `LVDS*` / `DSI*`).
/// 3. First enabled output.
/// 4. First connected output.
pub fn resolve_primary_output(outputs: &[NiriOutputInfo], preferred: &str) -> String {
    let pref = preferred.trim();
    if !pref.is_empty()
        && !pref.eq_ignore_ascii_case("auto")
        && let Some(o) = outputs
            .iter()
            .find(|o| o.enabled && o.name.eq_ignore_ascii_case(pref))
    {
        return o.name.clone();
    }
    if let Some(o) = outputs
        .iter()
        .find(|o| o.enabled && is_internal_output(&o.name))
    {
        return o.name.clone();
    }
    if let Some(o) = outputs.iter().find(|o| o.enabled) {
        return o.name.clone();
    }
    outputs
        .first()
        .map(|o| o.name.clone())
        .unwrap_or_default()
}

/// Atomically writes `/var/lib/wibu-shell/sddm-sync/display.json` so SDDM's
/// `wibu-sddm-compositor` prioritizes the chosen Primary display without
/// touching `theme.json` (avoiding unnecessary Plymouth/initramfs rebuilds).
pub fn write_sddm_display_sync(primary: &str) {
    let dir = PathBuf::from("/var/lib/wibu-shell/sddm-sync");
    if !dir.is_dir() {
        return;
    }
    let clean = primary.trim();
    let payload = serde_json::json!({ "primaryOutput": clean }).to_string();
    let target = dir.join("display.json");
    let tmp = dir.join(format!(".display.json.{}.tmp", std::process::id()));
    if fs::write(&tmp, format!("{payload}\n")).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644));
        }
        let _ = fs::rename(&tmp, &target);
    }
}

/// Sets the Primary display (e.g. `"eDP-1"`, `"HDMI-A-2"`, `"laptop"`, `"external"`, or `"auto"`).
/// Persists preference in `display-profiles.json`, moves the Primary monitor to logical `(0, 0)`
/// shifting secondary monitors by the same offset, focuses it in Niri, updates `display.kdl`,
/// and syncs SDDM's `display.json`.
pub fn set_primary_output(requested: &str) -> Result<Vec<NiriOutputInfo>, String> {
    let outputs = niri::query_outputs()?;
    if outputs.is_empty() {
        return Err("No displays detected".into());
    }
    let req = requested.trim();
    let (target_name, store_pref) = if req.is_empty()
        || req.eq_ignore_ascii_case("auto")
        || req.eq_ignore_ascii_case("laptop")
        || req.eq_ignore_ascii_case("internal")
    {
        let resolved = resolve_primary_output(&outputs, "");
        if resolved.is_empty() {
            return Err("No connected internal or fallback display found".into());
        }
        (resolved, if req.eq_ignore_ascii_case("auto") { String::new() } else { resolve_primary_output(&outputs, "") })
    } else if req.eq_ignore_ascii_case("external") || req.eq_ignore_ascii_case("secondary") {
        let ext = outputs
            .iter()
            .find(|o| !is_internal_output(&o.name))
            .ok_or_else(|| "No external display connected".to_string())?;
        (ext.name.clone(), ext.name.clone())
    } else {
        let found = outputs
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(req))
            .ok_or_else(|| format!("Display '{req}' not found"))?;
        (found.name.clone(), found.name.clone())
    };

    // Ensure target is enabled and shift coordinates so Primary lands cleanly at (0, 0)
    let mut specs = specs_from_outputs(&outputs);
    let Some(primary_pos) = specs.iter().find(|s| s.name == target_name).map(|s| (s.x, s.y)) else {
        return Err(format!("Display '{target_name}' missing from layout"));
    };
    let (dx, dy) = primary_pos;
    for s in &mut specs {
        if s.name == target_name {
            s.enabled = true;
            s.x = 0;
            s.y = 0;
        } else if s.enabled {
            s.x -= dx;
            s.y -= dy;
        }
    }

    let updated = niri::apply_outputs_batch(&specs, true)?;

    // Save preference globally and on matching topology profile
    let mut store = load_store();
    store.primary_output = store_pref;
    let fp = topology_fingerprint(&updated);
    if let Some(prof) = store.profiles.iter_mut().find(|p| p.fingerprint == fp) {
        prof.primary_output = target_name.clone();
        prof.outputs = specs_from_outputs(&updated);
    }
    let _ = save_store(&store);

    // Sync SDDM priority cleanly without touching theme.json
    write_sddm_display_sync(&target_name);

    // Focus the newly promoted Primary display in Niri
    let _ = std::process::Command::new("niri")
        .args(["msg", "action", "focus-monitor", &target_name])
        .status();

    Ok(updated)
}

pub fn initial_gamma_targets() -> HashMap<String, GammaTarget> {
    let store = load_store();
    store
        .output_colors
        .into_iter()
        .map(|(k, v)| {
            (
                k,
                GammaTarget {
                    brightness: v.brightness.clamp(15, 100),
                    temp_k: v.temp_k.clamp(2700, 6500),
                },
            )
        })
        .collect()
}

pub fn get_output_color(name: &str) -> OutputColorPref {
    let store = load_store();
    let mut pref = store.output_colors.get(name).copied().unwrap_or_default();
    if is_internal_output(name) {
        let bl = hardware::read_backlight();
        if bl.available {
            pref.brightness = bl.percent.clamp(1, 100) as u8;
        }
    }
    pref
}

pub fn save_output_color(name: &str, brightness: u8, temp_k: u32) -> Result<()> {
    let mut store = load_store();
    let min_b = if is_internal_output(name) { 1 } else { 15 };
    store.output_colors.insert(
        name.to_string(),
        OutputColorPref {
            brightness: brightness.clamp(min_b, 100),
            temp_k: temp_k.clamp(2700, 6500),
        },
    );
    save_store(&store)
}

fn profiles_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".config")
        })
        .join("wibu-shell/display-profiles.json")
}

pub fn load_store() -> DisplayProfileStore {
    let Ok(raw) = fs::read_to_string(profiles_path()) else {
        return DisplayProfileStore::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_store(store: &DisplayProfileStore) -> Result<()> {
    let path = profiles_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(store)?;
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&tmp, format!("{body}\n"))?;
    fs::rename(tmp, path)?;
    Ok(())
}

/// Deterministic hardware topology fingerprint (sorted `name|make|model` per connected output).
pub fn topology_fingerprint(outputs: &[NiriOutputInfo]) -> String {
    let mut keys: Vec<String> = outputs
        .iter()
        .map(|o| {
            let make = o.make.trim();
            let model = o.model.trim();
            format!("{}|{}|{}", o.name.trim(), make, model)
        })
        .collect();
    keys.sort();
    keys.join(" + ")
}

fn short_monitor_name(o: &NiriOutputInfo) -> String {
    if o.name.starts_with("eDP") || o.name.starts_with("LVDS") {
        return "Laptop".into();
    }
    let m = o.model.trim();
    if !m.is_empty() {
        return m.chars().take(18).collect();
    }
    let mk = o.make.trim();
    if !mk.is_empty() {
        return mk.chars().take(18).collect();
    }
    o.name.clone()
}

pub fn suggest_profile_name(outputs: &[NiriOutputInfo]) -> String {
    match outputs.len() {
        0 => "No Displays".into(),
        1 => {
            if outputs[0].name.starts_with("eDP") || outputs[0].name.starts_with("LVDS") {
                "Laptop Solo".into()
            } else {
                short_monitor_name(&outputs[0])
            }
        }
        2 => {
            let ext = outputs
                .iter()
                .find(|o| !(o.name.starts_with("eDP") || o.name.starts_with("LVDS")));
            let has_laptop = outputs
                .iter()
                .any(|o| o.name.starts_with("eDP") || o.name.starts_with("LVDS"));
            if let Some(e) = ext
                && has_laptop
            {
                let ext_only = !outputs
                    .iter()
                    .find(|o| o.name.starts_with("eDP") || o.name.starts_with("LVDS"))
                    .map(|o| o.enabled)
                    .unwrap_or(true);
                if ext_only {
                    return format!("{} Only", short_monitor_name(e));
                }
                return format!("{} + Laptop", short_monitor_name(e));
            }
            format!(
                "{} + {}",
                short_monitor_name(&outputs[0]),
                short_monitor_name(&outputs[1])
            )
        }
        n => format!("{n} Displays Setup"),
    }
}

pub fn specs_from_outputs(outputs: &[NiriOutputInfo]) -> Vec<DisplayOutputSpec> {
    outputs
        .iter()
        .map(|o| {
            let mode = o.current_mode.and_then(|idx| o.modes.get(idx)).map(|m| {
                let hz = (m.refresh_mhz as f64) / 1000.0;
                format!("{}x{}@{:.3}", m.width, m.height, hz)
            });
            DisplayOutputSpec {
                name: o.name.clone(),
                enabled: o.enabled,
                mode,
                scale: if o.scale > 0.1 { o.scale } else { 1.0 },
                x: o.x,
                y: o.y,
                transform: if o.transform.is_empty() {
                    "Normal".into()
                } else {
                    o.transform.clone()
                },
                vrr: if o.vrr_enabled {
                    "on".into()
                } else {
                    "off".into()
                },
            }
        })
        .collect()
}

fn fnv_id(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("dp-{h:012x}")
}

pub fn build_snapshot(mut outputs: Vec<NiriOutputInfo>) -> DisplayManagerSnapshot {
    let store = load_store();
    let bl = hardware::read_backlight();
    for o in &mut outputs {
        let pref = store.output_colors.get(&o.name).copied().unwrap_or_default();
        o.temp_k = pref.temp_k.clamp(2700, 6500);
        if is_internal_output(&o.name) && bl.available {
            o.brightness = bl.percent.clamp(1, 100) as u8;
        } else {
            o.brightness = pref.brightness.clamp(15, 100);
        }
    }
    let fp = topology_fingerprint(&outputs);
    let primary_output = resolve_primary_output(&outputs, &store.primary_output);
    DisplayManagerSnapshot {
        outputs,
        profiles: store.profiles,
        current_fingerprint: fp,
        auto_hotplug: store.auto_hotplug,
        auto_open_on_new: store.auto_open_on_new,
        primary_output,
    }
}

pub fn upsert_profile_from_outputs(
    custom_name: Option<&str>,
    outputs: &[NiriOutputInfo],
) -> Result<DisplayProfile> {
    let mut store = load_store();
    let fp = topology_fingerprint(outputs);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| suggest_profile_name(outputs));
    let primary_output = resolve_primary_output(outputs, &store.primary_output);
    let prof = DisplayProfile {
        id: fnv_id(&fp),
        name,
        fingerprint: fp.clone(),
        outputs: specs_from_outputs(outputs),
        primary_output,
        updated_at: now,
    };
    if let Some(slot) = store.profiles.iter_mut().find(|p| p.fingerprint == fp) {
        *slot = prof.clone();
    } else {
        store.profiles.push(prof.clone());
    }
    store.profiles.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
    save_store(&store)?;
    Ok(prof)
}

pub fn delete_profile(id: &str) -> Result<()> {
    let mut store = load_store();
    store.profiles.retain(|p| p.id != id);
    save_store(&store)
}

pub fn set_hotplug_prefs(auto_hotplug: bool, auto_open_on_new: bool) -> Result<()> {
    let mut store = load_store();
    store.auto_hotplug = auto_hotplug;
    store.auto_open_on_new = auto_open_on_new;
    save_store(&store)
}

fn notify_ui_open_display() {
    if let Ok(mut stream) = UnixStream::connect(ui_socket_path()) {
        let req = Request::UiShow {
            panel: "display".into(),
            title: None,
            value: None,
        };
        if let Ok(mut line) = serde_json::to_string(&req) {
            line.push('\n');
            let _ = stream.write_all(line.as_bytes());
        }
    }
}

/// Lightweight background display hotplug monitor.
/// Detects newly plugged or unplugged monitors, guarantees you never get left with all
/// displays off, and auto-restores matching profiles seamlessly!
pub async fn run_display_hotplug_watcher(notifs: Arc<RwLock<NotifyStore>>) {
    let mut last_fp: Option<String> = None;

    loop {
        let outputs_opt = tokio::task::spawn_blocking(niri::query_outputs)
            .await
            .ok()
            .and_then(|r| r.ok());

        if let Some(outputs) = outputs_opt
            && !outputs.is_empty()
        {
            let fp = topology_fingerprint(&outputs);
            if let Some(prev) = &last_fp
                && *prev != fp
            {
                let sfx_on = config::load_config().ui_sfx_enabled;
                sfx::play("chime", sfx_on);
                let store = load_store();
                let all_off = !outputs.iter().any(|o| o.enabled);

                if store.auto_hotplug
                    && let Some(prof) = store.profiles.iter().find(|p| p.fingerprint == fp).cloned()
                {
                    let specs = prof.outputs.clone();
                    let ok = tokio::task::spawn_blocking(move || {
                        niri::apply_outputs_batch(&specs, true).is_ok()
                    })
                    .await
                    .unwrap_or(false);
                    if ok {
                        let resolved_primary = if !prof.primary_output.is_empty() {
                            prof.primary_output.clone()
                        } else {
                            resolve_primary_output(&outputs, &store.primary_output)
                        };
                        write_sddm_display_sync(&resolved_primary);
                        let mut g = notifs.write().await;
                        g.push(
                            0,
                            "Display Studio".into(),
                            "video-display".into(),
                            format!("Profil aktif: {}", prof.name),
                            format!(
                                "{} monitor diatur otomatis sesuai profil tersimpan",
                                prof.outputs.len()
                            ),
                            1,
                            3800,
                        );
                        drop(g);
                        crate::events::emit("display");
                        crate::events::emit("notify");
                    }
                } else if all_off {
                    // Black-screen unplug rescue: wake internal panel immediately!
                    let mut rescued = specs_from_outputs(&outputs);
                    if let Some(edp) = rescued
                        .iter_mut()
                        .find(|s| s.name.starts_with("eDP") || s.name.starts_with("LVDS"))
                    {
                        edp.enabled = true;
                    } else if let Some(first) = rescued.first_mut() {
                        first.enabled = true;
                    }
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = niri::apply_outputs_batch(&rescued, false);
                    })
                    .await;
                    let mut g = notifs.write().await;
                    g.push(
                        0,
                        "Display Rescue".into(),
                        "video-display".into(),
                        "Layar internal dinyalakan otomatis".into(),
                        "Monitor eksternal dicabut — layar laptop diaktifkan kembali".into(),
                        1,
                        4200,
                    );
                    drop(g);
                    crate::events::emit("display");
                    crate::events::emit("notify");
                } else {
                    let suggested = suggest_profile_name(&outputs);
                    let mut g = notifs.write().await;
                    g.push(
                        0,
                        "Display Studio".into(),
                        "video-display".into(),
                        format!("Display berubah: {suggested}"),
                        "Tekan Mod+Shift+D untuk atur posisi & simpan profil otomatis".into(),
                        1,
                        4500,
                    );
                    drop(g);
                    crate::events::emit("display");
                    crate::events::emit("notify");
                    if store.auto_open_on_new {
                        let _ = tokio::task::spawn_blocking(notify_ui_open_display).await;
                    }
                }
            }
            last_fp = Some(fp);
        }

        tokio::time::sleep(Duration::from_millis(2500)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wibu_proto::NiriOutputMode;

    fn sample_edp() -> NiriOutputInfo {
        NiriOutputInfo {
            name: "eDP-1".into(),
            make: "Innolux".into(),
            model: "N156HMA".into(),
            enabled: true,
            modes: vec![NiriOutputMode {
                width: 1920,
                height: 1080,
                refresh_mhz: 144000,
                is_preferred: true,
            }],
            current_mode: Some(0),
            scale: 1.0,
            x: 0,
            y: 0,
            logical_w: 1920,
            logical_h: 1080,
            transform: "Normal".into(),
            physical_w_mm: 340,
            physical_h_mm: 190,
            ..Default::default()
        }
    }

    fn sample_hdmi() -> NiriOutputInfo {
        NiriOutputInfo {
            name: "HDMI-A-2".into(),
            make: "Sharp".into(),
            model: "SHARP HDMI".into(),
            enabled: true,
            modes: vec![NiriOutputMode {
                width: 1920,
                height: 1080,
                refresh_mhz: 60000,
                is_preferred: true,
            }],
            current_mode: Some(0),
            scale: 1.0,
            x: 1920,
            y: 0,
            logical_w: 1920,
            logical_h: 1080,
            transform: "Normal".into(),
            physical_w_mm: 1100,
            physical_h_mm: 620,
            ..Default::default()
        }
    }

    #[test]
    fn fingerprint_is_order_independent_and_suggests_friendly_names() {
        let a = sample_edp();
        let b = sample_hdmi();
        let fp1 = topology_fingerprint(&[a.clone(), b.clone()]);
        let fp2 = topology_fingerprint(&[b.clone(), a.clone()]);
        assert_eq!(fp1, fp2);
        assert_eq!(suggest_profile_name(std::slice::from_ref(&a)), "Laptop Solo");
        assert_eq!(suggest_profile_name(&[a.clone(), b.clone()]), "SHARP HDMI + Laptop");

        let mut a_off = a;
        a_off.enabled = false;
        assert_eq!(suggest_profile_name(&[a_off, b]), "SHARP HDMI Only");
    }

    #[test]
    fn resolves_primary_default_laptop_and_honors_override() {
        let edp = sample_edp();
        let hdmi = sample_hdmi();
        let pair = vec![hdmi.clone(), edp.clone()];
        // Default favors internal laptop panel even if external appears first
        assert_eq!(resolve_primary_output(&pair, ""), "eDP-1");
        assert_eq!(resolve_primary_output(&pair, "auto"), "eDP-1");
        // Explicit user override wins while connected & enabled
        assert_eq!(resolve_primary_output(&pair, "HDMI-A-2"), "HDMI-A-2");
        // Unplugged override falls back cleanly to laptop panel
        assert_eq!(resolve_primary_output(&[edp], "HDMI-A-2"), "eDP-1");
        // Laptop disabled falls back to enabled external monitor
        let mut edp_off = sample_edp();
        edp_off.enabled = false;
        assert_eq!(resolve_primary_output(&[edp_off, hdmi], "eDP-1"), "HDMI-A-2");
    }
}
