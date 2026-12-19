#[derive(Debug, Clone)]
pub struct UiConfig {
    pub depth_effect: String,
    pub osd_timeout_ms: u64,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            depth_effect: "2.5d".into(),
            osd_timeout_ms: 1600,
        }
    }
}

pub fn load_ui_config() -> UiConfig {
    let mut cfg = UiConfig::default();
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    let Ok(raw) = std::fs::read_to_string(base.join("wibu-shell/config.toml")) else {
        return cfg;
    };
    for line in raw.lines() {
        let s = line.trim();
        if s.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = s.split_once('=') {
            let key = k.trim();
            let val = v
                .split('#')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            match key {
                "depth_effect" if !val.is_empty() => cfg.depth_effect = val.to_ascii_lowercase(),
                "osd_timeout_ms" => {
                    if let Ok(ms) = val.parse::<u64>() {
                        cfg.osd_timeout_ms = ms.clamp(400, 10_000);
                    }
                }
                _ => {}
            }
        }
    }
    cfg
}

pub fn local_clock_string() -> String {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return String::from("--:--");
        }
        let mut buf = [0u8; 32];
        let fmt = c"%a %d %b • %H:%M";
        let len = libc::strftime(
            buf.as_mut_ptr() as *mut libc::c_char,
            buf.len(),
            fmt.as_ptr(),
            &tm,
        );
        if len == 0 {
            return String::from("--:--");
        }
        String::from_utf8_lossy(&buf[..len]).to_string()
    }
}

pub fn local_hm_and_date() -> (String, String) {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return ("--:--".into(), "---".into());
        }
        let mut hm_buf = [0u8; 16];
        let hm_len = libc::strftime(
            hm_buf.as_mut_ptr() as *mut libc::c_char,
            hm_buf.len(),
            c"%H:%M".as_ptr(),
            &tm,
        );
        let mut dt_buf = [0u8; 32];
        let dt_len = libc::strftime(
            dt_buf.as_mut_ptr() as *mut libc::c_char,
            dt_buf.len(),
            c"%a, %d %b".as_ptr(),
            &tm,
        );
        let hm = if hm_len == 0 {
            "--:--".into()
        } else {
            String::from_utf8_lossy(&hm_buf[..hm_len]).to_string()
        };
        let dt = if dt_len == 0 {
            "---".into()
        } else {
            String::from_utf8_lossy(&dt_buf[..dt_len]).to_string()
        };
        (hm, dt)
    }
}

pub fn read_proc_net_totals() -> (u64, u64) {
    let Ok(raw) = std::fs::read_to_string("/proc/net/dev") else {
        return (0, 0);
    };
    let mut rx = 0u64;
    let mut tx = 0u64;
    for line in raw.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        if iface.trim() == "lo" {
            continue;
        }
        let cols: Vec<&str> = rest.split_whitespace().collect();
        if cols.len() >= 9 {
            rx = rx.saturating_add(cols[0].parse::<u64>().unwrap_or(0));
            tx = tx.saturating_add(cols[8].parse::<u64>().unwrap_or(0));
        }
    }
    (rx, tx)
}
