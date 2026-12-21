#[derive(Debug, Clone)]
pub struct UiConfig {
    pub depth_effect: String,
    pub osd_timeout_ms: u64,
    pub auto_show_bar: bool,
    pub auto_show_dock: bool,
    pub dock_position: String,
    pub bar_style: String,
    pub bar_show_updates: bool,
    pub bar_show_kb_layout: bool,
    pub updates_check_aur: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            depth_effect: "2.5d".into(),
            osd_timeout_ms: 1600,
            auto_show_bar: true,
            auto_show_dock: true,
            dock_position: "left".into(),
            bar_style: "float".into(),
            bar_show_updates: true,
            bar_show_kb_layout: false,
            updates_check_aur: true,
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
                "auto_show_bar" => {
                    cfg.auto_show_bar = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                }
                "auto_show_dock" => {
                    cfg.auto_show_dock = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                }
                "dock_position" if !val.is_empty() => {
                    let p = val.to_ascii_lowercase();
                    if matches!(p.as_str(), "left" | "right" | "bottom") {
                        cfg.dock_position = p;
                    }
                }
                "bar_style" if !val.is_empty() => {
                    let s = val.to_ascii_lowercase();
                    if matches!(s.as_str(), "float" | "capsule" | "straight" | "transparent") {
                        cfg.bar_style = s;
                    }
                }
                "bar_show_updates" => {
                    cfg.bar_show_updates = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                }
                "bar_show_kb_layout" => {
                    cfg.bar_show_kb_layout = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                }
                "updates_check_aur" => {
                    cfg.updates_check_aur = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
                }
                _ => {}
            }
        }
    }
    cfg
}

pub fn local_hm_and_date() -> (String, String) {
    local_clock_formatted(true, false)
}

pub fn local_clock_formatted(clock_24h: bool, clock_seconds: bool) -> (String, String) {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return ("--:--".into(), "---".into());
        }
        let fmt = match (clock_24h, clock_seconds) {
            (true, false) => c"%H:%M",
            (true, true) => c"%H:%M:%S",
            (false, false) => c"%I:%M %p",
            (false, true) => c"%I:%M:%S %p",
        };
        let mut hm_buf = [0u8; 24];
        let hm_len = libc::strftime(
            hm_buf.as_mut_ptr() as *mut libc::c_char,
            hm_buf.len(),
            fmt.as_ptr(),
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

#[derive(Debug, Clone)]
pub struct CalendarInfo {
    pub year: i32,
    pub month1: u32,
    pub month_name: String,
    pub weekday_short: String,
    pub weekday_full: String,
    pub today_mon0: u32,
    pub today_num: u32,
    pub is_current_month: bool,
    pub week_num: u32,
    pub days_left: u32,
    pub days_in_month: u32,
    pub prev_month_days: u32,
    pub first_weekday_mon0: u32,
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn month_days(year: i32, month1: i32) -> u32 {
    match month1 {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

pub fn local_calendar_info_offset(month_offset: i32) -> CalendarInfo {
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let wd_short = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
    let wd_full = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return CalendarInfo {
                year: 2026,
                month1: 1,
                month_name: "January".into(),
                weekday_short: "THU".into(),
                weekday_full: "Thursday".into(),
                today_mon0: 3,
                today_num: 1,
                is_current_month: true,
                week_num: 1,
                days_left: 30,
                days_in_month: 31,
                prev_month_days: 31,
                first_weekday_mon0: 3,
            };
        }
        let cur_year = tm.tm_year + 1900;
        let cur_month0 = tm.tm_mon;
        let total_m = cur_year * 12 + cur_month0 + month_offset;
        let year = total_m.div_euclid(12);
        let month0 = total_m.rem_euclid(12);
        let month1 = (month0 + 1) as u32;
        let days_in_month = month_days(year, month1 as i32);
        let (prev_y, prev_m) = if month1 == 1 {
            (year - 1, 12)
        } else {
            (year, (month1 - 1) as i32)
        };
        let prev_month_days = month_days(prev_y, prev_m);

        let mut first: libc::tm = std::mem::zeroed();
        first.tm_year = year - 1900;
        first.tm_mon = month0;
        first.tm_mday = 1;
        first.tm_hour = 12;
        libc::mktime(&mut first);
        let first_weekday_mon0 = ((first.tm_wday + 6) % 7) as u32;

        let today_num = tm.tm_mday.max(1) as u32;
        let today_mon0 = ((tm.tm_wday + 6) % 7) as u32;
        let wday_idx = (tm.tm_wday.clamp(0, 6)) as usize;
        let mut week_buf = [0u8; 8];
        let wlen = libc::strftime(
            week_buf.as_mut_ptr() as *mut libc::c_char,
            week_buf.len(),
            c"%V".as_ptr(),
            &tm,
        );
        let week_num = String::from_utf8_lossy(&week_buf[..wlen])
            .trim()
            .parse::<u32>()
            .unwrap_or(1);

        CalendarInfo {
            year,
            month1,
            month_name: months[month0 as usize].to_string(),
            weekday_short: wd_short[wday_idx].to_string(),
            weekday_full: wd_full[wday_idx].to_string(),
            today_mon0,
            today_num,
            is_current_month: month_offset == 0,
            week_num,
            days_left: days_in_month.saturating_sub(today_num),
            days_in_month,
            prev_month_days,
            first_weekday_mon0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ActiveAppIcon {
    Png(iced::widget::image::Handle),
    Svg(iced::widget::svg::Handle),
    None,
}

pub fn match_app_icon_path(apps: &[wibu_proto::AppEntry], app_id: &str) -> Option<String> {
    let needle = app_id.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    let needle_short = needle.rsplit('.').next().unwrap_or(&needle);

    let pick = |pred: &dyn Fn(&wibu_proto::AppEntry) -> bool| -> Option<String> {
        apps.iter()
            .find(|a| a.icon_path.is_some() && pred(a))
            .and_then(|a| a.icon_path.clone())
    };

    // 1. Exact id / name match
    if let Some(p) = pick(&|a| {
        let id = a.id.to_ascii_lowercase();
        let nm = a.name.to_ascii_lowercase();
        id == needle || id == format!("{needle}.desktop") || nm == needle
    }) {
        return Some(p);
    }
    // 2. Exec binary basename match (e.g., "firefox" -> "/usr/bin/firefox")
    if let Some(p) = pick(&|a| {
        a.exec
            .first()
            .and_then(|e| std::path::Path::new(e).file_name())
            .and_then(|f| f.to_str())
            .map(|s| s.eq_ignore_ascii_case(&needle) || s.eq_ignore_ascii_case(needle_short))
            .unwrap_or(false)
    }) {
        return Some(p);
    }
    // 3. Reverse-DNS suffix / substring fallback
    pick(&|a| {
        let id = a.id.to_ascii_lowercase();
        let nm = a.name.to_ascii_lowercase();
        id.ends_with(&format!(".{needle_short}.desktop"))
            || id.ends_with(&format!(".{needle_short}"))
            || nm.contains(needle_short)
            || id.contains(needle_short)
    })
}

pub fn load_app_icon_handle(path: &str) -> ActiveAppIcon {
    let p = std::path::Path::new(path);
    if !p.is_file() {
        return ActiveAppIcon::None;
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "svg" {
        ActiveAppIcon::Svg(iced::widget::svg::Handle::from_path(p))
    } else {
        ActiveAppIcon::Png(iced::widget::image::Handle::from_path(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wibu_proto::{AppEntry, AppKind};

    #[test]
    fn matches_real_app_icons() {
        let apps = vec![AppEntry {
            id: "org.mozilla.firefox.desktop".into(),
            name: "Firefox".into(),
            kind: AppKind::Desktop,
            icon_path: Some("/usr/share/icons/hicolor/scalable/apps/firefox.svg".into()),
            keywords: String::new(),
            exec: vec!["/usr/bin/firefox".into()],
            working_dir: None,
            launch_count: 3,
        }];
        assert_eq!(
            match_app_icon_path(&apps, "firefox").as_deref(),
            Some("/usr/share/icons/hicolor/scalable/apps/firefox.svg")
        );
        assert_eq!(month_days(2024, 2), 29);
        assert_eq!(month_days(2026, 2), 28);
    }
}
