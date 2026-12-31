//! Arch & AUR package updates checker + Wibu-Shell GitHub self-update status inside `wibud`.
//!
//! Uses `checkupdates` (from `pacman-contrib` — safe private sync DB copy, zero root!,
//! falling back to `zap -Qur` when `pacman-contrib` is absent) and `zap -Qua`
//! (falling back to `paru -Qua` / `yay -Qua`) for sub-30ms AUR update checks.

use crate::notifications::{self, NotifyStore};
use std::path::Path;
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

struct WibuRepoStatus {
    behind: u32,
    local_sha: String,
    latest_sha: String,
    dirty: bool,
    commits: Vec<String>,
}

fn git_stdout(repo_dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Some(s)
}

fn parse_pending_commits(raw: &str, limit: usize) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(limit)
        .map(String::from)
        .collect()
}

fn check_wibu_self_update() -> WibuRepoStatus {
    let repo_dir = crate::config::load_repo_dir();
    if !repo_dir.join(".git").exists() {
        return WibuRepoStatus {
            behind: 0,
            local_sha: String::new(),
            latest_sha: String::new(),
            dirty: false,
            commits: Vec::new(),
        };
    }

    let _ = Command::new("git")
        .arg("-C")
        .arg(&repo_dir)
        .args(["fetch", "--quiet", "origin", "main"])
        .output();

    let local_sha = git_stdout(&repo_dir, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let latest_sha =
        git_stdout(&repo_dir, &["rev-parse", "--short", "origin/main"]).unwrap_or_default();
    let behind = git_stdout(&repo_dir, &["rev-list", "--count", "HEAD..origin/main"])
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let dirty = git_stdout(&repo_dir, &["status", "--porcelain"])
        .map(|s| !s.is_empty())
        .unwrap_or(false);
    let commits = if behind > 0 {
        git_stdout(
            &repo_dir,
            &["log", "--oneline", "--no-decorate", "-n", "5", "HEAD..origin/main"],
        )
        .map(|s| parse_pending_commits(&s, 5))
        .unwrap_or_default()
    } else {
        Vec::new()
    };

    WibuRepoStatus {
        behind,
        local_sha,
        latest_sha,
        dirty,
        commits,
    }
}

pub fn check_updates_sync(check_aur: bool) -> UpdatesSnapshot {
    let checked_at = now_epoch();
    let repo = check_wibu_self_update();
    let repo_out = Command::new("checkupdates").output();
    let (repo_count, mut packages) = match repo_out {
        Ok(out) => match out.status.code() {
            Some(0) => parse_pacman_update_lines(&String::from_utf8_lossy(&out.stdout), false, 40),
            Some(2) => (0, Vec::new()), // checkupdates returns 2 when 0 updates are waiting
            _ => {
                return UpdatesSnapshot {
                    check_state: "error".into(),
                    checked_at,
                    wibu_behind: repo.behind,
                    wibu_local_sha: repo.local_sha,
                    wibu_latest_sha: repo.latest_sha,
                    wibu_dirty: repo.dirty,
                    wibu_commits: repo.commits,
                    ..Default::default()
                };
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Ok(zout) = Command::new("zap").arg("-Qur").output() {
                match zout.status.code() {
                    Some(0) => parse_pacman_update_lines(
                        &String::from_utf8_lossy(&zout.stdout),
                        false,
                        40,
                    ),
                    Some(1) => (0, Vec::new()),
                    _ => {
                        return UpdatesSnapshot {
                            check_state: "nocmd".into(),
                            checked_at,
                            wibu_behind: repo.behind,
                            wibu_local_sha: repo.local_sha,
                            wibu_latest_sha: repo.latest_sha,
                            wibu_dirty: repo.dirty,
                            wibu_commits: repo.commits,
                            ..Default::default()
                        };
                    }
                }
            } else {
                return UpdatesSnapshot {
                    check_state: "nocmd".into(),
                    checked_at,
                    wibu_behind: repo.behind,
                    wibu_local_sha: repo.local_sha,
                    wibu_latest_sha: repo.latest_sha,
                    wibu_dirty: repo.dirty,
                    wibu_commits: repo.commits,
                    ..Default::default()
                };
            }
        }
        Err(_) => {
            return UpdatesSnapshot {
                check_state: "error".into(),
                checked_at,
                wibu_behind: repo.behind,
                wibu_local_sha: repo.local_sha,
                wibu_latest_sha: repo.latest_sha,
                wibu_dirty: repo.dirty,
                wibu_commits: repo.commits,
                ..Default::default()
            };
        }
    };

    let mut aur_count = 0u32;
    if check_aur {
        let helper_out = Command::new("zap")
            .args(["-Qua"])
            .output()
            .or_else(|_| Command::new("paru").args(["-Qua"]).output())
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
        wibu_behind: repo.behind,
        wibu_local_sha: repo.local_sha,
        wibu_latest_sha: repo.latest_sha,
        wibu_dirty: repo.dirty,
        wibu_commits: repo.commits,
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
    crate::events::emit("updates");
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
            if !nudged && snap.check_state == "ok" && (snap.total >= NUDGE_THRESHOLD || snap.wibu_behind > 0) {
                nudged = true;
                let (title, body) = if snap.wibu_behind > 0 && snap.total >= NUDGE_THRESHOLD {
                    (
                        format!("{} Updates + Wibu-Shell", snap.total),
                        format!(
                            "{} repo · {} AUR · {} new commit(s) on origin/main.",
                            snap.repo_count, snap.aur_count, snap.wibu_behind
                        ),
                    )
                } else if snap.wibu_behind > 0 {
                    (
                        "Wibu-Shell Update Ready".into(),
                        format!(
                            "{} new commit(s) on origin/main ({} → {}).",
                            snap.wibu_behind, snap.wibu_local_sha, snap.wibu_latest_sha
                        ),
                    )
                } else if snap.aur_count > 0 {
                    (
                        format!("{} Updates Available", snap.total),
                        format!(
                            "{} repo · {} AUR packages waiting to upgrade.",
                            snap.repo_count, snap.aur_count
                        ),
                    )
                } else {
                    (
                        format!("{} Updates Available", snap.total),
                        format!("{} system packages ready to upgrade.", snap.repo_count),
                    )
                };
                let show_toast = {
                    let mut n = notifs.write().await;
                    let _ = n.push(0, "Wibu Updates".into(), String::new(), title, body, 0, 5000);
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

    #[test]
    fn parses_pending_commits_respecting_limit() {
        let raw = "abc1234 feat: one\ndef5678 fix: two\n\n999aaaa docs: three\n";
        let list = parse_pending_commits(raw, 2);
        assert_eq!(list, vec!["abc1234 feat: one", "def5678 fix: two"]);
    }
}
