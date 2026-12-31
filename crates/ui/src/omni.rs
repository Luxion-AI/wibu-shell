//! 2.5D Omni-Search engine for the ROG Phone 9 App Launcher:
//! - Live Calculator (`calc.rs`) + Offline Unit & Currency Converter (`100 usd to idr`, `32c to f`, `5km to mi`)
//! - Hex Color Inspector (`#45d2c4`)
//! - Quick Commands (`> lock`, `> clipboard`, `> caffeine`, `> reload niri`, `> restart audio`, ...)
//! - Open Niri Window Switcher (`w:` prefix + smart window matches)
//! - Clipboard History Search (`c:` prefix)
//! - Kaomoji & Symbol Picker (`:` prefix)
//! - Quick Web Search (`yt:`, `g:`, `aw:`, `gh:`)
//! - Instant Translator (`tr:`, `tr-en:`, `tr-ja:`, `tr-id:`)

use crate::calc::evaluate_calc;
use crate::theme::hex_rgb;
use wibu_proto::{ClipboardItem, NiriSnapshot};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OmniAction {
    CopyAndPaste(String),
    CopyOnly(String),
    CopyClipId(String),
    FocusWindow(u64),
    OpenUrl(String),
    QuickCmd(&'static str),
    SetTheme(String, Option<String>),
    SetDisplayBrightness(String, u8),
    SetDisplayWarmth(u32),
    SetWindowShader(String),
    WallpaperStep(String),
    SyncBoot,
    ApplyScene(String),
    ZapQuery(String),
    ZapAppQuery(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmniItem {
    pub badge: String,
    pub title: String,
    pub subtitle: String,
    pub action: OmniAction,
    pub swatch: Option<(u8, u8, u8)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmniBanner {
    pub badge: String,
    pub text: String,
    pub action_hint: String,
    pub action: Option<OmniAction>,
    pub swatch: Option<(u8, u8, u8)>,
}

const QUICK_COMMANDS: &[(&str, &str, &str, &str)] = &[
    ("clipboard", "Clipboard Studio", "Browse history, pin & auto-paste", "clip history paste notes"),
    ("hub", "Control Hub", "Open 4-tab Quick · Audio · Net · Power deck", "control panel wifi bt audio"),
    ("power", "Power Deck", "Lock, Sleep, Reboot, or Shutdown", "powermenu shutdown reboot"),
    ("mc", "MC Tablet", "Open Minecraft server console", "minecraft server console"),
    ("lock", "Lock Screen", "Lock session with wibu-lock", "sleep lockscreen pam"),
    ("screenshot", "Region Screenshot", "Capture area with preview & annotate", "snip grim capture"),
    ("ocr", "Screenshot OCR", "Extract text from screen region", "text tesseract scan"),
    ("qr", "QR Scanner", "Decode QR codes locally", "qrcode barcode zbar scan"),
    ("keybinds", "Keybind Cheatsheet", "Search Niri & shell shortcuts (Mod+/)", "hotkey shortcut help"),
    ("emoji", "Emoji & Kaomoji", "Pick emoji, kaomoji & symbols (Mod+.)", "emoticon symbol icon"),
    ("shelf", "Dock Quick Files", "Open Downloads, Screenshots & Shelf", "files folder tray drop"),
    ("eqpad", "Wibu Pad EQ", "10-band handheld EQ + FFT (Mod+Alt+Q)", "audiophile easyeffects equalizer pad"),
    ("transition", "Preview Transition", "Test screen wipe effect (Iris/Star/Ring/Blocks)", "shader fx wipe animation"),
    ("record", "Screen Recorder", "Start or stop wf-recorder capture", "video rec capture"),
    ("picker", "Color Picker", "Sample pixel #HEX from screen", "hex eyedropper"),
    ("wallpaper", "Wallpaper Studio", "Switch wallpapers, Wallhaven & themes", "skwd theme background color wallhaven"),
    ("desktop_edit", "Edit Desktop Widgets", "Arrange Clock, To-Do, Notes & Visualizer", "widgets scrapbook visualizer edit desktop"),
    ("lyrics", "Toggle Floating Lyrics", "Show or hide synced desktop lyrics", "karaoke music song lrclib"),
    ("settings", "Settings Studio", "Configure UI, modes, alerts & Look Packs", "config preferences setup"),
    ("updates", "System Updates", "Open Arch, AUR & Wibu-Shell updates popup (Mod+Alt+U)", "zap pacman paru aur update"),
    ("upgrade", "Upgrade System (zap)", "Run full Arch, AUR & AppImage upgrade in terminal", "zap syu pacman paru yay update"),
    ("wibuphone", "WibuPhone OS", "Open virtual 2.5D phone (Mod+M)", "pocket phone gimmick gacha snake chat"),
    ("scenes", "Scenes Wheel", "Pick Coding, Gaming Chill, Overlord, or Chill", "preset scene focus gaming"),
    ("game_mode", "Toggle Game Mode", "Power + fan boost + DND + Mini HUD", "gaming fps performance"),
    ("cinema_mode", "Toggle Cinema Mode", "Keep screen awake + DND for video", "anime movie fullscreen"),
    ("hud", "Toggle Telemetry HUD", "Show or hide CPU/GPU/Watt capsule", "overlay fps temp"),
    ("caffeine", "Toggle Caffeine", "Keep display awake while working", "awake inhibit sleep"),
    ("night_light", "Toggle Night Light", "Warm screen via native CRTC Gamma LUT (4000K)", "warm blue light gamma lut"),
    ("reload_niri", "Reload Niri Config", "Reload ~/.config/niri without logging out", "niri config keybind"),
    ("restart_audio", "Restart Audio Stack", "Restart PipeWire & WirePlumber", "pipewire easyeffects sound"),
    ("clear_clipboard", "Clear Unpinned Clips", "Delete unpinned history (keeps pinned)", "wipe cliphist"),
];

const KAOMOJI_ENTRIES: &[(&str, &str, &str)] = &[
    ("sparkle", "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧", "happy excited magic"),
    ("shrug", "¯\\_(ツ)_/¯", "dunno idk whatever"),
    ("cute", "(´• ω •`)", "kawaii uwu soft"),
    ("flip", "(╯°□°）╯︵ ┻━┻", "table rage angry"),
    ("unflip", "┬─┬ノ( º _ ºノ)", "table calm fix"),
    ("hug", "(づ｡◕‿‿◕｡)づ", "love comfort"),
    ("wave", "ヾ(•ω•`)o", "hello hi bye"),
    ("cool", "(⌐■_■)", "sunglasses deal"),
    ("blush", "(⁄ ⁄•⁄ω⁄•⁄ ⁄)", "shy embarrassed"),
    ("cry", "(╥﹏╥)", "sad tears"),
    ("lenny", "( ͡° ͜ʖ ͡°)", "smirk face"),
    ("bear", "ʕ•ᴥ•ʔ", "kuma cute"),
    ("cat", "(=^･ω･^=)", "neko nya"),
    ("music", "♪(´▽｀)", "song audiophile"),
    ("check", "✓", "ok done tick"),
    ("cross", "✗", "no cancel x"),
    ("arrow", "→", "right next"),
    ("star", "★", "favorite rating"),
];

pub fn is_omni_list_mode(query: &str) -> bool {
    let t = query.trim_start();
    t.starts_with('>')
        || t.starts_with(':')
        || has_prefix_ci(t, "w:")
        || has_prefix_ci(t, "c:")
        || has_prefix_ci(t, "yt:")
        || has_prefix_ci(t, "g:")
        || has_prefix_ci(t, "aw:")
        || has_prefix_ci(t, "aur:")
        || has_prefix_ci(t, "gh:")
        || has_prefix_ci(t, "zap:")
        || has_prefix_ci(t, "app:")
        || has_prefix_ci(t, "pkg:")
        || parse_translate_query(t).is_some()
}

fn has_prefix_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

pub fn parse_translate_query(query: &str) -> Option<(&'static str, String)> {
    let t = query.trim();
    for (pref, lang) in [
        ("tr-en:", "en"),
        ("tren:", "en"),
        ("tr-ja:", "ja"),
        ("trja:", "ja"),
        ("tr-id:", "id"),
        ("trid:", "id"),
        ("tr:", "id"),
    ] {
        if has_prefix_ci(t, pref) {
            let body = t[pref.len()..].trim().to_string();
            return Some((lang, body));
        }
    }
    None
}

pub fn parse_hex_color_info(query: &str) -> Option<((u8, u8, u8), String, String)> {
    let t = query.trim();
    let hex = t.strip_prefix('#')?;
    let normalized = if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!("#{}", hex.to_ascii_uppercase())
    } else if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!(
            "#{0}{0}{1}{1}{2}{2}",
            &hex[0..1],
            &hex[1..2],
            &hex[2..3]
        )
        .to_ascii_uppercase()
    } else {
        return None;
    };
    let (r, g, b) = hex_rgb(&normalized);
    Some((
        (r, g, b),
        format!("{normalized}  ·  rgb({r}, {g}, {b})"),
        normalized,
    ))
}

/// Offline unit & approximate currency converter: e.g. `100 usd to idr`, `5km to mi`, `32 c to f`, `512 mb to gb`.
pub fn parse_unit_conversion(query: &str) -> Option<(String, String)> {
    let raw = query.trim().to_ascii_lowercase();
    if raw.len() < 4 {
        return None;
    }
    // Split on " to " or " in "
    let (lhs, dst) = raw
        .split_once(" to ")
        .or_else(|| raw.split_once(" in "))?;
    let dst = dst.trim();
    if dst.is_empty() || dst.contains(' ') {
        return None;
    }
    let lhs = lhs.trim();
    let split_at = lhs
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+')
        .unwrap_or(lhs.len());
    let num_str = lhs[..split_at].trim();
    let src = lhs[split_at..].trim();
    if num_str.is_empty() || src.is_empty() {
        return None;
    }
    let val: f64 = num_str.parse().ok()?;
    if !val.is_finite() {
        return None;
    }

    let (converted, unit_lbl) = convert_pair(val, src, dst)?;
    let formatted = format_number_clean(converted);
    Some((format!("{formatted} {unit_lbl}"), format!("{formatted} {unit_lbl}")))
}

fn convert_pair(val: f64, src: &str, dst: &str) -> Option<(f64, &'static str)> {
    // Temperature
    match (src, dst) {
        ("c" | "cel" | "celsius", "f" | "fah" | "fahrenheit") => {
            return Some((val * 9.0 / 5.0 + 32.0, "°F"));
        }
        ("f" | "fah" | "fahrenheit", "c" | "cel" | "celsius") => {
            return Some(((val - 32.0) * 5.0 / 9.0, "°C"));
        }
        ("c" | "celsius", "k" | "kelvin") => return Some((val + 273.15, "K")),
        ("k" | "kelvin", "c" | "celsius") => return Some((val - 273.15, "°C")),
        _ => {}
    }

    // Length (meters)
    let len_m = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "mm" => Some((0.001, "mm")),
            "cm" => Some((0.01, "cm")),
            "m" => Some((1.0, "m")),
            "km" => Some((1000.0, "km")),
            "in" | "inch" => Some((0.0254, "in")),
            "ft" | "feet" => Some((0.3048, "ft")),
            "mi" | "mile" | "miles" => Some((1609.344, "mi")),
            _ => None,
        }
    };
    if let (Some((sf, _)), Some((df, dl))) = (len_m(src), len_m(dst)) {
        return Some((val * sf / df, dl));
    }

    // Weight (grams)
    let mass_g = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "mg" => Some((0.001, "mg")),
            "g" => Some((1.0, "g")),
            "kg" => Some((1000.0, "kg")),
            "oz" => Some((28.349523, "oz")),
            "lb" | "lbs" => Some((453.59237, "lb")),
            _ => None,
        }
    };
    if let (Some((sf, _)), Some((df, dl))) = (mass_g(src), mass_g(dst)) {
        return Some((val * sf / df, dl));
    }

    // Data storage (bytes, binary KiB/MiB/GiB/TiB)
    let bytes_f = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "b" => Some((1.0, "B")),
            "kb" | "kib" => Some((1024.0, "KB")),
            "mb" | "mib" => Some((1024.0 * 1024.0, "MB")),
            "gb" | "gib" => Some((1024.0 * 1024.0 * 1024.0, "GB")),
            "tb" | "tib" => Some((1024.0_f64.powi(4), "TB")),
            _ => None,
        }
    };
    if let (Some((sf, _)), Some((df, dl))) = (bytes_f(src), bytes_f(dst)) {
        return Some((val * sf / df, dl));
    }

    // Time (seconds)
    let time_s = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "ms" => Some((0.001, "ms")),
            "s" | "sec" => Some((1.0, "s")),
            "min" | "m" => Some((60.0, "min")),
            "h" | "hr" | "hour" | "hours" => Some((3600.0, "h")),
            "d" | "day" | "days" => Some((86400.0, "d")),
            _ => None,
        }
    };
    if let (Some((sf, _)), Some((df, dl))) = (time_s(src), time_s(dst)) {
        return Some((val * sf / df, dl));
    }

    // Reference currency rates (IDR base, handy quick estimate offline)
    let cur_idr = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "idr" | "rp" => Some((1.0, "IDR")),
            "usd" | "$" => Some((16_200.0, "USD")),
            "eur" => Some((17_500.0, "EUR")),
            "jpy" | "yen" => Some((108.0, "JPY")),
            "sgd" => Some((12_100.0, "SGD")),
            "myr" | "rm" => Some((3_650.0, "MYR")),
            "gbp" => Some((20_500.0, "GBP")),
            _ => None,
        }
    };
    if let (Some((sf, _)), Some((df, dl))) = (cur_idr(src), cur_idr(dst)) {
        return Some((val * sf / df, dl));
    }

    None
}

fn format_number_clean(v: f64) -> String {
    if v.abs() >= 1000.0 && (v - v.round()).abs() < 0.01 {
        let n = v.round() as i64;
        let neg = n < 0;
        let s = n.unsigned_abs().to_string();
        let mut out = String::new();
        for (i, ch) in s.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                out.push(',');
            }
            out.push(ch);
        }
        let rev: String = out.chars().rev().collect();
        return if neg { format!("-{rev}") } else { rev };
    }
    let s = format!("{v:.4}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".into()
    } else {
        trimmed.to_string()
    }
}

pub fn build_omni_banner(
    query: &str,
    niri: &NiriSnapshot,
    tr_result: Option<(&str, &str)>,
    tr_loading: bool,
) -> Option<OmniBanner> {
    if let Some((lang, body)) = parse_translate_query(query) {
        let badge = format!("TR -> {}", lang.to_ascii_uppercase());
        if body.is_empty() {
            return Some(OmniBanner {
                badge,
                text: "Ketik teks lalu Enter...".into(),
                action_hint: "tr-en: / tr-ja:".into(),
                action: None,
                swatch: None,
            });
        }
        if let Some((cached_q, translated)) = tr_result
            && cached_q == query.trim()
        {
            return Some(OmniBanner {
                badge,
                text: translated.to_string(),
                action_hint: "Paste".into(),
                action: Some(OmniAction::CopyAndPaste(translated.to_string())),
                swatch: None,
            });
        }
        return Some(OmniBanner {
            badge,
            text: if tr_loading {
                format!("Menerjemahkan \"{body}\"...")
            } else {
                format!("Enter untuk terjemahkan \"{body}\"")
            },
            action_hint: "...".into(),
            action: None,
            swatch: None,
        });
    }

    if let Some((display, copy_val)) = parse_unit_conversion(query) {
        return Some(OmniBanner {
            badge: "UNIT".into(),
            text: format!("= {display}"),
            action_hint: "Copy".into(),
            action: Some(OmniAction::CopyOnly(copy_val)),
            swatch: None,
        });
    }

    if let Some((rgb, display, copy_val)) = parse_hex_color_info(query) {
        return Some(OmniBanner {
            badge: "HEX".into(),
            text: display,
            action_hint: "Copy".into(),
            action: Some(OmniAction::CopyOnly(copy_val)),
            swatch: Some(rgb),
        });
    }

    if let Some(res) = evaluate_calc(query) {
        return Some(OmniBanner {
            badge: "CALC".into(),
            text: format!("= {res}"),
            action_hint: "Copy".into(),
            action: Some(OmniAction::CopyOnly(res)),
            swatch: None,
        });
    }

    // Smart open-window jump chip during normal search (len >= 2, non-prefix)
    let q = query.trim();
    if !is_omni_list_mode(q) && q.chars().count() >= 2 {
        let wins = niri_window_items(&q.to_ascii_lowercase(), niri);
        if let Some(first) = wins.into_iter().next() {
            return Some(OmniBanner {
                badge: first.badge,
                text: first.title,
                action_hint: "Jump".into(),
                action: Some(first.action),
                swatch: None,
            });
        }
    }

    None
}

pub fn build_omni_items(
    query: &str,
    niri: &NiriSnapshot,
    clips: &[ClipboardItem],
    tr_result: Option<(&str, &str)>,
) -> Vec<OmniItem> {
    let t = query.trim_start();

    // 1. Translator mode (`tr:` / `tr-en:` / `tr-ja:`)
    if let Some((lang, body)) = parse_translate_query(t) {
        let mut items = Vec::new();
        if let Some((cq, translated)) = tr_result
            && cq == t.trim()
        {
            items.push(OmniItem {
                badge: format!("TR {}", lang.to_ascii_uppercase()),
                title: translated.to_string(),
                subtitle: format!("Enter: Copy & Auto-Paste · dari \"{body}\""),
                action: OmniAction::CopyAndPaste(translated.to_string()),
                swatch: None,
            });
        }
        if !body.is_empty() {
            let enc = url_encode(&body);
            items.push(OmniItem {
                badge: "WEB".into(),
                title: format!("Buka di Google Translate ({lang})"),
                subtitle: body,
                action: OmniAction::OpenUrl(format!(
                    "https://translate.google.com/?sl=auto&tl={lang}&text={enc}&op=translate"
                )),
                swatch: None,
            });
        }
        return items;
    }

    // 2. Quick Commands (`>`) including argument-aware live controls
    if let Some(rest) = t.strip_prefix('>') {
        let q = rest.trim().to_ascii_lowercase();
        let mut out: Vec<OmniItem> = Vec::new();
        let parts: Vec<&str> = q.split_whitespace().collect();

        match parts.as_slice() {
            ["theme", preset] => {
                out.push(OmniItem {
                    badge: "THEME".into(),
                    title: format!("Switch theme → {preset}"),
                    subtitle: "Apply preset across desktop, terminal & browser".into(),
                    action: OmniAction::SetTheme((*preset).into(), None),
                    swatch: None,
                });
            }
            ["theme", preset, mode] if matches!(*mode, "dark" | "darker" | "light") => {
                out.push(OmniItem {
                    badge: "THEME".into(),
                    title: format!("Switch theme → {preset} ({mode})"),
                    subtitle: "Apply preset & brightness mode across all apps".into(),
                    action: OmniAction::SetTheme((*preset).into(), Some((*mode).into())),
                    swatch: None,
                });
            }
            ["dim", pct_s] => {
                if let Ok(pct) = pct_s.trim_end_matches('%').parse::<u8>() {
                    let p = pct.clamp(15, 100);
                    out.push(OmniItem {
                        badge: "DIM".into(),
                        title: format!("External brightness → {p}%"),
                        subtitle: "Adjust secondary display via native CRTC Gamma LUT".into(),
                        action: OmniAction::SetDisplayBrightness("external".into(), p),
                        swatch: None,
                    });
                }
            }
            ["dim", target, pct_s] => {
                if let Ok(pct) = pct_s.trim_end_matches('%').parse::<u8>() {
                    let p = pct.clamp(15, 100);
                    out.push(OmniItem {
                        badge: "DIM".into(),
                        title: format!("{target} brightness → {p}%"),
                        subtitle: "Adjust target display brightness".into(),
                        action: OmniAction::SetDisplayBrightness((*target).into(), p),
                        swatch: None,
                    });
                }
            }
            ["warm", val] => {
                let k = if matches!(*val, "off" | "normal" | "6500" | "6500k") {
                    Some(6500)
                } else {
                    val.trim_end_matches('k')
                        .parse::<u32>()
                        .ok()
                        .map(|n| n.clamp(2700, 6500))
                };
                if let Some(temp_k) = k {
                    out.push(OmniItem {
                        badge: "WARM".into(),
                        title: if temp_k >= 6500 {
                            "Color warmth → Normal (6500K)".into()
                        } else {
                            format!("Color warmth → {temp_k}K")
                        },
                        subtitle: "Native CRTC Gamma LUT warmth across displays".into(),
                        action: OmniAction::SetDisplayWarmth(temp_k),
                        swatch: None,
                    });
                }
            }
            ["shader", sh] if matches!(*sh, "enamel" | "crt" | "sticker" | "minimal") => {
                out.push(OmniItem {
                    badge: "FX".into(),
                    title: format!("Window shader → {sh}"),
                    subtitle: "Apply Niri GLSL open/close animation preset".into(),
                    action: OmniAction::SetWindowShader((*sh).into()),
                    swatch: None,
                });
            }
            ["wall", act] if matches!(*act, "next" | "prev" | "random") => {
                out.push(OmniItem {
                    badge: "WALL".into(),
                    title: format!("Wallpaper: {act}"),
                    subtitle: "Run 144Hz GPU shader transition".into(),
                    action: OmniAction::WallpaperStep((*act).into()),
                    swatch: None,
                });
            }
            ["sync", "boot"] => {
                out.push(OmniItem {
                    badge: "BOOT".into(),
                    title: "Sync theme to Plymouth & Limine".into(),
                    subtitle: "Runs `wibu-ctl theme sync-boot` via polkit".into(),
                    action: OmniAction::SyncBoot,
                    swatch: None,
                });
            }
            ["scene", s]
                if matches!(
                    *s,
                    "coding"
                        | "code"
                        | "focus"
                        | "gaming-chill"
                        | "gaming-overlord"
                        | "overlord"
                        | "gaming"
                        | "chill"
                ) =>
            {
                let norm = match *s {
                    "code" | "focus" => "coding",
                    "gaming" | "overlord" => "gaming-overlord",
                    other => other,
                };
                out.push(OmniItem {
                    badge: "SCENE".into(),
                    title: format!("Apply scene: {norm}"),
                    subtitle: "Pure shell & hardware state (no apps launched)".into(),
                    action: OmniAction::ApplyScene(norm.into()),
                    swatch: None,
                });
            }
            _ => {}
        }

        out.extend(
            QUICK_COMMANDS
                .iter()
                .filter(|(cmd, title, desc, kw)| {
                    q.is_empty()
                        || cmd.contains(&q)
                        || title.to_ascii_lowercase().contains(&q)
                        || desc.to_ascii_lowercase().contains(&q)
                        || kw.contains(&q)
                })
                .map(|(cmd, title, desc, _)| OmniItem {
                    badge: "CMD".into(),
                    title: (*title).to_string(),
                    subtitle: (*desc).to_string(),
                    action: OmniAction::QuickCmd(cmd),
                    swatch: None,
                }),
        );
        return out;
    }

    // 3. Open Niri Windows (`w:`)
    if has_prefix_ci(t, "w:") {
        let q = t[2..].trim().to_ascii_lowercase();
        return niri_window_items(&q, niri);
    }

    // 4. Clipboard History Search (`c:`)
    if has_prefix_ci(t, "c:") {
        let q = t[2..].trim().to_ascii_lowercase();
        return clips
            .iter()
            .filter(|it| {
                q.is_empty()
                    || it.preview.to_ascii_lowercase().contains(&q)
                    || it.kind.to_ascii_lowercase().contains(&q)
            })
            .take(24)
            .map(|it| OmniItem {
                badge: if it.pinned {
                    "PIN".into()
                } else {
                    it.kind.to_ascii_uppercase()
                },
                title: it.preview.chars().take(46).collect(),
                subtitle: if it.is_image {
                    "Enter: Copy & Auto-Paste gambar".into()
                } else {
                    "Enter: Copy & Auto-Paste teks".into()
                },
                action: OmniAction::CopyClipId(it.id.clone()),
                swatch: if it.kind == "color" {
                    parse_hex_color_info(it.preview.trim()).map(|(rgb, _, _)| rgb)
                } else {
                    None
                },
            })
            .collect();
    }

    // 5. Kaomoji & Symbols (`:`)
    if let Some(rest) = t.strip_prefix(':') {
        let q = rest.trim().to_ascii_lowercase();
        return KAOMOJI_ENTRIES
            .iter()
            .filter(|(name, sym, kw)| {
                q.is_empty() || name.contains(&q) || sym.contains(&q) || kw.contains(&q)
            })
            .map(|(name, sym, _)| OmniItem {
                badge: "KAO".into(),
                title: (*sym).to_string(),
                subtitle: format!(":{name} · Enter untuk Auto-Paste"),
                action: OmniAction::CopyAndPaste((*sym).to_string()),
                swatch: None,
            })
            .collect();
    }

    // 6. Native zap-next Package Manager (`zap:`, `pkg:`)
    for pref in ["zap:", "pkg:"] {
        if has_prefix_ci(t, pref) {
            let term = t[pref.len()..].trim();
            if term.is_empty() {
                return vec![
                    OmniItem {
                        badge: "ZAP".into(),
                        title: "zap · Upgrade System (zap -Syu)".into(),
                        subtitle: "Upgrade official repos, AUR & AppImages in Alacritty".into(),
                        action: OmniAction::QuickCmd("upgrade"),
                        swatch: None,
                    },
                    OmniItem {
                        badge: "UPD".into(),
                        title: "Open System Updates Popup".into(),
                        subtitle: "Inspect pending Arch, AUR & Wibu-Shell updates".into(),
                        action: OmniAction::QuickCmd("updates"),
                        swatch: None,
                    },
                ];
            }
            return vec![OmniItem {
                badge: "ZAP".into(),
                title: format!("zap install / search: {term}"),
                subtitle: "Enter: Interactive repo + AUR + AppImage menu (mmap <50ms)".into(),
                action: OmniAction::ZapQuery(term.to_string()),
                swatch: None,
            }];
        }
    }

    // 6b. Native zap-next AppImage Manager (`app:`)
    if has_prefix_ci(t, "app:") {
        let term = t["app:".len()..].trim();
        return vec![OmniItem {
            badge: "APP".into(),
            title: if term.is_empty() {
                "zap app · List Managed AppImages".into()
            } else {
                format!("zap app search: {term}")
            },
            subtitle: "Enter: Manage or search AppImages via zap-next".into(),
            action: OmniAction::ZapAppQuery(term.to_string()),
            swatch: None,
        }];
    }

    // 7. Quick Web Search (`yt:`, `g:`, `aw:`, `aur:`, `gh:`)
    for (pref, badge, label, base_url) in [
        ("yt:", "YT", "YouTube Search", "https://www.youtube.com/results?search_query="),
        ("g:", "WEB", "Google Search", "https://www.google.com/search?q="),
        ("aw:", "WIKI", "Arch Wiki Search", "https://wiki.archlinux.org/index.php?search="),
        ("aur:", "AUR", "AUR Web Search", "https://aur.archlinux.org/packages?K="),
        ("gh:", "GIT", "GitHub Search", "https://github.com/search?q="),
    ] {
        if has_prefix_ci(t, pref) {
            let term = t[pref.len()..].trim();
            let title = if term.is_empty() {
                format!("{label} — ketik kata kunci...")
            } else {
                format!("{label}: {term}")
            };
            let url = if term.is_empty() {
                base_url.split('?').next().unwrap_or(base_url).to_string()
            } else {
                format!("{base_url}{}", url_encode(term))
            };
            return vec![OmniItem {
                badge: badge.into(),
                title,
                subtitle: "Enter untuk buka di browser default".into(),
                action: OmniAction::OpenUrl(url),
                swatch: None,
            }];
        }
    }

    Vec::new()
}

pub fn niri_window_items(q_low: &str, niri: &NiriSnapshot) -> Vec<OmniItem> {
    niri.windows
        .iter()
        .filter(|w| {
            if q_low.is_empty() {
                return true;
            }
            let title = w.title.as_deref().unwrap_or("").to_ascii_lowercase();
            let app = w.app_id.as_deref().unwrap_or("").to_ascii_lowercase();
            title.contains(q_low) || app.contains(q_low)
        })
        .map(|w| {
            let ws_idx = w
                .workspace_id
                .and_then(|wid| niri.workspaces.iter().find(|ws| ws.id == wid))
                .map(|ws| ws.idx)
                .unwrap_or(1);
            let app = w.app_id.as_deref().unwrap_or("Window");
            let title = w.title.as_deref().unwrap_or(app);
            OmniItem {
                badge: format!("WS {ws_idx}"),
                title: title.chars().take(46).collect(),
                subtitle: format!("{app} · Lompat ke jendela"),
                action: OmniAction::FocusWindow(w.id),
                swatch: None,
            }
        })
        .collect()
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// Non-blocking friendly synchronous HTTP translate helper (called inside `spawn_blocking`).
pub fn fetch_translation_sync(target_lang: &str, text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let enc = url_encode(trimmed);
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={target_lang}&dt=t&q={enc}"
    );
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(4)))
        .build()
        .new_agent();
    let mut resp = agent.get(&url).call().ok()?;
    let body = resp.body_mut().read_to_string().ok()?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    let segs = val.get(0)?.as_array()?;
    let mut joined = String::new();
    for seg in segs {
        if let Some(piece) = seg.get(0).and_then(|v| v.as_str()) {
            joined.push_str(piece);
        }
    }
    let clean = joined.trim().to_string();
    if clean.is_empty() { None } else { Some(clean) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wibu_proto::{NiriWindowInfo, NiriWorkspaceInfo};

    #[test]
    fn converts_units_and_currencies() {
        assert_eq!(parse_unit_conversion("32 c to f").unwrap().0, "89.6 °F");
        assert_eq!(parse_unit_conversion("100 usd to idr").unwrap().0, "1,620,000 IDR");
        assert_eq!(parse_unit_conversion("512 mb to gb").unwrap().0, "0.5 GB");
        assert_eq!(parse_unit_conversion("5km in m").unwrap().0, "5,000 m");
        assert!(parse_unit_conversion("hello world").is_none());
    }

    #[test]
    fn parses_hex_and_prefixes() {
        let (rgb, _, hex) = parse_hex_color_info("#45d2c4").unwrap();
        assert_eq!(rgb, (0x45, 0xd2, 0xc4));
        assert_eq!(hex, "#45D2C4");

        assert!(is_omni_list_mode("> lock"));
        assert!(is_omni_list_mode("w: firefox"));
        assert!(is_omni_list_mode("c: cargo"));
        assert!(is_omni_list_mode(":sparkle"));
        assert!(is_omni_list_mode("yt: project sekai"));
        assert!(is_omni_list_mode("tr-ja: terima kasih"));
        assert!(!is_omni_list_mode("firefox"));
    }

    #[test]
    fn builds_window_and_command_results() {
        let niri = NiriSnapshot {
            connected: true,
            focused_output: Some("eDP-1".into()),
            overview_open: false,
            workspaces: vec![NiriWorkspaceInfo {
                id: 1,
                idx: 2,
                name: None,
                output: Some("eDP-1".into()),
                is_active: true,
                is_focused: true,
            }],
            windows: vec![NiriWindowInfo {
                id: 99,
                title: Some("YouTube — Firefox".into()),
                app_id: Some("firefox".into()),
                workspace_id: Some(1),
                is_focused: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let wins = build_omni_items("w: fire", &niri, &[], None);
        assert_eq!(wins.len(), 1);
        assert_eq!(wins[0].badge, "WS 2");
        assert_eq!(wins[0].action, OmniAction::FocusWindow(99));

        let cmds = build_omni_items("> clip", &niri, &[], None);
        assert!(cmds.iter().any(|c| c.action == OmniAction::QuickCmd("clipboard")));

        let thm = build_omni_items("> theme matcha light", &niri, &[], None);
        assert_eq!(
            thm[0].action,
            OmniAction::SetTheme("matcha".into(), Some("light".into()))
        );
        let dm = build_omni_items("> dim 60", &niri, &[], None);
        assert_eq!(
            dm[0].action,
            OmniAction::SetDisplayBrightness("external".into(), 60)
        );
        let wm = build_omni_items("> warm 4000k", &niri, &[], None);
        assert_eq!(wm[0].action, OmniAction::SetDisplayWarmth(4000));
        let sc = build_omni_items("> scene chill", &niri, &[], None);
        assert_eq!(sc[0].action, OmniAction::ApplyScene("chill".into()));
        let zp = build_omni_items("zap: ripgrep", &niri, &[], None);
        assert_eq!(zp[0].action, OmniAction::ZapQuery("ripgrep".into()));
        let ap = build_omni_items("app: obsidian", &niri, &[], None);
        assert_eq!(ap[0].action, OmniAction::ZapAppQuery("obsidian".into()));
    }
}
