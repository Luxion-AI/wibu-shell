//! Live system resource & process monitor inside `wibud`.
//!
//! Reads Linux `/proc/stat`, `/proc/meminfo`, `/proc/<pid>/*`, `/sys/class/hwmon`,
//! Intel iGPU `/sys/class/drm`, and optional throttled `nvidia-smi` (ONLY when the
//! dGPU PCI runtime status is already `active` so sleeping Optimus GPUs never wake!).

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use wibu_proto::{ProcessEntry, SysMonitorSnapshot};

#[derive(Default)]
pub struct SysMonStore {
    prev_total: (u64, u64),
    prev_cores: Vec<(u64, u64)>,
    prev_procs: HashMap<u32, u64>,
    last_gpu_poll: Option<Instant>,
    cached_gpu: CachedGpu,
}

#[derive(Clone, Default)]
struct CachedGpu {
    name: String,
    util_pct: Option<u8>,
    temp_c: Option<f32>,
    vram_used_mb: Option<u64>,
    vram_total_mb: Option<u64>,
    freq_mhz: Option<u32>,
}

fn current_uid() -> u32 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| parse_uid_line(&s))
        .unwrap_or(1000)
}

fn parse_uid_line(status: &str) -> Option<u32> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

pub fn parse_proc_stat(raw: &str) -> ((u64, u64), Vec<(u64, u64)>) {
    let mut total = (0u64, 0u64);
    let mut cores = Vec::new();
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else { continue };
        if !tag.starts_with("cpu") {
            continue;
        }
        let nums: Vec<u64> = parts.filter_map(|p| p.parse::<u64>().ok()).collect();
        if nums.len() < 4 {
            continue;
        }
        let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
        let sum: u64 = nums.iter().sum();
        if tag == "cpu" {
            total = (sum, idle);
        } else {
            cores.push((sum, idle));
        }
    }
    (total, cores)
}

pub fn parse_meminfo(raw: &str) -> (u64, u64, u64, u64) {
    let mut mem_total = 0u64;
    let mut mem_avail = 0u64;
    let mut swap_total = 0u64;
    let mut swap_free = 0u64;
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        match key {
            "MemTotal:" => mem_total = val,
            "MemAvailable:" => mem_avail = val,
            "SwapTotal:" => swap_total = val,
            "SwapFree:" => swap_free = val,
            _ => {}
        }
    }
    let used = mem_total.saturating_sub(mem_avail) / 1024;
    let total = mem_total / 1024;
    let sw_used = swap_total.saturating_sub(swap_free) / 1024;
    let sw_total = swap_total / 1024;
    (used, total, sw_used, sw_total)
}

fn pct_delta(prev: (u64, u64), cur: (u64, u64)) -> f32 {
    let dt = cur.0.saturating_sub(prev.0);
    let di = cur.1.saturating_sub(prev.1);
    if dt == 0 {
        return 0.0;
    }
    ((dt.saturating_sub(di) as f32) / (dt as f32) * 100.0).clamp(0.0, 100.0)
}

fn read_uptime_secs() -> u64 {
    fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .map(|v| v as u64)
        .unwrap_or(0)
}

fn read_hwmon_temps_and_fan() -> (Option<f32>, Option<f32>, Option<u32>) {
    let mut cpu_temp: Option<f32> = None;
    let mut gpu_temp: Option<f32> = None;
    let mut fan_rpm: Option<u32> = None;

    let Ok(rd) = fs::read_dir("/sys/class/hwmon") else {
        return (None, None, None);
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let name = fs::read_to_string(p.join("name"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();

        if matches!(name.as_str(), "coretemp" | "k10temp" | "zenpower" | "acpitz")
            && cpu_temp.is_none()
            && let Ok(raw) = fs::read_to_string(p.join("temp1_input"))
            && let Ok(mc) = raw.trim().parse::<f32>()
        {
            cpu_temp = Some(mc / 1000.0);
        }
        if (name.contains("amdgpu") || name.contains("nouveau") || name.contains("nvidia"))
            && gpu_temp.is_none()
            && let Ok(raw) = fs::read_to_string(p.join("temp1_input"))
            && let Ok(mc) = raw.trim().parse::<f32>()
        {
            gpu_temp = Some(mc / 1000.0);
        }
        if fan_rpm.is_none()
            && let Ok(raw) = fs::read_to_string(p.join("fan1_input"))
            && let Ok(rpm) = raw.trim().parse::<u32>()
            && rpm > 0
        {
            fan_rpm = Some(rpm);
        }
    }
    (cpu_temp, gpu_temp, fan_rpm)
}

/// Checks if an NVIDIA PCI device is ALREADY awake (`active`) before invoking `nvidia-smi`,
/// guaranteeing we NEVER wake a suspended Optimus dGPU!
fn nvidia_dgpu_is_awake() -> bool {
    let Ok(rd) = fs::read_dir("/sys/bus/pci/devices") else {
        return false;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let vendor = fs::read_to_string(p.join("vendor")).unwrap_or_default();
        if vendor.trim().eq_ignore_ascii_case("0x10de") {
            let class = fs::read_to_string(p.join("class")).unwrap_or_default();
            // VGA (0x0300xx) or 3D controller (0x0302xx)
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

fn poll_gpu_info() -> CachedGpu {
    // 1. Check if NVIDIA dGPU is awake (non-intrusive runtime_status check first)
    if nvidia_dgpu_is_awake()
        && let Ok(out) = Command::new("nvidia-smi")
            .args([
                "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total,clocks.gr",
                "--format=csv,noheader,nounits",
            ])
            .output()
        && out.status.success()
    {
        let line = String::from_utf8_lossy(&out.stdout);
        if let Some(first) = line.lines().next() {
            let cols: Vec<&str> = first.split(',').map(str::trim).collect();
            if cols.len() >= 6 {
                return CachedGpu {
                    name: cols[0].to_string(),
                    util_pct: cols[1].parse::<u8>().ok(),
                    temp_c: cols[2].parse::<f32>().ok(),
                    vram_used_mb: cols[3].parse::<u64>().ok(),
                    vram_total_mb: cols[4].parse::<u64>().ok(),
                    freq_mhz: cols[5].parse::<u32>().ok(),
                };
            }
        }
    }

    // 2. Fallback: Intel iGPU frequency from sysfs (0 wakeups, 0 GPU context)
    for card in ["card0", "card1", "card2"] {
        let base = Path::new("/sys/class/drm").join(card);
        let freq_p = base.join("gt_cur_freq_mhz");
        if let Ok(cur_s) = fs::read_to_string(&freq_p)
            && let Ok(cur) = cur_s.trim().parse::<u32>()
        {
            // Never fabricate a fake load% from clock ratio — an idling iGPU would
            // otherwise show a scary "100%". Report the real MHz and leave util unknown.
            return CachedGpu {
                name: "Intel iGPU (Sleep)".to_string(),
                util_pct: None,
                temp_c: None,
                vram_used_mb: None,
                vram_total_mb: None,
                freq_mhz: Some(cur),
            };
        }
    }

    CachedGpu {
        name: "Integrated GPU".into(),
        ..Default::default()
    }
}

fn read_proc_entry(
    pid: u32,
    my_uid: u32,
    page_bytes: u64,
    dt_total: u64,
    num_cpus: f32,
    prev_procs: &HashMap<u32, u64>,
    next_procs: &mut HashMap<u32, u64>,
) -> Option<ProcessEntry> {
    let base = format!("/proc/{pid}");
    let stat = fs::read_to_string(format!("{base}/stat")).ok()?;
    let rparen = stat.rfind(')')?;
    let lparen = stat.find('(')?;
    // Malformed /proc/<pid>/stat must never panic — clamp slices with bounds-checked get().
    if lparen >= rparen {
        return None;
    }
    let comm = stat.get(lparen + 1..rparen)?.to_string();
    let fields: Vec<&str> = stat.get(rparen + 2..)?.split_whitespace().collect();
    if fields.len() < 15 {
        return None;
    }
    let utime: u64 = fields[11].parse().ok()?;
    let stime: u64 = fields[12].parse().ok()?;
    let proc_time = utime.saturating_add(stime);
    next_procs.insert(pid, proc_time);

    let cpu_pct = if let Some(&prev) = prev_procs.get(&pid)
        && dt_total > 0
    {
        let dp = proc_time.saturating_sub(prev) as f32;
        ((dp / dt_total as f32) * 100.0 * num_cpus).clamp(0.0, 100.0 * num_cpus)
    } else {
        0.0
    };

    let rss_pages: u64 = fs::read_to_string(format!("{base}/statm"))
        .ok()
        .and_then(|s| s.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0);
    let mem_mb = (rss_pages * page_bytes) as f32 / (1024.0 * 1024.0);

    let uid = fs::read_to_string(format!("{base}/status"))
        .ok()
        .and_then(|s| parse_uid_line(&s))
        .unwrap_or(u32::MAX);

    let cmd = fs::read(format!("{base}/cmdline"))
        .ok()
        .map(|bytes| {
            let parts: Vec<String> = bytes
                .split(|&b| b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).to_string())
                .collect();
            parts.join(" ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| comm.clone());

    Some(ProcessEntry {
        pid,
        name: comm,
        cmd,
        cpu_pct,
        mem_mb,
        user_owned: uid == my_uid,
    })
}

fn seed_proc_times() -> HashMap<u32, u64> {
    let mut map = HashMap::new();
    let Ok(rd) = fs::read_dir("/proc") else {
        return map;
    };
    for ent in rd.flatten() {
        let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        let Some(rparen) = stat.rfind(')') else {
            continue;
        };
        let Some(fields_str) = stat.get(rparen + 2..) else {
            continue;
        };
        let fields: Vec<&str> = fields_str.split_whitespace().collect();
        if fields.len() >= 13
            && let (Ok(utime), Ok(stime)) = (fields[11].parse::<u64>(), fields[12].parse::<u64>())
        {
            map.insert(pid, utime.saturating_add(stime));
        }
    }
    map
}

pub fn gather_snapshot(store: &mut SysMonStore) -> SysMonitorSnapshot {
    // First poll ever: seed both /proc/stat AND per-process CPU times, pause briefly,
    // then re-read so the opening System Monitor shows real CPU% on both totals & rows.
    let stat_raw = if store.prev_total.0 == 0 {
        let seed_raw = fs::read_to_string("/proc/stat").unwrap_or_default();
        let (seed_total, seed_cores) = parse_proc_stat(&seed_raw);
        let seed_procs = seed_proc_times();
        std::thread::sleep(Duration::from_millis(60));
        store.prev_total = seed_total;
        store.prev_cores = seed_cores;
        store.prev_procs = seed_procs;
        fs::read_to_string("/proc/stat").unwrap_or_default()
    } else {
        fs::read_to_string("/proc/stat").unwrap_or_default()
    };
    let (cur_total, cur_cores) = parse_proc_stat(&stat_raw);
    let dt_total = cur_total.0.saturating_sub(store.prev_total.0);

    let cpu_pct = if store.prev_total.0 > 0 {
        pct_delta(store.prev_total, cur_total)
    } else {
        0.0
    };
    let per_core: Vec<f32> = cur_cores
        .iter()
        .enumerate()
        .map(|(i, &cur)| {
            store
                .prev_cores
                .get(i)
                .map(|&prev| pct_delta(prev, cur))
                .unwrap_or(0.0)
        })
        .collect();

    let mem_raw = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let (mem_used_mb, mem_total_mb, swap_used_mb, swap_total_mb) = parse_meminfo(&mem_raw);
    let (cpu_temp_c, hw_gpu_temp, fan_rpm) = read_hwmon_temps_and_fan();

    // Throttle GPU sysfs/nvidia-smi polling to every 2 seconds
    if store
        .last_gpu_poll
        .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
    {
        store.cached_gpu = poll_gpu_info();
        store.last_gpu_poll = Some(Instant::now());
    }

fn os_page_size() -> u64 {
    if let Ok(bytes) = fs::read("/proc/self/auxv") {
        let step = std::mem::size_of::<usize>() * 2;
        for chunk in bytes.chunks_exact(step) {
            let half = step / 2;
            let key = if half == 8 {
                u64::from_ne_bytes(chunk[0..8].try_into().unwrap_or([0; 8]))
            } else {
                u32::from_ne_bytes(chunk[0..4].try_into().unwrap_or([0; 4])) as u64
            };
            if key == 6 {
                // AT_PAGESZ
                let val = if half == 8 {
                    u64::from_ne_bytes(chunk[8..16].try_into().unwrap_or([0; 8]))
                } else {
                    u32::from_ne_bytes(chunk[4..8].try_into().unwrap_or([0; 4])) as u64
                };
                if val > 0 {
                    return val;
                }
            }
        }
    }
    4096
}

    let my_uid = current_uid();
    let page_bytes = os_page_size();
    let num_cpus = cur_cores.len().max(1) as f32;
    let mut next_procs = HashMap::new();
    let mut procs = Vec::new();
    if let Ok(rd) = fs::read_dir("/proc") {
        for ent in rd.flatten() {
            if let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>()
                && let Some(pe) = read_proc_entry(
                    pid,
                    my_uid,
                    page_bytes,
                    dt_total,
                    num_cpus,
                    &store.prev_procs,
                    &mut next_procs,
                )
                && (pe.mem_mb >= 4.0 || pe.cpu_pct >= 0.2)
            {
                procs.push(pe);
            }
        }
    }

    procs.sort_by(|a, b| {
        b.cpu_pct
            .partial_cmp(&a.cpu_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.mem_mb
                    .partial_cmp(&a.mem_mb)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    procs.truncate(36);

    store.prev_total = cur_total;
    store.prev_cores = cur_cores;
    store.prev_procs = next_procs;

    SysMonitorSnapshot {
        cpu_pct,
        per_core,
        mem_used_mb,
        mem_total_mb,
        swap_used_mb,
        swap_total_mb,
        cpu_temp_c,
        gpu_temp_c: store.cached_gpu.temp_c.or(hw_gpu_temp),
        gpu_name: store.cached_gpu.name.clone(),
        gpu_util_pct: store.cached_gpu.util_pct,
        gpu_vram_used_mb: store.cached_gpu.vram_used_mb,
        gpu_vram_total_mb: store.cached_gpu.vram_total_mb,
        gpu_freq_mhz: store.cached_gpu.freq_mhz,
        fan_rpm,
        uptime_secs: read_uptime_secs(),
        processes: procs,
    }
}

/// Safely terminates a user-owned process (`SIGTERM` or `SIGKILL`), rejecting PID <= 1,
/// `wibud` itself, or any process owned by another UID.
pub fn kill_process(pid: u32, force: bool) -> Result<String, String> {
    if pid <= 1 || pid == std::process::id() {
        return Err("PID sistem dilindungi dan tidak dapat dihentikan".into());
    }
    let my_uid = current_uid();
    let status = fs::read_to_string(format!("/proc/{pid}/status"))
        .map_err(|_| format!("Proses PID {pid} tidak ditemukan"))?;
    let proc_uid = parse_uid_line(&status).ok_or_else(|| "Gagal membaca pemilik proses".to_string())?;
    if proc_uid != my_uid {
        return Err("Hanya proses milik user saat ini yang bisa dihentikan".into());
    }
    let sig = if force { "-9" } else { "-15" };
    let st = Command::new("kill")
        .args([sig, &pid.to_string()])
        .status()
        .map_err(|e| format!("gagal memanggil kill: {e}"))?;
    if st.success() {
        Ok(format!(
            "Sinyal {} terkirim ke PID {pid}",
            if force { "SIGKILL" } else { "SIGTERM" }
        ))
    } else {
        Err(format!("Gagal menghentikan PID {pid}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_and_meminfo_accurately() {
        let stat = "cpu  100 20 30 850 0 0 0 0 0 0\ncpu0 50 10 15 425 0 0 0 0 0 0\ncpu1 50 10 15 425 0 0 0 0 0 0\n";
        let (tot, cores) = parse_proc_stat(stat);
        assert_eq!(tot, (1000, 850));
        assert_eq!(cores.len(), 2);
        assert!((pct_delta((0, 0), tot) - 15.0).abs() < 0.01);

        let mem = "MemTotal:       16384000 kB\nMemAvailable:    8192000 kB\nSwapTotal:       4096000 kB\nSwapFree:        3072000 kB\n";
        let (used, total, sw_u, sw_t) = parse_meminfo(mem);
        assert_eq!(total, 16000);
        assert_eq!(used, 8000);
        assert_eq!(sw_t, 4000);
        assert_eq!(sw_u, 1000);
    }

    #[test]
    fn kill_process_rejects_protected_pids() {
        assert!(kill_process(0, false).is_err());
        assert!(kill_process(1, true).is_err());
        assert!(kill_process(std::process::id(), false).is_err());
    }
}
