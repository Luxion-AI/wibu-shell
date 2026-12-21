use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use wibu_proto::{AppEntry, AppKind};

const CURATED_WEB_APPS: &[(&str, &str, &str, &str, &str)] = &[
    ("web:pixiv", "Pixiv", "https://www.pixiv.net", "pixiv.png", "pixiv anime art illust"),
    ("web:x", "X / Twitter", "https://x.com", "x.png", "x twitter sosmed social"),
    ("web:instagram", "Instagram", "https://www.instagram.com", "instagram.png", "instagram ig sosmed reels"),
    ("web:youtube", "YouTube", "https://www.youtube.com", "youtube.png", "youtube yt video"),
    ("web:discord", "Discord", "https://discord.com/app", "discord.png", "discord chat voice server"),
    ("web:tiktok", "TikTok", "https://www.tiktok.com", "tiktok.png", "tiktok fyp video short"),
    ("web:threads", "Threads", "https://www.threads.net", "threads.png", "threads meta sosmed"),
    ("web:bluesky", "Bluesky", "https://bsky.app", "bluesky.png", "bluesky bsky social"),
    ("web:reddit", "Reddit", "https://www.reddit.com", "reddit.png", "reddit forum thread"),
    ("web:github", "GitHub", "https://github.com", "github.png", "github git repo"),
];

const CURATED_HOSTS: &[(&str, &[&str])] = &[
    ("web:pixiv", &["www.pixiv.net", "pixiv.net"]),
    ("web:x", &["x.com", "www.x.com", "twitter.com", "www.twitter.com"]),
    ("web:instagram", &["www.instagram.com", "instagram.com"]),
    ("web:youtube", &["www.youtube.com", "youtube.com", "m.youtube.com", "music.youtube.com"]),
    ("web:discord", &["discord.com", "www.discord.com", "ptb.discord.com", "canary.discord.com"]),
    ("web:tiktok", &["www.tiktok.com", "tiktok.com"]),
    ("web:threads", &["www.threads.net", "threads.net", "www.threads.com", "threads.com"]),
    ("web:bluesky", &["bsky.app", "www.bsky.app"]),
    ("web:reddit", &["www.reddit.com", "reddit.com", "old.reddit.com"]),
    ("web:github", &["github.com", "www.github.com"]),
];

fn home_dir() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn state_usage_path() -> PathBuf {
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/state"));
    base.join("wibu-shell/app-usage.json")
}

pub fn load_usage_counts() -> BTreeMap<String, u64> {
    let path = state_usage_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn record_launch(id: &str) {
    let mut counts = load_usage_counts();
    *counts.entry(id.to_string()).or_insert(0) += 1;
    let path = state_usage_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&counts) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &json).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }
}

fn find_in_path(bin: &str) -> Option<String> {
    let p = Path::new(bin);
    if p.is_absolute() {
        return p.is_file().then(|| bin.to_string());
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let cand = dir.join(bin);
        if cand.is_file() {
            return Some(cand.to_string_lossy().into_owned());
        }
    }
    None
}

fn detect_terminal() -> (&'static str, Option<&'static str>) {
    if find_in_path("alacritty").is_some() {
        ("alacritty", Some("-e"))
    } else if find_in_path("kitty").is_some() {
        ("kitty", None)
    } else if find_in_path("foot").is_some() {
        ("foot", None)
    } else {
        ("xdg-terminal-exec", None)
    }
}

fn detect_chromium() -> Option<&'static str> {
    ["chromium", "google-chrome-stable", "google-chrome", "brave", "vivaldi-stable"]
        .into_iter()
        .find(|bin| find_in_path(bin).is_some())
}

pub fn parse_exec_line(raw: &str, terminal: bool) -> Vec<String> {
    let tokens = tokenize_exec(raw);
    let mut cleaned = Vec::with_capacity(tokens.len());
    for tok in tokens {
        if let Some(stripped) = strip_field_codes(&tok)
            && !stripped.is_empty()
        {
            cleaned.push(stripped);
        }
    }
    if cleaned.is_empty() {
        return cleaned;
    }
    if terminal {
        let (term, flag) = detect_terminal();
        let mut out = vec![term.to_string()];
        if let Some(f) = flag {
            out.push(f.to_string());
        }
        out.extend(cleaned);
        return out;
    }
    cleaned
}

fn tokenize_exec(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut has_token = false;

    for ch in raw.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            has_token = true;
            continue;
        }
        match ch {
            '\\' if !in_single => {
                escaped = true;
                has_token = true;
            }
            '\'' if !in_double => {
                in_single = !in_single;
                has_token = true;
            }
            '"' if !in_single => {
                in_double = !in_double;
                has_token = true;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if has_token {
                    args.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            other => {
                cur.push(other);
                has_token = true;
            }
        }
    }
    if has_token {
        args.push(cur);
    }
    args
}

fn strip_field_codes(token: &str) -> Option<String> {
    if token.starts_with('%') && token.len() == 2 && token != "%%" {
        return None;
    }
    let mut out = String::with_capacity(token.len());
    let mut chars = token.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.peek().copied() {
                Some('%') => {
                    chars.next();
                    out.push('%');
                }
                Some('f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'i' | 'c' | 'k' | 'v' | 'm') => {
                    chars.next();
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

fn active_icon_themes() -> Vec<String> {
    let mut themes = Vec::new();
    let gtk_ini = home_dir().join(".config/gtk-3.0/settings.ini");
    if let Ok(text) = fs::read_to_string(gtk_ini) {
        for line in text.lines() {
            if let Some(rest) = line.trim().strip_prefix("gtk-icon-theme-name")
                && let Some((_, val)) = rest.split_once('=')
            {
                let t = val.trim().trim_matches('"').trim_matches('\'');
                // Bright phone screen needs dark-ink monochrome icons (prefer breeze over breeze-dark)
                if t == "breeze-dark" {
                    themes.push("breeze".to_string());
                } else if !t.is_empty() {
                    themes.push(t.to_string());
                }
            }
        }
    }
    for fallback in ["breeze", "Papirus", "Tela", "hicolor", "breeze-dark", "Papirus-Dark"] {
        if !themes.iter().any(|t| t == fallback) {
            themes.push(fallback.to_string());
        }
    }
    themes
}

struct IconResolver {
    themes: Vec<String>,
    roots: Vec<PathBuf>,
    cache: HashMap<String, Option<String>>,
}

impl IconResolver {
    fn new() -> Self {
        let mut roots = Vec::new();
        let home_icons = home_dir().join(".local/share/icons");
        if home_icons.is_dir() {
            roots.push(home_icons);
        }
        let sys_icons = PathBuf::from("/usr/share/icons");
        if sys_icons.is_dir() {
            roots.push(sys_icons);
        }
        Self {
            themes: active_icon_themes(),
            roots,
            cache: HashMap::new(),
        }
    }

    fn resolve(&mut self, name: &str) -> Option<String> {
        let key = name.trim();
        if key.is_empty() {
            return None;
        }
        if let Some(hit) = self.cache.get(key) {
            return hit.clone();
        }
        let found = self.resolve_uncached(key);
        self.cache.insert(key.to_string(), found.clone());
        found
    }

    fn resolve_uncached(&self, name: &str) -> Option<String> {
        let direct = Path::new(name);
        if direct.is_absolute() && direct.is_file() && is_supported_icon(direct) {
            return Some(direct.to_string_lossy().into_owned());
        }

        let base = name
            .strip_suffix(".png")
            .or_else(|| name.strip_suffix(".svg"))
            .unwrap_or(name);
        let candidates = if base.to_ascii_lowercase() != base {
            vec![base.to_string(), base.to_ascii_lowercase()]
        } else {
            vec![base.to_string()]
        };

        const SIZES: &[&str] = &[
            "1024x1024",
            "512x512",
            "256x256",
            "128x128",
            "96x96",
            "64x64",
            "48x48",
            "scalable",
            "32x32",
            "24x24",
            "22x22",
            "16x16",
        ];
        const SUBS: &[&str] = &["apps", "preferences", "categories", "actions", "places", "devices", "status"];

        for theme in &self.themes {
            for root in &self.roots {
                let theme_dir = root.join(theme);
                if !theme_dir.is_dir() {
                    continue;
                }
                for cand in &candidates {
                    for size in SIZES {
                        for sub in SUBS {
                            for ext in ["png", "svg"] {
                                let p = theme_dir.join(size).join(sub).join(format!("{cand}.{ext}"));
                                if p.is_file() {
                                    return Some(p.to_string_lossy().into_owned());
                                }
                            }
                        }
                    }
                    // Also check <theme>/apps/<size>/<name>.{png,svg} (e.g. Breeze/Tela layouts)
                    for sub in SUBS {
                        for size in ["scalable", "64", "48", "32", "24", "16"] {
                            for ext in ["png", "svg"] {
                                let p = theme_dir.join(sub).join(size).join(format!("{cand}.{ext}"));
                                if p.is_file() {
                                    return Some(p.to_string_lossy().into_owned());
                                }
                            }
                        }
                    }
                }
            }
        }

        for cand in &candidates {
            for ext in ["png", "svg"] {
                let pix = PathBuf::from(format!("/usr/share/pixmaps/{cand}.{ext}"));
                if pix.is_file() {
                    return Some(pix.to_string_lossy().into_owned());
                }
            }
        }
        None
    }
}

fn is_supported_icon(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("png" | "svg")
    )
}

fn is_chromium_pwa_id(id: &str) -> bool {
    let low = id.to_ascii_lowercase();
    low.starts_with("chrome-")
        || low.starts_with("chromium-")
        || low.starts_with("brave-")
        || low.starts_with("msedge-")
}

pub fn host_from_pwa_id(id: &str) -> Option<String> {
    let low = id.trim().to_ascii_lowercase();
    let stripped = ["chrome-", "chromium-", "brave-", "msedge-"]
        .into_iter()
        .find_map(|pfx| low.strip_prefix(pfx))?;
    let before_profile = stripped
        .rsplit_once('-')
        .and_then(|(head, tail)| {
            if tail == "default" || tail.starts_with("profile_") {
                Some(head)
            } else {
                None
            }
        })
        .unwrap_or(stripped);
    let host = before_profile.split("__").next().unwrap_or(before_profile);
    if host.contains('.') {
        Some(host.to_string())
    } else {
        None
    }
}

fn collect_desktop_files(root: &Path, prefix: &str, depth: usize, out: &mut BTreeMap<String, PathBuf>) {
    if depth > 2 || !root.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(root) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}-{name}")
        };
        if path.is_dir() {
            collect_desktop_files(&path, &rel, depth + 1, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
            let id = rel.strip_suffix(".desktop").unwrap_or(&rel).to_string();
            out.insert(id, path);
        }
    }
}

fn parse_desktop_entry(id: &str, path: &Path, icons: &mut IconResolver) -> Option<AppEntry> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_section = false;
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut generic_name = String::new();
    let mut comment = String::new();
    let mut keywords = String::new();
    let mut icon_name = String::new();
    let mut exec_raw = String::new();
    let mut working_dir = String::new();
    let mut try_exec = String::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if in_section {
                break;
            }
            in_section = line == "[Desktop Entry]";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "Type" => entry_type = val.to_string(),
            "Name" => name = val.to_string(),
            "GenericName" => generic_name = val.to_string(),
            "Comment" => comment = val.to_string(),
            "Keywords" => keywords = val.replace(';', " "),
            "Icon" => icon_name = val.to_string(),
            "Exec" => exec_raw = val.to_string(),
            "Path" => working_dir = val.to_string(),
            "TryExec" => try_exec = val.to_string(),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden || name.is_empty() || exec_raw.is_empty() {
        return None;
    }
    if !try_exec.is_empty() && find_in_path(&try_exec).is_none() {
        return None;
    }
    let exec = parse_exec_line(&exec_raw, terminal);
    if exec.is_empty() {
        return None;
    }

    let kind = if is_chromium_pwa_id(id) {
        AppKind::Web
    } else {
        AppKind::Desktop
    };
    let icon_path = icons.resolve(&icon_name);
    let kw = [
        name.as_str(),
        generic_name.as_str(),
        comment.as_str(),
        keywords.as_str(),
        id,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ");

    Some(AppEntry {
        id: id.to_string(),
        name,
        kind,
        icon_path,
        keywords: kw,
        exec,
        working_dir: (!working_dir.is_empty()).then_some(working_dir),
        launch_count: 0,
    })
}

fn resolve_webapp_icon(file: &str) -> Option<String> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share"));
    let candidates = [
        data_home.join("wibu-shell/icons/webapps").join(file),
        PathBuf::from("/usr/share/wibu-shell/assets/icons/webapps").join(file),
        PathBuf::from("assets/icons/webapps").join(file),
        home_dir()
            .join("Projects/wibu-shell/assets/icons/webapps")
            .join(file),
    ];
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}

struct PanelDef {
    id: &'static str,
    name: &'static str,
    cmd: &'static [&'static str],
    icon_names: &'static [&'static str],
    keywords: &'static str,
}

fn build_panel_entries(icons: &mut IconResolver) -> Vec<AppEntry> {
    const DEFS: &[PanelDef] = &[
        PanelDef {
            id: "panel:hub",
            name: "Control Hub",
            cmd: &["wibu-ctl", "ui", "panel"],
            icon_names: &["preferences-system", "configure", "applications-system"],
            keywords: "control hub performance fan keyboard bluetooth display wifi audio",
        },
        PanelDef {
            id: "panel:pocket",
            name: "WibuPhone OS",
            cmd: &["wibu-ctl", "ui", "pocket"],
            icon_names: &["phone", "smartphone", "applications-games"],
            keywords: "wibuphone pocket phone virtual smartphone os gimmick snake gacha",
        },
        PanelDef {
            id: "panel:clipboard",
            name: "Clipboard Studio",
            cmd: &["wibu-ctl", "ui", "clipboard"],
            icon_names: &["edit-paste", "klipper", "accessories-clipboard"],
            keywords: "clipboard history paste pin scratchpad notes kaomoji",
        },
        PanelDef {
            id: "panel:wallpapers_studio",
            name: "Wallpaper & Theme Studio",
            cmd: &["wibu-ctl", "ui", "wallpapers"],
            icon_names: &["preferences-desktop-wallpaper", "wallpaper", "image-x-generic"],
            keywords: "wallpaper theme studio matugen color palette scheme rgb",
        },
        PanelDef {
            id: "panel:settings",
            name: "Wibu Settings",
            cmd: &["wibu-ctl", "ui", "settings"],
            icon_names: &["preferences-other", "preferences-system", "configure"],
            keywords: "settings config preferences wibu-shell toml depth clock alerts",
        },
        PanelDef {
            id: "panel:power",
            name: "Power Menu",
            cmd: &["wibu-ctl", "ui", "powermenu"],
            icon_names: &["system-shutdown", "application-exit"],
            keywords: "power menu shutdown reboot sleep hibernate logout",
        },
        PanelDef {
            id: "panel:bar",
            name: "Top Bar",
            cmd: &["wibu-ctl", "ui", "bar"],
            icon_names: &["panel", "preferences-desktop-display", "video-display"],
            keywords: "top bar workspaces clock status",
        },
        PanelDef {
            id: "panel:mc",
            name: "MC Tablet",
            cmd: &["wibu-ctl", "ui", "mc"],
            icon_names: &["applications-games", "minecraft", "utilities-terminal"],
            keywords: "minecraft server pterodactyl console tablet mc",
        },
        PanelDef {
            id: "panel:dock",
            name: "Wibu Dock",
            cmd: &["wibu-ctl", "ui", "dock"],
            icon_names: &["dock", "preferences-desktop-display", "panel"],
            keywords: "dock taskbar clipboard timer pomodoro",
        },
        PanelDef {
            id: "panel:overview",
            name: "Niri Overview",
            cmd: &["niri", "msg", "action", "toggle-overview"],
            icon_names: &["view-grid", "preferences-system-windows", "window-duplicate"],
            keywords: "overview windows workspace niri expose",
        },
        PanelDef {
            id: "panel:wallpapers",
            name: "Wallpaper Selector",
            cmd: &["wibu-ctl", "wallpaper"],
            icon_names: &["preferences-desktop-wallpaper", "wallpaper", "image-x-generic"],
            keywords: "wallpaper background skwd tema theme matugen",
        },
        PanelDef {
            id: "panel:screenshot",
            name: "Screenshot Region",
            cmd: &["wibu-ctl", "screenshot"],
            icon_names: &["applets-screenshooter", "ksnapshot", "camera-photo"],
            keywords: "screenshot snip region capture area ocr swappy",
        },
        PanelDef {
            id: "panel:picker",
            name: "Color Picker",
            cmd: &["wibu-ctl", "pick-color"],
            icon_names: &["color-picker", "kcolorchooser", "gcolor3"],
            keywords: "color picker eyedropper hex rgb",
        },
        PanelDef {
            id: "panel:lock",
            name: "Lock Screen",
            cmd: &["wibu-ctl", "lock"],
            icon_names: &["system-lock-screen", "lock"],
            keywords: "lock screen kunci layar",
        },
    ];

    DEFS.iter()
        .map(|d| {
            let icon_path = d.icon_names.iter().find_map(|n| icons.resolve(n));
            AppEntry {
                id: d.id.to_string(),
                name: d.name.to_string(),
                kind: AppKind::Panel,
                icon_path,
                keywords: d.keywords.to_string(),
                exec: d.cmd.iter().map(|s| (*s).to_string()).collect(),
                working_dir: None,
                launch_count: 0,
            }
        })
        .collect()
}

pub fn sort_entries(entries: &mut [AppEntry]) {
    entries.sort_by(|a, b| {
        b.launch_count
            .cmp(&a.launch_count)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
}

pub fn list_apps() -> Vec<AppEntry> {
    let mut files = BTreeMap::new();
    collect_desktop_files(Path::new("/usr/share/applications"), "", 0, &mut files);
    collect_desktop_files(&home_dir().join(".local/share/applications"), "", 0, &mut files);

    let mut icons = IconResolver::new();
    let mut entries = Vec::with_capacity(files.len() + 18);
    let mut installed_pwa_hosts = HashSet::new();

    for (id, path) in &files {
        if let Some(entry) = parse_desktop_entry(id, path, &mut icons) {
            if entry.kind == AppKind::Web
                && let Some(host) = host_from_pwa_id(&entry.id)
            {
                installed_pwa_hosts.insert(host);
            }
            entries.push(entry);
        }
    }

    let browser = detect_chromium();
    for &(id, name, url, icon_file, keywords) in CURATED_WEB_APPS {
        let hosts = CURATED_HOSTS
            .iter()
            .find(|(k, _)| *k == id)
            .map(|(_, h)| *h)
            .unwrap_or(&[]);
        if hosts.iter().any(|h| installed_pwa_hosts.contains(*h)) {
            continue;
        }
        let exec = match browser {
            Some(bin) => vec![bin.to_string(), format!("--app={url}")],
            None => vec!["xdg-open".to_string(), url.to_string()],
        };
        entries.push(AppEntry {
            id: id.to_string(),
            name: name.to_string(),
            kind: AppKind::Web,
            icon_path: resolve_webapp_icon(icon_file),
            keywords: keywords.to_string(),
            exec,
            working_dir: None,
            launch_count: 0,
        });
    }

    entries.extend(build_panel_entries(&mut icons));

    let usage = load_usage_counts();
    for entry in &mut entries {
        if let Some(&cnt) = usage.get(&entry.id) {
            entry.launch_count = cnt;
        }
    }
    sort_entries(&mut entries);
    entries
}

pub fn find_entry(id: &str) -> Option<AppEntry> {
    list_apps().into_iter().find(|e| e.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exec_and_strips_field_codes() {
        let got = parse_exec_line("firefox --new-window %U --title \"My %% App\"", false);
        assert_eq!(got, vec!["firefox", "--new-window", "--title", "My % App"]);
    }

    #[test]
    fn wraps_terminal_apps() {
        let got = parse_exec_line("btop --utf-force", true);
        assert!(got.len() >= 3);
        assert_eq!(got.last().map(String::as_str), Some("--utf-force"));
    }

    #[test]
    fn extracts_pwa_host() {
        assert_eq!(
            host_from_pwa_id("chrome-www.pixiv.net__-Default").as_deref(),
            Some("www.pixiv.net")
        );
        assert_eq!(
            host_from_pwa_id("chrome-discord.com__app-Default").as_deref(),
            Some("discord.com")
        );
        assert_eq!(host_from_pwa_id("firefox"), None);
    }

    #[test]
    fn sorts_by_launch_count_desc_then_name_asc() {
        let mut items = vec![
            AppEntry {
                id: "b".into(),
                name: "Beta".into(),
                kind: AppKind::Desktop,
                icon_path: None,
                keywords: String::new(),
                exec: vec!["beta".into()],
                working_dir: None,
                launch_count: 1,
            },
            AppEntry {
                id: "a".into(),
                name: "Alpha".into(),
                kind: AppKind::Desktop,
                icon_path: None,
                keywords: String::new(),
                exec: vec!["alpha".into()],
                working_dir: None,
                launch_count: 5,
            },
            AppEntry {
                id: "z".into(),
                name: "Aardvark".into(),
                kind: AppKind::Desktop,
                icon_path: None,
                keywords: String::new(),
                exec: vec!["aardvark".into()],
                working_dir: None,
                launch_count: 1,
            },
        ];
        sort_entries(&mut items);
        let ids: Vec<_> = items.into_iter().map(|i| i.id).collect();
        assert_eq!(ids, vec!["a", "z", "b"]);
    }
}
