use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const REPO_URL: &str = "https://github.com/Luxion-AI/wibu-shell";

const DOTFILE_REL_PATHS: &[&str] = &[
    "niri/config.kdl",
    "niri/cfg/animation.kdl",
    "niri/cfg/autostart.kdl",
    "niri/cfg/display.kdl",
    "niri/cfg/input.kdl",
    "niri/cfg/keybinds.kdl",
    "niri/cfg/layout.kdl",
    "niri/cfg/misc.kdl",
    "niri/cfg/rules.kdl",
    "alacritty/alacritty.toml",
    "btop/btop.conf",
    "yazi/yazi.toml",
    "skwd-wall-v2/config.json",
    "wibu-shell/config.toml",
];

#[derive(Parser)]
#[command(name = "wibu-setup", about = "Personal dotfiles & Wibu-Shell installer/updater (Luxion-AI/wibu-shell)")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check runtime tools, Niri socket, systemd user unit, and repo directory
    Doctor,
    /// Enable wibud.service and wire Niri autostart safely
    Install {
        /// Preview changes without modifying ~/.config
        #[arg(long)]
        dry_run: bool,
        /// Remove TUXEDO Control Center Electron tray from autostart.kdl
        #[arg(long)]
        drop_tcc_tray: bool,
    },
    /// Deploy/update user dotfiles (~/.config/*) from repo dotfiles/
    Sync {
        /// Path to local wibu-shell repo (defaults to ~/Projects/wibu-shell)
        #[arg(long)]
        repo: Option<PathBuf>,
        /// Show pending changes without modifying ~/.config
        #[arg(long)]
        dry_run: bool,
    },
    /// Capture current ~/.config dotfiles back into repo dotfiles/ before committing
    Capture {
        /// Path to local wibu-shell repo (defaults to ~/Projects/wibu-shell)
        #[arg(long)]
        repo: Option<PathBuf>,
    },
    /// Pull latest Luxion-AI/wibu-shell from GitHub, rebuild, and restart wibud
    Update {
        /// Path to local wibu-shell repo (defaults to ~/Projects/wibu-shell)
        #[arg(long)]
        repo: Option<PathBuf>,
        /// Also apply dotfiles from repo after updating binaries
        #[arg(long)]
        sync: bool,
    },
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
}

fn default_repo_dir() -> PathBuf {
    let cfg_path = config_dir().join("wibu-shell/config.toml");
    if let Ok(raw) = fs::read_to_string(cfg_path) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("local_dir")
                && let Some((_, val)) = rest.split_once('=')
            {
                let v = val.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() {
                    return PathBuf::from(render_template(v, &home_dir().to_string_lossy()));
                }
            }
        }
    }
    home_dir().join("Projects/wibu-shell")
}

fn dotfiles_source_dir(repo_override: Option<&Path>) -> Result<PathBuf> {
    if let Some(r) = repo_override {
        let p = r.join("dotfiles");
        if p.is_dir() {
            return Ok(p);
        }
        return Err(anyhow!("dotfiles directory not found in {}", r.display()));
    }
    let repo = default_repo_dir();
    if repo.join("dotfiles").is_dir() {
        return Ok(repo.join("dotfiles"));
    }
    let sys = Path::new("/usr/share/wibu-shell/dotfiles");
    if sys.is_dir() {
        return Ok(sys.to_path_buf());
    }
    Err(anyhow!(
        "could not find dotfiles/ in {} or /usr/share/wibu-shell/dotfiles",
        repo.display()
    ))
}

pub fn render_template(raw: &str, home: &str) -> String {
    raw.replace("{{HOME}}", home)
}

pub fn unrender_template(raw: &str, home: &str) -> String {
    if home.is_empty() {
        return raw.to_string();
    }
    raw.replace(home, "{{HOME}}")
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

fn font_installed(family: &str) -> Option<bool> {
    let out = Command::new("fc-list").args([":", "family"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let needle = family.to_ascii_lowercase();
    let list = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    Some(list.lines().any(|l| l.contains(&needle)))
}

fn systemd_unit_state(unit: &str) -> Option<String> {
    let out = Command::new("systemctl")
        .args(["--user", "is-active", unit])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn run_doctor() -> Result<()> {
    println!("=== Wibu-Shell Binaries ===");
    for bin in ["wibud", "wibu-ctl", "wibu-ui", "wibu-lock", "wibu-setup"] {
        let ok = command_exists(bin);
        println!("[{}] {bin}", if ok { "OK" } else { "MISS" });
    }

    println!("\n=== Core Wayland Runtime ===");
    for bin in ["niri", "wpctl", "grim", "slurp", "wl-copy", "wl-paste"] {
        let ok = command_exists(bin);
        println!("[{}] {bin}", if ok { "OK" } else { "MISS" });
    }

    println!("\n=== Optional Feature Tools ===");
    for (bin, desc) in [
        ("cliphist", "Clipboard Studio history"),
        ("wtype", "Clipboard Studio auto-paste"),
        ("matugen", "Dynamic wallpaper palette"),
        ("skwd-walld", "Animated wallpaper daemon"),
        ("playerctl", "MPRIS media controls"),
        ("easyeffects", "10-band EQ & audiophile presets"),
        ("ffmpeg", "Video wallpaper & thumbnail frames"),
        ("wf-recorder", "Screen recorder"),
        ("wlsunset", "Night Light color temperature"),
        ("tesseract", "Screenshot OCR text copy"),
        ("swappy", "Screenshot annotation editor"),
        ("nmcli", "Control Hub Wi-Fi picker"),
        ("bluetoothctl", "Control Hub Bluetooth picker"),
    ] {
        let ok = command_exists(bin);
        println!("[{}] {bin:<13} ({desc})", if ok { "OK" } else { "OPT " });
    }

    println!("\n=== Fonts ===");
    for font in ["Google Sans Flex", "Material Symbols Rounded"] {
        match font_installed(font) {
            Some(true) => println!("[OK] {font}"),
            Some(false) => println!("[WARN] {font} (not found via fc-list)"),
            None => println!("[INFO] {font} (fc-list unavailable)"),
        }
    }

    println!("\n=== Services, Config & Environment ===");
    for unit in ["wibud.service", "wibu-ui.service"] {
        match systemd_unit_state(unit) {
            Some(st) if st == "active" => println!("[OK] {unit} ({st})"),
            Some(st) => println!("[WARN] {unit} ({st})"),
            None => println!("[INFO] {unit} (systemctl --user unavailable)"),
        }
    }
    let repo = default_repo_dir();
    println!(
        "[{}] repo={} ({})",
        if repo.join(".git").is_dir() { "OK" } else { "MISS" },
        repo.display(),
        REPO_URL
    );
    let wcfg = config_dir().join("wibu-shell/config.toml");
    println!(
        "[{}] config={}",
        if wcfg.is_file() { "OK" } else { "MISS" },
        wcfg.display()
    );
    let local_bin = home_dir().join(".local/bin");
    let in_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|e| e == local_bin))
        .unwrap_or(false);
    println!(
        "[{}] {} in PATH",
        if in_path { "OK" } else { "WARN" },
        local_bin.display()
    );
    let niri_sock = std::env::var("NIRI_SOCKET").unwrap_or_else(|_| "(unset)".into());
    println!("[INFO] NIRI_SOCKET={niri_sock}");
    Ok(())
}

fn run_install(dry_run: bool, drop_tcc_tray: bool) -> Result<()> {
    let home = home_dir();
    let cfg = config_dir();
    let autostart = cfg.join("niri/cfg/autostart.kdl");
    let main_cfg = cfg.join("niri/config.kdl");

    let has_systemd_unit = cfg.join("systemd/user/wibud.service").exists()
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
        .args(["--user", "enable", "--now", "wibud.service", "wibu-ui.service"])
        .status();

    let wcfg = cfg.join("wibu-shell/config.toml");
    if !wcfg.exists()
        && let Ok(src_dir) = dotfiles_source_dir(None)
    {
        let src = src_dir.join("wibu-shell/config.toml");
        if let Ok(raw) = fs::read_to_string(src) {
            if let Some(p) = wcfg.parent() {
                fs::create_dir_all(p)?;
            }
            fs::write(&wcfg, render_template(&raw, &home.to_string_lossy()))?;
        }
    }

    Ok(())
}

fn run_sync(repo_override: Option<&Path>, dry_run: bool) -> Result<()> {
    let home_str = home_dir().to_string_lossy().to_string();
    let cfg = config_dir();
    let src_root = dotfiles_source_dir(repo_override)?;

    let mut backups: Vec<(PathBuf, Option<String>)> = Vec::new();
    let mut updated = 0usize;

    for rel in DOTFILE_REL_PATHS {
        let src = src_root.join(rel);
        if !src.is_file() {
            continue;
        }
        let dst = cfg.join(rel);
        let desired = render_template(&fs::read_to_string(&src)?, &home_str);
        let prev = fs::read_to_string(&dst).ok();
        if prev.as_deref() == Some(desired.as_str()) {
            continue;
        }
        if dry_run {
            println!("[WOULD UPDATE] {}", dst.display());
            updated += 1;
            continue;
        }
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p)?;
        }
        if dst.exists() {
            let bak = PathBuf::from(format!("{}.wibu.bak", dst.display()));
            let _ = fs::copy(&dst, &bak);
        }
        backups.push((dst.clone(), prev));
        fs::write(&dst, &desired)?;
        println!("[SYNCED] {}", dst.display());
        updated += 1;
    }

    if dry_run {
        println!("Dry-run complete ({updated} file(s) would change).");
        return Ok(());
    }

    let main_niri = cfg.join("niri/config.kdl");
    if main_niri.is_file()
        && let Err(err) = validate_niri(&main_niri)
    {
        for (dst, prev) in backups {
            if let Some(old) = prev {
                let _ = fs::write(&dst, old);
            }
        }
        return Err(err);
    }

    if updated > 0 {
        let _ = Command::new("niri")
            .args(["msg", "action", "load-config-file"])
            .status();
        let _ = Command::new("wibu-ctl").args(["theme", "sync"]).status();
    }
    println!("Sync finished ({updated} file(s) updated).");
    Ok(())
}

fn run_capture(repo_override: Option<&Path>) -> Result<()> {
    let home_str = home_dir().to_string_lossy().to_string();
    let cfg = config_dir();
    let repo = repo_override.map(PathBuf::from).unwrap_or_else(default_repo_dir);
    let dst_root = repo.join("dotfiles");
    fs::create_dir_all(&dst_root)?;

    let mut count = 0usize;
    for rel in DOTFILE_REL_PATHS {
        let src = cfg.join(rel);
        if !src.is_file() {
            continue;
        }
        let content = unrender_template(&fs::read_to_string(&src)?, &home_str);
        let dst = dst_root.join(rel);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p)?;
        }
        if fs::read_to_string(&dst).ok().as_deref() != Some(content.as_str()) {
            fs::write(&dst, content)?;
            println!("[CAPTURED] {rel}");
            count += 1;
        }
    }
    println!("Captured {count} changed dotfile(s) into {}", dst_root.display());
    Ok(())
}

fn run_update(repo_override: Option<&Path>, also_sync: bool) -> Result<()> {
    let repo = repo_override.map(PathBuf::from).unwrap_or_else(default_repo_dir);
    if repo.join(".git").is_dir() {
        let st = Command::new("git")
            .args(["-C"])
            .arg(&repo)
            .args(["pull", "--ff-only"])
            .status()
            .context("git pull failed")?;
        if !st.success() {
            return Err(anyhow!("git pull --ff-only returned non-zero in {}", repo.display()));
        }
    } else {
        if let Some(parent) = repo.parent() {
            fs::create_dir_all(parent)?;
        }
        let st = Command::new("git")
            .args(["clone", REPO_URL])
            .arg(&repo)
            .status()
            .context("git clone failed")?;
        if !st.success() {
            return Err(anyhow!("git clone failed"));
        }
    }

    let install_sh = repo.join("install.sh");
    let st = Command::new("bash")
        .arg(&install_sh)
        .status()
        .context("running install.sh failed")?;
    if !st.success() {
        return Err(anyhow!("install.sh failed"));
    }

    if also_sync {
        run_sync(Some(&repo), false)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Doctor => run_doctor(),
        Cmd::Install { dry_run, drop_tcc_tray } => run_install(dry_run, drop_tcc_tray),
        Cmd::Sync { repo, dry_run } => run_sync(repo.as_deref(), dry_run),
        Cmd::Capture { repo } => run_capture(repo.as_deref()),
        Cmd::Update { repo, sync } => run_update(repo.as_deref(), sync),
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

    #[test]
    fn roundtrips_home_templates() {
        let orig = "import = [\"/home/luxion/.config/alacritty/wibu-colors.toml\"]";
        let tpl = unrender_template(orig, "/home/luxion");
        assert_eq!(tpl, "import = [\"{{HOME}}/.config/alacritty/wibu-colors.toml\"]");
        assert_eq!(render_template(&tpl, "/home/alice"), "import = [\"/home/alice/.config/alacritty/wibu-colors.toml\"]");
    }
}
