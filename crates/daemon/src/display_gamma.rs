//! Per-Monitor Hardware CRTC Gamma LUT Brightness & Color Warmth Controller.
//!
//! Uses Wayland's `zwlr_gamma_control_manager_v1` (natively supported by Niri on BOTH Intel
//! `eDP-1` and NVIDIA `HDMI-A-2`!) to provide silky, zero-CPU, zero-sudo brightness (15%–100%)
//! and color warmth (2700K–6500K) on ANY external TV, monitor, or projector — even when DDC/CI
//! is completely absent!
//!
//! For internal laptop panels (`eDP-*` / `LVDS-*`), brightness routes to real hardware LED
//! backlight (`/sys/class/backlight/*`) while keeping LUT warmth independent so the two never
//! double-dim.

use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_wlr::gamma_control::v1::client::{
    zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1,
    zwlr_gamma_control_v1::{self, ZwlrGammaControlV1},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GammaTarget {
    /// Logical brightness percentage (`15..=100`). For internal panels, applied as 100% on LUT
    /// because LED backlight handles brightness separately.
    pub brightness: u8,
    /// Color temperature in Kelvin (`2700..=6500`, default `6500`).
    pub temp_k: u32,
}

impl Default for GammaTarget {
    fn default() -> Self {
        Self {
            brightness: 100,
            temp_k: 6500,
        }
    }
}

/// Converts color temperature in Kelvin (`2000..=6500`) into normalized linear RGB multipliers
/// (Tanner Helland Planckian approximation, exact `(1.0, 1.0, 1.0)` at `>= 6500K`).
pub fn kelvin_to_rgb(kelvin: u32) -> (f64, f64, f64) {
    if kelvin >= 6500 {
        return (1.0, 1.0, 1.0);
    }
    let t = (kelvin.clamp(2000, 6500) as f64) / 100.0;
    let r = 1.0;
    let g = ((99.470_802_586_1 * t.ln() - 161.119_568_166_1) / 255.0).clamp(0.0, 1.0);
    let b = if t <= 19.0 {
        0.0
    } else {
        ((138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7) / 255.0).clamp(0.0, 1.0)
    };
    (r, g, b)
}

/// Builds a 16-bit planar RGB gamma ramp (`[R: size*u16][G: size*u16][B: size*u16]`)
/// for `zwlr_gamma_control_v1::set_gamma`.
pub fn build_gamma_ramp(size: usize, brightness_pct: u8, temp_k: u32) -> Vec<u8> {
    let n = size.max(2);
    let bright = (f64::from(brightness_pct.clamp(15, 100)) / 100.0).clamp(0.15, 1.0);
    let (kr, kg, kb) = kelvin_to_rgb(temp_k);
    let mut bytes = Vec::with_capacity(n * 3 * 2);
    let denom = (n - 1) as f64;
    for mult in [bright * kr, bright * kg, bright * kb] {
        for i in 0..n {
            let v = ((i as f64 / denom) * mult * 65535.0)
                .round()
                .clamp(0.0, 65535.0) as u16;
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
    }
    bytes
}

#[derive(Clone)]
pub struct GammaHandle {
    targets: Arc<Mutex<HashMap<String, GammaTarget>>>,
    global_temp_k: Arc<Mutex<Option<u32>>>,
    idle_dim_pct: Arc<Mutex<u8>>,
    tx: mpsc::Sender<()>,
}

impl GammaHandle {
    pub fn spawn(initial: HashMap<String, GammaTarget>) -> Self {
        let targets = Arc::new(Mutex::new(initial));
        let global_temp_k = Arc::new(Mutex::new(None));
        let idle_dim_pct = Arc::new(Mutex::new(100u8));
        let (tx, rx) = mpsc::channel::<()>();
        let t_clone = targets.clone();
        let g_clone = global_temp_k.clone();
        let d_clone = idle_dim_pct.clone();
        let _ = std::thread::Builder::new()
            .name("wibu-gamma".into())
            .spawn(move || run_gamma_thread(t_clone, g_clone, d_clone, rx));
        Self {
            targets,
            global_temp_k,
            idle_dim_pct,
            tx,
        }
    }

    pub fn set_output_lut(&self, name: &str, brightness: u8, temp_k: u32) {
        let tgt = GammaTarget {
            brightness: brightness.clamp(15, 100),
            temp_k: temp_k.clamp(2700, 6500),
        };
        if let Ok(mut g) = self.targets.lock() {
            g.insert(name.to_string(), tgt);
        }
        let _ = self.tx.send(());
    }

    /// Global Night Light overlay (e.g. from Control Hub) that composes seamlessly
    /// with per-monitor brightness & warmth without spawning conflicting `wlsunset`.
    pub fn set_global_night_light(&self, temp_k: Option<u32>) {
        let clean = temp_k.map(|k| k.clamp(2500, 6500)).filter(|&k| k < 6500);
        if let Ok(mut g) = self.global_temp_k.lock() {
            *g = clean;
        }
        let _ = self.tx.send(());
    }

    /// Temporary idle auto-dim multiplier (`15..=100%`) applied without mutating saved prefs.
    pub fn set_idle_dim_pct(&self, pct: u8) {
        if let Ok(mut g) = self.idle_dim_pct.lock() {
            *g = pct.clamp(15, 100);
        }
        let _ = self.tx.send(());
    }
}

struct OutputSlot {
    wl_global: u32,
    wl_output: wl_output::WlOutput,
    name: Option<String>,
    control: Option<ZwlrGammaControlV1>,
    gamma_size: Option<u32>,
    failed: bool,
    applied: Option<GammaTarget>,
}

struct GammaClientState {
    mgr: Option<ZwlrGammaControlManagerV1>,
    outputs: Vec<OutputSlot>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for GammaClientState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => {
                if interface == "zwlr_gamma_control_manager_v1" {
                    let mgr = registry.bind::<ZwlrGammaControlManagerV1, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    );
                    state.mgr = Some(mgr);
                    // Attach gamma control to any outputs discovered before the manager
                    for slot in &mut state.outputs {
                        if slot.control.is_none()
                            && !slot.failed
                            && let Some(ref m) = state.mgr
                        {
                            slot.control = Some(m.get_gamma_control(&slot.wl_output, qh, slot.wl_global));
                        }
                    }
                } else if interface == "wl_output" {
                    let out = registry.bind::<wl_output::WlOutput, _, _>(
                        name,
                        version.min(4),
                        qh,
                        name,
                    );
                    let control = state
                        .mgr
                        .as_ref()
                        .map(|m| m.get_gamma_control(&out, qh, name));
                    state.outputs.push(OutputSlot {
                        wl_global: name,
                        wl_output: out,
                        name: None,
                        control,
                        gamma_size: None,
                        failed: false,
                        applied: None,
                    });
                }
            }
            wl_registry::Event::GlobalRemove { name } => {
                state.outputs.retain(|s| s.wl_global != name);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for GammaClientState {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        global_id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event
            && let Some(slot) = state.outputs.iter_mut().find(|s| s.wl_global == *global_id)
        {
            slot.name = Some(name);
            slot.applied = None;
        }
    }
}

impl Dispatch<ZwlrGammaControlV1, u32> for GammaClientState {
    fn event(
        state: &mut Self,
        _: &ZwlrGammaControlV1,
        event: zwlr_gamma_control_v1::Event,
        global_id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(slot) = state.outputs.iter_mut().find(|s| s.wl_global == *global_id) else {
            return;
        };
        match event {
            zwlr_gamma_control_v1::Event::GammaSize { size } => {
                slot.gamma_size = Some(size);
                slot.applied = None;
            }
            zwlr_gamma_control_v1::Event::Failed => {
                slot.failed = true;
                slot.control = None;
            }
            _ => {}
        }
    }
}

delegate_noop!(GammaClientState: ignore ZwlrGammaControlManagerV1);

fn apply_ramp_to_control(ctrl: &ZwlrGammaControlV1, size: u32, tgt: GammaTarget) -> bool {
    let bytes = build_gamma_ramp(size as usize, tgt.brightness, tgt.temp_k);
    let rt = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let path = rt.join(format!(
        ".wibu-gamma-{}-{}.bin",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    let Ok(mut f) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
    else {
        return false;
    };
    let _ = std::fs::remove_file(&path);
    if f.write_all(&bytes).is_err() || f.flush().is_err() || f.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }
    ctrl.set_gamma(f.as_fd());
    true
}

fn sync_all_outputs(
    state: &mut GammaClientState,
    targets: &Arc<Mutex<HashMap<String, GammaTarget>>>,
    global_temp_k: &Arc<Mutex<Option<u32>>>,
    idle_dim_pct: &Arc<Mutex<u8>>,
) {
    let map = targets.lock().map(|g| g.clone()).unwrap_or_default();
    let global_k = global_temp_k.lock().ok().and_then(|g| *g);
    let dim_pct = idle_dim_pct.lock().map(|g| *g).unwrap_or(100);
    for slot in &mut state.outputs {
        if slot.failed {
            continue;
        }
        let (Some(name), Some(size), Some(ctrl)) =
            (&slot.name, slot.gamma_size, &slot.control)
        else {
            continue;
        };
        let is_internal = name.starts_with("eDP") || name.starts_with("LVDS");
        let raw_tgt = map.get(name).copied().unwrap_or_default();
        let eff_temp = match global_k {
            Some(gk) => raw_tgt.temp_k.min(gk),
            None => raw_tgt.temp_k,
        };
        // Internal panel brightness uses real LED backlight; only apply Kelvin warmth on LUT!
        let eff_bright = if is_internal {
            100
        } else {
            ((u16::from(raw_tgt.brightness) * u16::from(dim_pct)) / 100).clamp(15, 100) as u8
        };
        let effective = GammaTarget {
            brightness: eff_bright,
            temp_k: eff_temp,
        };
        if slot.applied == Some(effective) {
            continue;
        }
        // Only write LUT when modified OR resetting back to neutral after prior modification
        if effective == GammaTarget::default() && slot.applied.is_none() {
            slot.applied = Some(effective);
            continue;
        }
        if apply_ramp_to_control(ctrl, size, effective) {
            slot.applied = Some(effective);
        }
    }
}

fn run_gamma_thread(
    targets: Arc<Mutex<HashMap<String, GammaTarget>>>,
    global_temp_k: Arc<Mutex<Option<u32>>>,
    idle_dim_pct: Arc<Mutex<u8>>,
    rx: mpsc::Receiver<()>,
) {
    loop {
        let Ok(conn) = Connection::connect_to_env() else {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        let mut queue = conn.new_event_queue::<GammaClientState>();
        let qh = queue.handle();
        let display = conn.display();
        let _registry = display.get_registry(&qh, ());
        let mut state = GammaClientState {
            mgr: None,
            outputs: Vec::new(),
        };

        // Initial two roundtrips discover wl_outputs, output names, and gamma_size
        if queue.roundtrip(&mut state).is_err() || queue.roundtrip(&mut state).is_err() {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        sync_all_outputs(&mut state, &targets, &global_temp_k, &idle_dim_pct);
        let _ = conn.flush();

        loop {
            // Wake immediately on brightness/warmth/idle command, or poll every 1.2s for hotplug outputs
            let _ = rx.recv_timeout(Duration::from_millis(1200));
            while rx.try_recv().is_ok() {}

            sync_all_outputs(&mut state, &targets, &global_temp_k, &idle_dim_pct);
            // Non-blocking-safe roundtrip flushes set_gamma AND collects any hotplug/gamma_size events
            if queue.roundtrip(&mut state).is_err() {
                break;
            }
            // Apply LUT immediately if roundtrip just discovered a hotplugged output's gamma_size
            sync_all_outputs(&mut state, &targets, &global_temp_k, &idle_dim_pct);
            if conn.flush().is_err() {
                break;
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kelvin_and_gamma_ramp_scale_cleanly() {
        assert_eq!(kelvin_to_rgb(6500), (1.0, 1.0, 1.0));
        let (r, g, b) = kelvin_to_rgb(3500);
        assert!((r - 1.0).abs() < 1e-6);
        assert!(g > 0.6 && g < 0.9);
        assert!(b > 0.3 && b < g);

        let full = build_gamma_ramp(256, 100, 6500);
        assert_eq!(full.len(), 256 * 3 * 2);
        let first_r = u16::from_ne_bytes([full[0], full[1]]);
        let last_r = u16::from_ne_bytes([full[255 * 2], full[255 * 2 + 1]]);
        assert_eq!(first_r, 0);
        assert_eq!(last_r, 65535);

        let half = build_gamma_ramp(256, 50, 6500);
        let half_last_r = u16::from_ne_bytes([half[255 * 2], half[255 * 2 + 1]]);
        assert!((i32::from(half_last_r) - 32768).abs() <= 2);

        // Safety clamp: 0% clamps to >= 15% so external screen never goes pitch black
        let clamped = build_gamma_ramp(256, 0, 6500);
        let clamped_last = u16::from_ne_bytes([clamped[255 * 2], clamped[255 * 2 + 1]]);
        assert!(clamped_last >= 9800);
    }
}
