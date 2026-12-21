//! Arch & AUR package updates checker inside `wibud`.
//!
//! Uses `checkupdates` (from `pacman-contrib` — safe private sync DB copy, zero root!)
//! and optionally `paru -Qua` / `yay -Qua` for AUR updates.

use crate::notifications::{self, NotifyStore};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use wibu_proto::{PackageUpdate, ShellConfig, UpdatesSnapshot};

const CHECK_INTERVAL_SECS: u64 = 45 * 60;
const NUDGE_THRESHOLD: u32 = 25;

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn parse_pacman_update_lines(raw: &str, is_aur: bool, limit: usize) -> (u32, Vec<PackageUpdate>) {
    let mut total = 0u32;
    let mut list = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() < 4 || cols[2] != "->" {
            continue;
        }
        total += 1;
        if list.len() < limit {
            list.push(PackageUpdate {
                name: cols[0].to_string(),
                old_ver: cols[1].to_string(),
                new_ver: cols[3].to_string(),
                is_aur,
            });
        }
    }
    (total, list)
}

fn check_wibu_self_update() -> (u32, String) {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let repo_dir = home.join("Projects/wibu-shell");
    if !repo_dir.join(".git").exists() {
        return (0, String::new());
    }
    let _ = Command::new("git")
        .args(["-C", &repo_dir.to_string_lossy(), "fetch", "--quiet", "origin", "main"])
        .output();
    let behind = Command::new("git")
        .args([
            "-C",
            &repo_dir.to_string_lossy(),
            "rev-list",
            "--count",
            "HEAD..origin/main",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u32>().ok())
        .unwrap_or(0);
    let sha = Command::new("git")
        .args([
            "-C",
            &repo_dir.to_string_lossy(),
            "rev-parse",
            "--short",
            "origin/main",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    (behind, sha)
}

pub fn check_updates_sync(check_aur: bool) -> UpdatesSnapshot {
    let checked_at = now_epoch();
    let (wibu_behind, wibu_latest_sha) = check_wibu_self_update();
    let repo_out = Command::new("checkupdates").output();
    let (repo_count, mut packages) = match repo_out {
        Ok(out) => match out.status.code() {
            Some(0) => parse_pacman_update_lines(&String::from_utf8_lossy(&out.stdout), false, 40),
            Some(2) => (0, Vec::new()), // checkupdates returns 2 when 0 updates are waiting
            _ => {
                return UpdatesSnapshot {
                    check_state: "error".into(),
                    checked_at,
                    ..Default::default()
                };
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return UpdatesSnapshot {
                check_state: "nocmd".into(),
                checked_at,
                ..Default::default()
            };
        }
        Err(_) => {
            return UpdatesSnapshot {
                check_state: "error".into(),
                checked_at,
                ..Default::default()
            };
        }
    };

    let mut aur_count = 0u32;
    if check_aur {
        let helper_out = Command::new("paru")
            .args(["-Qua"])
            .output()
            .or_else(|_| Command::new("yay").args(["-Qua"]).output());
        if let Ok(out) = helper_out
            && out.status.success()
        {
            let (ac, mut alist) =
                parse_pacman_update_lines(&String::from_utf8_lossy(&out.stdout), true, 20);
            aur_count = ac;
            packages.append(&mut alist);
        }
    }

    UpdatesSnapshot {
        check_state: "ok".into(),
        repo_count,
        aur_count,
        total: repo_count.saturating_add(aur_count),
        packages,
        checked_at,
        wibu_behind,
        wibu_latest_sha,
    }
}

pub async fn refresh_now(
    store: &Arc<RwLock<UpdatesSnapshot>>,
    cfg_lock: &Arc<RwLock<ShellConfig>>,
) -> UpdatesSnapshot {
    let check_aur = cfg_lock.read().await.updates_check_aur;
    {
        let mut g = store.write().await;
        g.check_state = "checking".into();
    }
    let snap = tokio::task::spawn_blocking(move || check_updates_sync(check_aur))
        .await
        .unwrap_or_else(|_| UpdatesSnapshot {
            check_state: "error".into(),
            checked_at: now_epoch(),
            ..Default::default()
        });
    *store.write().await = snap.clone();
    snap
}

pub async fn run_updates_loop(
    store: Arc<RwLock<UpdatesSnapshot>>,
    cfg_lock: Arc<RwLock<ShellConfig>>,
    notifs: Arc<RwLock<NotifyStore>>,
) {
    let mut nudged = false;
    // Wait briefly after boot so login stays instantaneous.
    tokio::time::sleep(Duration::from_secs(18)).await;

    loop {
        let enabled = cfg_lock.read().await.bar_show_updates;
        if enabled {
            let snap = refresh_now(&store, &cfg_lock).await;
            if !nudged && snap.check_state == "ok" && snap.total >= NUDGE_THRESHOLD {
                nudged = true;
                let body = if snap.aur_count > 0 {
                    format!("{} paket repo · {} AUR menunggu diperbarui.", snap.repo_count, snap.aur_count)
                } else {
                    format!("{} paket sistem siap diperbarui.", snap.repo_count)
                };
                let show_toast = {
                    let mut n = notifs.write().await;
                    let _ = n.push(
                        0,
                        "Wibu Updates".into(),
                        String::new(),
                        format!("{} Update Tersedia", snap.total),
                        body,
                        0,
                        5000,
                    );
                    !n.dnd
                };
                if show_toast {
                    tokio::spawn(notifications::trigger_ui_notify());
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(CHECK_INTERVAL_SECS)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_checkupdates_and_aur_lines() {
        let sample = "linux-cachyos 6.14.1-1 -> 6.14.2-1\nmesa 25.0.1-1 -> 25.0.2-1\n\nnoise line\n";
        let (cnt, list) = parse_pacman_update_lines(sample, false, 40);
        assert_eq!(cnt, 2);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "linux-cachyos");
        assert_eq!(list[0].old_ver, "6.14.1-1");
        assert_eq!(list[0].new_ver, "6.14.2-1");
        assert!(!list[0].is_aur);
    }
}
