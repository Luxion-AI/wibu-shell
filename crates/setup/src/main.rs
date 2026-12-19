use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Parser)]
#[command(name = "wibu-setup", about = "Safe installer & Niri integrator for Wibu-Shell")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check required runtime tools and sockets (Niri, D-Bus, skwd-walld)
    Doctor,
    /// Enable hybrid/standalone systemd user services and wire Niri safely
    Install {
        /// Preview changes without touching ~/.config
        #[arg(long)]
        dry_run: bool,
        /// Replace TCC tray Electron autostart with wibud.service
        #[arg(long)]
        drop_tcc_tray: bool,
    },
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn command_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn patch_autostart_content(src: &str, drop_tcc_tray: bool, add_wibud_spawn: bool) -> String {
    let mut lines: Vec<String> = src.lines().map(String::from).collect();
    if drop_tcc_tray {
        lines.retain(|l| !l.contains("tuxedo-control-center"));
    }
    if add_wibud_spawn && !lines.iter().any(|l| l.contains("wibud")) {
        lines.push("spawn-at-startup \"wibud\"".to_string());
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn validate_niri(cfg: &Path) -> Result<()> {
    let out = Command::new("niri")
        .args(["validate", "-c"])
        .arg(cfg)
        .output()
        .context("failed to execute niri validate")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(anyhow!("niri validate failed:\n{stderr}"));
    }
    Ok(())
}

fn run_doctor() -> Result<()> {
    for bin in ["niri", "wibud", "wibu-ctl", "wibu-ui", "skwd-walld", "matugen"] {
        let ok = command_exists(bin);
        println!("[{}] {bin}", if ok { "OK" } else { "MISS" });
    }
    let niri_sock = std::env::var("NIRI_SOCKET").unwrap_or_else(|_| "(unset)".into());
    println!("[INFO] NIRI_SOCKET={niri_sock}");
    Ok(())
}

fn run_install(dry_run: bool, drop_tcc_tray: bool) -> Result<()> {
    let home = home_dir();
    let autostart = home.join(".config/niri/cfg/autostart.kdl");
    let main_cfg = home.join(".config/niri/config.kdl");

    let has_systemd_unit = home.join(".config/systemd/user/wibud.service").exists()
        || Path::new("/usr/lib/systemd/user/wibud.service").exists();
    let orig = fs::read_to_string(&autostart)
        .with_context(|| format!("missing {}", autostart.display()))?;
    let next = patch_autostart_content(&orig, drop_tcc_tray, !has_systemd_unit);

    if dry_run {
        println!("--- dry-run autostart.kdl ---\n{next}");
        return Ok(());
    }

    if orig != next {
        let bak = autostart.with_extension("kdl.wibu.bak");
        fs::copy(&autostart, &bak)?;
        fs::write(&autostart, &next)?;
        if let Err(err) = validate_niri(&main_cfg) {
            let _ = fs::copy(&bak, &autostart);
            return Err(err);
        }
        println!("Updated {} (backup: {})", autostart.display(), bak.display());
    } else {
        println!("{} already up to date.", autostart.display());
    }

    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .status();
    let _ = Command::new("systemctl")
        .args(["--user", "enable", "--now", "wibud.service"])
        .status();

    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Doctor => run_doctor(),
        Cmd::Install { dry_run, drop_tcc_tray } => run_install(dry_run, drop_tcc_tray),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_autostart_idempotently_and_drops_tcc_when_requested() {
        let sample = "spawn-at-startup \"qs\" \"-c\" \"sekaipop\"\nspawn-at-startup \"tuxedo-control-center\" \"--tray\"\n";
        let once = patch_autostart_content(sample, true, true);
        assert!(!once.contains("tuxedo-control-center"));
        assert!(once.contains("spawn-at-startup \"wibud\""));
        let twice = patch_autostart_content(&once, true, true);
        assert_eq!(once, twice);

        let no_spawn = patch_autostart_content(sample, true, false);
        assert!(!no_spawn.contains("tuxedo-control-center"));
        assert!(!no_spawn.contains("wibud"));
    }
}
