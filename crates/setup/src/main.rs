use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const REPO_URL: &str = "https://github.com/Luxion-AI/wibu-shell";
const BOX_INNER: usize = 54;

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

// ---------------------------------------------------------------------------
// Terminal UI helpers (NO_COLOR & non-TTY safe, SekaiPop Mint/Cyan/Amber palette)
// ---------------------------------------------------------------------------

struct TermStyle {
    color: bool,
}

impl TermStyle {
    fn detect() -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        Self {
            color: !no_color && io::stdout().is_terminal(),
        }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    fn mint(&self, s: &str) -> String {
        self.paint("1;38;2;179;225;184", s)
    }

    fn cyan(&self, s: &str) -> String {
        self.paint("1;38;2;137;220;235", s)
    }

    fn green(&self, s: &str) -> String {
        self.paint("1;38;2;152;226;163", s)
    }

    fn amber(&self, s: &str) -> String {
        self.paint("1;38;2;255;224;102", s)
    }

    fn coral(&self, s: &str) -> String {
        self.paint("1;38;2;244;108;138", s)
    }

    fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }

    fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }

    fn banner(&self, title: &str, subtitle: &str) {
        let bar = "─".repeat(BOX_INNER);
        let t_pad = BOX_INNER.saturating_sub(title.chars().count() + 2);
        let s_pad = BOX_INNER.saturating_sub(subtitle.chars().count() + 2);
        println!();
        println!("{}", self.mint(&format!("╭{bar}╮")));
        println!(
            "{}  {}{} {}",
            self.mint("│"),
            self.bold(title),
            " ".repeat(t_pad.saturating_sub(1)),
            self.mint("│")
        );
        println!(
            "{}  {}{} {}",
            self.mint("│"),
            self.dim(subtitle),
            " ".repeat(s_pad.saturating_sub(1)),
            self.mint("│")
        );
        println!("{}", self.mint(&format!("╰{bar}╯")));
        println!();
    }

    fn step(&self, idx: usize, total: usize, label: &str) {
        println!(
            "{} {} {}",
            self.cyan("▸"),
            self.bold(&format!("[{idx}/{total}]")),
            self.bold(label)
        );
    }

    fn ok(&self, msg: &str) {
        println!("  {} {msg}", self.green("✓"));
    }

    fn warn(&self, msg: &str) {
        println!("  {} {msg}", self.amber("!"));
    }

    fn err(&self, msg: &str) {
        eprintln!("  {} {msg}", self.coral("✗"));
    }

    fn info(&self, msg: &str) {
        println!("  {} {msg}", self.dim("·"));
    }

    fn summary_box(&self, title: &str, lines: &[String], accent_ok: bool) {
        let bar = "─".repeat(BOX_INNER);
        let border = |s: &str| {
            if accent_ok {
                self.green(s)
            } else {
                self.amber(s)
            }
        };
        println!();
        println!("{}", border(&format!("╭{bar}╮")));
        let t_pad = BOX_INNER.saturating_sub(title.chars().count() + 2);
        println!(
            "{}  {}{} {}",
            border("│"),
            if accent_ok {
                self.green(title)
            } else {
                self.amber(title)
            },
            " ".repeat(t_pad.saturating_sub(1)),
            border("│")
        );
        for line in lines {
            let trimmed: String = line.chars().take(BOX_INNER.saturating_sub(3)).collect();
            let pad = BOX_INNER.saturating_sub(trimmed.chars().count() + 2);
            println!(
                "{}  {}{} {}",
                border("│"),
                trimmed,
                " ".repeat(pad.saturating_sub(1)),
                border("│")
            );
        }
        println!("{}", border(&format!("╰{bar}╯")));
        println!();
    }
}

fn pause_for_enter(ts: &TermStyle) {
    print!("{}", ts.dim("Press Enter to close... "));
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
}

fn fmt_elapsed(secs: f64) -> String {
    if secs < 60.0 {
        format!("{secs:.1}s")
    } else {
        let mins = (secs / 60.0).floor() as u64;
        let rem = secs - (mins as f64 * 60.0);
        format!("{mins}m {rem:.0}s")
    }
}

#[derive(Parser)]
#[command(
    name = "wibu-setup",
    about = "Personal dotfiles & Wibu-Shell installer/updater (Luxion-AI/wibu-shell)"
)]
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
    /// Fetch, inspect changelog, pull latest Luxion-AI/wibu-shell, rebuild & restart
    Update {
        /// Path to local wibu-shell repo (defaults to config local_dir or ~/Projects/wibu-shell)
        #[arg(long)]
        repo: Option<PathBuf>,
        /// Also apply dotfiles from repo after updating binaries
        #[arg(long)]
        sync: bool,
        /// Only check remote commits & local tree status without pulling/building
        #[arg(long)]
        check: bool,
        /// Preview actions & pending commits without modifying anything
        #[arg(long)]
        dry_run: bool,
        /// Reuse existing target/release/* binaries instead of running cargo build
        #[arg(long)]
        skip_build: bool,
        /// Wait for Enter before exiting (used when launched from the UI terminal button)
        #[arg(long)]
        pause: bool,
    },
    /// Upgrade Arch/AUR system packages interactively with critical-package & reboot summary
    UpgradeSystem {
        /// Preview pending packages without running the package upgrade
        #[arg(long)]
        dry_run: bool,
        /// Skip AUR/AppImage helper (zap/paru/yay) and use pacman directly
        #[arg(long)]
        no_aur: bool,
        /// Wait for Enter before exiting (used when launched from the UI terminal button)
        #[arg(long)]
        pause: bool,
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
                    let home = home_dir().to_string_lossy().to_string();
                    let expanded = if let Some(sub) = v.strip_prefix("~/") {
                        format!("{home}/{sub}")
                    } else {
                        render_template(v, &home)
                    };
                    return PathBuf::from(expanded);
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

fn resolve_wibu_ctl() -> PathBuf {
    let local = home_dir().join(".local/bin/wibu-ctl");
    if local.is_file() {
        local
    } else {
        PathBuf::from("wibu-ctl")
    }
}

fn git_output(repo: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn is_critical_pkg(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("linux")
        || n.starts_with("nvidia")
        || n.starts_with("mesa")
        || n.starts_with("systemd")
        || n.starts_with("wayland")
        || n.starts_with("wlroots")
        || matches!(
            n.as_str(),
            "niri" | "sddm" | "plymouth" | "glibc" | "limine" | "mkinitcpio" | "pipewire"
        )
}

fn parse_update_lines(raw: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 4 && cols[2] == "->" {
            out.push((cols[0].to_string(), cols[1].to_string(), cols[3].to_string()));
        }
    }
    out
}

fn pick_upgrade_helper(no_aur: bool) -> (&'static str, &'static [&'static str], &'static str) {
    if !no_aur && command_exists("zap") {
        ("zap", &["-Syu"], "zap -Syu")
    } else if !no_aur && command_exists("paru") {
        ("paru", &["-Syu"], "paru -Syu")
    } else if !no_aur && command_exists("yay") {
        ("yay", &["-Syu"], "yay -Syu")
    } else {
        ("sudo", &["pacman", "-Syu"], "sudo pacman -Syu")
    }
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
    let ts = TermStyle::detect();
    let badge = |ok: bool, miss_label: &str| {
        if ok {
            ts.green("[OK]  ")
        } else if miss_label == "OPT" {
            ts.dim("[OPT] ")
        } else {
            ts.coral("[MISS]")
        }
    };

    ts.banner("Wibu-Shell Doctor", "Runtime, tools, fonts & service diagnostics");

    println!("{}", ts.bold("Binaries"));
    for bin in ["wibud", "wibu-ctl", "wibu-ui", "wibu-lock", "wibu-setup"] {
        println!("  {} {bin}", badge(command_exists(bin), "MISS"));
    }

    println!("\n{}", ts.bold("Core Wayland Runtime"));
    for bin in ["niri", "wpctl", "grim", "slurp", "wl-copy", "wl-paste"] {
        println!("  {} {bin}", badge(command_exists(bin), "MISS"));
    }

    println!("\n{}", ts.bold("Optional Feature Tools"));
    for (bin, desc) in [
        ("zap", "All-in-one Zig package manager (pacman + AUR + AppImage)"),
        ("checkupdates", "Arch update checker (pacman-contrib)"),
        ("cliphist", "Clipboard Studio history"),
        ("wtype", "Clipboard Studio auto-paste"),
        ("matugen", "Dynamic wallpaper palette"),
        ("skwd-walld", "Animated wallpaper daemon"),
        ("playerctl", "MPRIS media controls"),
        ("easyeffects", "10-band EQ & audiophile presets"),
        ("ffmpeg", "Video wallpaper & thumbnail frames"),
        ("wf-recorder", "Screen recorder"),
        ("tesseract", "Screenshot OCR text copy"),
        ("swappy", "Screenshot annotation editor"),
        ("nmcli", "Control Hub Wi-Fi picker"),
        ("bluetoothctl", "Control Hub Bluetooth picker"),
    ] {
        println!("  {} {bin:<13} {}", badge(command_exists(bin), "OPT"), ts.dim(desc));
    }

    println!("\n{}", ts.bold("Fonts"));
    for font in ["Google Sans Flex", "Material Symbols Rounded"] {
        match font_installed(font) {
            Some(true) => println!("  {} {font}", ts.green("[OK]  ")),
            Some(false) => println!("  {} {font} {}", ts.amber("[WARN]"), ts.dim("(not found via fc-list)")),
            None => println!("  {} {font} {}", ts.dim("[INFO]"), ts.dim("(fc-list unavailable)")),
        }
    }

    println!("\n{}", ts.bold("Services, Config & Environment"));
    for unit in ["wibud.service", "wibu-ui.service", "zap-index-sync.timer"] {
        match systemd_unit_state(unit) {
            Some(st) if st == "active" => println!("  {} {unit} ({st})", ts.green("[OK]  ")),
            Some(st) => println!("  {} {unit} ({st})", ts.amber("[WARN]")),
            None => println!("  {} {unit} {}", ts.dim("[INFO]"), ts.dim("(systemctl --user unavailable)")),
        }
    }
    let repo = default_repo_dir();
    println!(
        "  {} repo={} ({})",
        badge(repo.join(".git").is_dir(), "MISS"),
        repo.display(),
        REPO_URL
    );
    let wcfg = config_dir().join("wibu-shell/config.toml");
    println!("  {} config={}", badge(wcfg.is_file(), "MISS"), wcfg.display());
    let local_bin = home_dir().join(".local/bin");
    let in_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|e| e == local_bin))
        .unwrap_or(false);
    println!(
        "  {} {} in PATH",
        if in_path { ts.green("[OK]  ") } else { ts.amber("[WARN]") },
        local_bin.display()
    );
    let niri_sock = std::env::var("NIRI_SOCKET").unwrap_or_else(|_| "(unset)".into());
    println!("  {} NIRI_SOCKET={niri_sock}", ts.dim("[INFO]"));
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
    let ts = TermStyle::detect();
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
            ts.info(&format!("[WOULD UPDATE] {}", dst.display()));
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
        ts.ok(&format!("Synced {}", dst.display()));
        updated += 1;
    }

    if dry_run {
        ts.info(&format!("Dry-run complete ({updated} file(s) would change)."));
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
        let _ = Command::new(resolve_wibu_ctl()).args(["theme", "sync"]).status();
    }
    ts.ok(&format!("Dotfile sync finished ({updated} file(s) updated)."));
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

fn notify_desktop(title: &str, body: &str) {
    let _ = Command::new(resolve_wibu_ctl())
        .args(["notify", "Wibu Updates", title, body])
        .output();
}

fn refresh_daemon_updates() {
    let _ = Command::new(resolve_wibu_ctl())
        .args(["updates", "refresh"])
        .output();
}

#[allow(clippy::too_many_arguments)]
fn run_update_inner(
    repo_override: Option<&Path>,
    also_sync: bool,
    check_only: bool,
    dry_run: bool,
    skip_build: bool,
    ts: &TermStyle,
) -> Result<()> {
    let started = Instant::now();
    let repo = repo_override.map(PathBuf::from).unwrap_or_else(default_repo_dir);
    let total_steps = if check_only || dry_run {
        2
    } else if also_sync {
        5
    } else {
        4
    };
    let mode_tag = if check_only {
        "check-only"
    } else if dry_run {
        "dry-run"
    } else if also_sync {
        "pull + build + sync"
    } else {
        "pull + build"
    };

    ts.banner(
        "Wibu-Shell Self Update",
        &format!("Luxion-AI/wibu-shell · {mode_tag}"),
    );

    ts.step(1, total_steps, &format!("Inspect repository ({})", repo.display()));
    let had_repo = repo.join(".git").is_dir();
    let mut before_sha = String::new();
    let mut after_sha = String::new();
    let mut behind = 0u32;
    let mut dirty_lines: Vec<String> = Vec::new();
    let mut branch = "main".to_string();

    if had_repo {
        branch = git_output(&repo, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap_or_else(|| "main".into());
        before_sha = git_output(&repo, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
        let status_raw = git_output(&repo, &["status", "--porcelain"]).unwrap_or_default();
        dirty_lines = status_raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();

        let fetch_ok = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["fetch", "--quiet", "origin", "main"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !fetch_ok {
            ts.warn("Could not fetch origin/main — check your internet connection.");
        }

        after_sha = git_output(&repo, &["rev-parse", "--short", "origin/main"]).unwrap_or_default();
        behind = git_output(&repo, &["rev-list", "--count", "HEAD..origin/main"])
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);

        ts.info(&format!("Branch: {branch} · Local: {before_sha} · Remote: {after_sha}"));
        if !dirty_lines.is_empty() {
            ts.warn(&format!(
                "Working tree has {} uncommitted change(s):",
                dirty_lines.len()
            ));
            for line in dirty_lines.iter().take(6) {
                ts.info(line);
            }
            if dirty_lines.len() > 6 {
                ts.info(&format!("...and {} more", dirty_lines.len() - 6));
            }
        }
        if behind > 0 {
            ts.warn(&format!("{behind} new commit(s) available on origin/main:"));
            let log_raw = git_output(
                &repo,
                &[
                    "log",
                    "--no-decorate",
                    "--pretty=format:%h  %s  (%cr)",
                    "-n",
                    "10",
                    "HEAD..origin/main",
                ],
            )
            .unwrap_or_default();
            for line in log_raw.lines() {
                println!("    {} {line}", ts.mint("•"));
            }
            if behind > 10 {
                ts.info(&format!("...and {} more commit(s)", behind - 10));
            }
        } else {
            ts.ok("Already aligned with origin/main.");
        }
    } else {
        ts.info(&format!("Repo not found yet — will clone {REPO_URL}"));
    }

    if check_only || dry_run {
        ts.step(2, total_steps, "No changes applied");
        let summary = if !had_repo {
            vec![format!("Ready to clone {REPO_URL}")]
        } else if behind > 0 {
            vec![
                format!("Pending: {behind} commit(s) ({before_sha} -> {after_sha})"),
                "Run `wibu-setup update --sync` to apply.".into(),
            ]
        } else {
            vec![
                format!("Up to date at {before_sha} (branch: {branch})"),
                if dirty_lines.is_empty() {
                    "Working tree: clean".into()
                } else {
                    format!("Working tree: {} modified/untracked file(s)", dirty_lines.len())
                },
            ]
        };
        ts.summary_box("Update Check Complete", &summary, dirty_lines.is_empty() && behind == 0);
        return Ok(());
    }

    // Step 2: Clone or pull safely
    ts.step(
        2,
        total_steps,
        if had_repo {
            "Pull latest commits (fast-forward)"
        } else {
            "Clone repository from GitHub"
        },
    );
    if had_repo {
        if behind > 0 {
            let tracked_dirty = !git_output(&repo, &["status", "--porcelain", "--untracked-files=no"])
                .unwrap_or_default()
                .is_empty();
            if tracked_dirty {
                return Err(anyhow!(
                    "Local tracked files have uncommitted edits. Commit or run `git -C {} stash` first.",
                    repo.display()
                ));
            }
            let st = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["pull", "--ff-only"])
                .status()
                .context("git pull failed")?;
            if !st.success() {
                return Err(anyhow!(
                    "git pull --ff-only failed in {}. Check for diverged local commits.",
                    repo.display()
                ));
            }
            after_sha = git_output(&repo, &["rev-parse", "--short", "HEAD"]).unwrap_or(after_sha);
            ts.ok(&format!("Pulled {before_sha} -> {after_sha}"));
        } else {
            after_sha = before_sha.clone();
            ts.ok("No new commits to pull (proceeding to rebuild/verify).");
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
        after_sha = git_output(&repo, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
        ts.ok(&format!("Cloned cleanly at {after_sha}"));
    }

    // Step 3: Build & install via install.sh
    ts.step(
        3,
        total_steps,
        if skip_build {
            "Reinstall existing release binaries (--skip-build)"
        } else {
            "Build release binaries & restart user services"
        },
    );
    let build_start = Instant::now();
    let install_sh = repo.join("install.sh");
    let mut cmd = Command::new("bash");
    cmd.arg(&install_sh);
    if skip_build {
        cmd.arg("--skip-build");
    }
    let st = cmd.status().context("running install.sh failed")?;
    if !st.success() {
        return Err(anyhow!("install.sh returned non-zero status"));
    }
    ts.ok(&format!(
        "Install step finished in {}",
        fmt_elapsed(build_start.elapsed().as_secs_f64())
    ));

    // Step 4 (optional): Sync dotfiles
    let refresh_step = if also_sync {
        ts.step(4, total_steps, "Sync repository dotfiles to ~/.config");
        run_sync(Some(&repo), false)?;
        5
    } else {
        4
    };

    // Final step: Refresh daemon status + service health summary
    ts.step(refresh_step, total_steps, "Refresh Wibu-Shell update status");
    refresh_daemon_updates();
    let wibud_st = systemd_unit_state("wibud.service").unwrap_or_else(|| "unknown".into());
    let ui_st = systemd_unit_state("wibu-ui.service").unwrap_or_else(|| "unknown".into());
    let elapsed = fmt_elapsed(started.elapsed().as_secs_f64());

    let ver_line = if !before_sha.is_empty() && before_sha != after_sha {
        format!("Version : {before_sha} -> {after_sha} (+{behind} commit(s))")
    } else {
        format!("Version : {after_sha} (rebuilt/verified)")
    };
    let summary = vec![
        ver_line,
        format!("Services: wibud={wibud_st} · wibu-ui={ui_st}"),
        format!("Elapsed : {elapsed}"),
    ];
    ts.summary_box("Wibu-Shell Update Complete", &summary, true);
    notify_desktop("Update Complete", &format!("Running {after_sha} ({elapsed})."));
    Ok(())
}

fn run_upgrade_system_inner(dry_run: bool, no_aur: bool, ts: &TermStyle) -> Result<()> {
    let started = Instant::now();
    let (bin, args, display_cmd) = pick_upgrade_helper(no_aur);
    ts.banner(
        "Wibu-Shell · System Upgrade",
        &format!("Package manager: {display_cmd}"),
    );

    ts.step(1, if dry_run { 2 } else { 3 }, "Inspect pending packages");
    let mut repo_pkgs = Vec::new();
    let mut aur_pkgs = Vec::new();
    if command_exists("checkupdates") {
        let uid = std::env::var("UID").unwrap_or_else(|_| "user".into());
        let isolated_db = std::env::temp_dir().join(format!("wibu-setup-checkup-{uid}"));
        if let Ok(out) = Command::new("checkupdates")
            .env("CHECKUPDATES_DB", &isolated_db)
            .output()
            && out.status.code() == Some(0)
        {
            repo_pkgs = parse_update_lines(&String::from_utf8_lossy(&out.stdout));
        }
    } else if command_exists("zap") {
        if let Ok(out) = Command::new("zap").arg("-Qur").output()
            && out.status.success()
        {
            repo_pkgs = parse_update_lines(&String::from_utf8_lossy(&out.stdout));
        }
    } else {
        ts.warn("checkupdates not installed (install `pacman-contrib` or `zap` for pre-flight list).");
    }
    if !no_aur {
        let aur_out = if command_exists("zap") {
            Command::new("zap").args(["-Qua"]).output().ok()
        } else if command_exists("paru") {
            Command::new("paru").args(["-Qua"]).output().ok()
        } else if command_exists("yay") {
            Command::new("yay").args(["-Qua"]).output().ok()
        } else {
            None
        };
        if let Some(out) = aur_out
            && out.status.success()
        {
            aur_pkgs = parse_update_lines(&String::from_utf8_lossy(&out.stdout));
        }
    }

    let total_pkgs = repo_pkgs.len() + aur_pkgs.len();
    let core_hits: Vec<String> = repo_pkgs
        .iter()
        .chain(aur_pkgs.iter())
        .filter(|(n, _, _)| is_critical_pkg(n))
        .map(|(n, o, nv)| format!("{n} ({o} -> {nv})"))
        .collect();

    if total_pkgs > 0 {
        ts.info(&format!(
            "Pending: {} repo · {} AUR ({total_pkgs} total)",
            repo_pkgs.len(),
            aur_pkgs.len()
        ));
        if !core_hits.is_empty() {
            ts.warn(&format!(
                "{} core system package(s) — reboot may be recommended:",
                core_hits.len()
            ));
            for hit in core_hits.iter().take(6) {
                println!("    {} {hit}", ts.coral("•"));
            }
            if core_hits.len() > 6 {
                ts.info(&format!("...and {} more core package(s)", core_hits.len() - 6));
            }
        }
    } else {
        ts.info("No pending updates reported by pre-flight check (continuing with sync).");
    }

    if dry_run {
        ts.step(2, 2, "Dry-run complete (no packages modified)");
        for (name, old_v, new_v) in repo_pkgs.iter().take(15) {
            let tag = if is_critical_pkg(name) { "[CORE]" } else { "[REPO]" };
            ts.info(&format!("{tag} {name}: {old_v} -> {new_v}"));
        }
        for (name, old_v, new_v) in aur_pkgs.iter().take(10) {
            ts.info(&format!("[AUR]  {name}: {old_v} -> {new_v}"));
        }
        return Ok(());
    }

    ts.step(2, 3, &format!("Run interactive upgrade ({display_cmd})"));
    println!();
    let st = Command::new(bin)
        .args(args)
        .status()
        .with_context(|| format!("failed to execute {display_cmd}"))?;
    println!();
    if !st.success() {
        return Err(anyhow!("{display_cmd} exited with status {}", st));
    }

    ts.step(3, 3, "Refresh Wibu-Shell update badge");
    refresh_daemon_updates();

    let elapsed = fmt_elapsed(started.elapsed().as_secs_f64());
    let reboot_needed = !core_hits.is_empty();
    let mut lines = vec![
        format!("Command : {display_cmd}"),
        format!("Elapsed : {elapsed}"),
    ];
    if reboot_needed {
        lines.push("Notice  : Core packages updated — reboot soon.".into());
    } else {
        lines.push("Notice  : System upgrade completed cleanly.".into());
    }
    ts.summary_box("System Upgrade Complete", &lines, !reboot_needed);
    notify_desktop(
        "System Upgrade Complete",
        if reboot_needed {
            "Core packages updated — reboot when ready."
        } else {
            "All system packages are up to date."
        },
    );
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let ts = TermStyle::detect();
    match cli.cmd {
        Cmd::Doctor => run_doctor(),
        Cmd::Install { dry_run, drop_tcc_tray } => run_install(dry_run, drop_tcc_tray),
        Cmd::Sync { repo, dry_run } => run_sync(repo.as_deref(), dry_run),
        Cmd::Capture { repo } => run_capture(repo.as_deref()),
        Cmd::Update {
            repo,
            sync,
            check,
            dry_run,
            skip_build,
            pause,
        } => {
            let res = run_update_inner(repo.as_deref(), sync, check, dry_run, skip_build, &ts);
            if let Err(ref e) = res {
                ts.err(&format!("Update failed: {e}"));
            }
            if pause {
                println!();
                pause_for_enter(&ts);
            }
            res
        }
        Cmd::UpgradeSystem {
            dry_run,
            no_aur,
            pause,
        } => {
            let res = run_upgrade_system_inner(dry_run, no_aur, &ts);
            if let Err(ref e) = res {
                ts.err(&format!("System upgrade failed: {e}"));
            }
            if pause {
                println!();
                pause_for_enter(&ts);
            }
            res
        }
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
        assert_eq!(
            render_template(&tpl, "/home/alice"),
            "import = [\"/home/alice/.config/alacritty/wibu-colors.toml\"]"
        );
    }

    #[test]
    fn parses_update_lines_and_flags_core_packages() {
        let sample = "linux-cachyos 6.14.1-1 -> 6.14.2-1\nripgrep 14.1.0-1 -> 14.1.1-1\n";
        let parsed = parse_update_lines(sample);
        assert_eq!(parsed.len(), 2);
        assert!(is_critical_pkg(&parsed[0].0));
        assert!(!is_critical_pkg(&parsed[1].0));
    }

    #[test]
    fn formats_elapsed_durations_cleanly() {
        assert_eq!(fmt_elapsed(4.25), "4.2s");
        assert_eq!(fmt_elapsed(125.0), "2m 5s");
    }
}
