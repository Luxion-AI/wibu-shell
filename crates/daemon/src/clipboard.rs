//! Clipboard history backend (`cliphist` + `wl-paste` supervisor), persistent Pinned Favorites
//! (including PNG media pins), thumbnail caching, and Quick Scratchpad storage.

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::sleep;
use wibu_proto::{ClipboardItem, ClipboardSnapshot};

const MAX_HISTORY_ITEMS: usize = 80;
const MAX_IMAGE_THUMBS: usize = 24;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PinnedClip {
    hash: String,
    preview: String,
    is_image: bool,
    text: Option<String>,
    media_path: Option<String>,
    created_at: u64,
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share"))
        .join("wibu-shell")
}

fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".cache"))
        .join("wibu-shell/clip-thumbs")
}

fn pins_file() -> PathBuf {
    data_dir().join("pinned-clips.json")
}

fn pinned_media_dir() -> PathBuf {
    data_dir().join("pinned-media")
}

fn scratchpad_file() -> PathBuf {
    data_dir().join("scratchpad.txt")
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn detect_wayland_display() -> Option<String> {
    if let Ok(d) = std::env::var("WAYLAND_DISPLAY")
        && !d.trim().is_empty()
    {
        return Some(d);
    }
    let rt = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let rd = std::fs::read_dir(rt).ok()?;
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with("wayland-") && !name.ends_with(".lock") {
            return Some(name);
        }
    }
    None
}

fn is_wl_paste_watcher_running(mime_kind: &str) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for ent in entries.flatten() {
        let name = ent.file_name();
        if !name.as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        let Ok(comm) = std::fs::read_to_string(ent.path().join("comm")) else {
            continue;
        };
        if comm.trim() != "wl-paste" {
            continue;
        }
        if let Ok(raw) = std::fs::read(ent.path().join("cmdline")) {
            let cmd = String::from_utf8_lossy(&raw);
            if cmd.contains("cliphist") && cmd.contains("store") && cmd.contains(mime_kind) {
                return true;
            }
        }
    }
    false
}

/// Supervises `wl-paste --type text --watch cliphist store` and `--type image` so clipboard
/// history is always recorded automatically without requiring separate autostart commands.
pub async fn run_watcher_supervisor() {
    let mut text_child: Option<std::process::Child> = None;
    let mut img_child: Option<std::process::Child> = None;

    loop {
        if let Some(ch) = text_child.as_mut()
            && matches!(ch.try_wait(), Ok(Some(_)) | Err(_))
        {
            text_child = None;
        }
        if let Some(ch) = img_child.as_mut()
            && matches!(ch.try_wait(), Ok(Some(_)) | Err(_))
        {
            img_child = None;
        }

        if let Some(wl) = detect_wayland_display() {
            if text_child.is_none() && !is_wl_paste_watcher_running("text") {
                text_child = Command::new("wl-paste")
                    .env("WAYLAND_DISPLAY", &wl)
                    .args(["--type", "text", "--watch", "cliphist", "store"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok();
            }
            if img_child.is_none() && !is_wl_paste_watcher_running("image") {
                img_child = Command::new("wl-paste")
                    .env("WAYLAND_DISPLAY", &wl)
                    .args(["--type", "image", "--watch", "cliphist", "store"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok();
            }
        }

        sleep(Duration::from_secs(5)).await;
    }
}

pub fn classify_clip(preview: &str, is_image: bool) -> &'static str {
    if is_image {
        return "image";
    }
    let t = preview.trim();
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("www.") {
        return "url";
    }
    if let Some(hex) = t.strip_prefix('#')
        && (hex.len() == 6 || hex.len() == 3)
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return "color";
    }
    let lower = t.to_ascii_lowercase();
    let code_prefixes = [
        "wibu-ctl ",
        "git ",
        "sudo ",
        "cargo ",
        "systemctl ",
        "curl ",
        "ssh ",
        "pacman ",
        "zap ",
        "paru ",
        "yay ",
        "docker ",
        "npm ",
        "pnpm ",
        "python ",
        "#!/",
    ];
    if code_prefixes.iter().any(|p| lower.starts_with(p))
        || (t.contains('{') && t.contains('}'))
        || t.contains("=>")
        || t.contains("fn ")
        || t.contains("const ")
        || t.contains("import ")
    {
        return "code";
    }
    "text"
}

fn load_pins() -> Vec<PinnedClip> {
    let Ok(raw) = std::fs::read_to_string(pins_file()) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_pins(pins: &[PinnedClip]) -> Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let path = pins_file();
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(pins)?)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

pub fn load_scratchpad() -> String {
    std::fs::read_to_string(scratchpad_file()).unwrap_or_default()
}

pub fn save_scratchpad(text: &str) -> Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let path = scratchpad_file();
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

fn decode_cliphist_bytes(id: &str) -> Result<Vec<u8>> {
    let out = Command::new("cliphist")
        .args(["decode", id])
        .output()
        .map_err(|e| anyhow!("cliphist decode failed: {e}"))?;
    if !out.status.success() {
        return Err(anyhow!("cliphist decode returned error for id {id}"));
    }
    Ok(out.stdout)
}

fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

fn ensure_png_thumb(id: &str) -> Option<String> {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let safe_id: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if safe_id.is_empty() {
        return None;
    }
    let path = dir.join(format!("clip_{safe_id}.png"));
    if path.is_file() && path.metadata().map(|m| m.len() > 64).unwrap_or(false) {
        return Some(path.to_string_lossy().to_string());
    }
    let bytes = decode_cliphist_bytes(id).ok()?;
    let mime = detect_image_mime(&bytes)?;
    if mime == "image/png" {
        if std::fs::write(&path, &bytes).is_ok() {
            return Some(path.to_string_lossy().to_string());
        }
        return None;
    }
    // Convert JPEG/WebP/BMP clipboard images to PNG once via ffmpeg so iced image::Handle always loads cleanly.
    let raw_tmp = dir.join(format!("clip_{safe_id}.raw"));
    std::fs::write(&raw_tmp, &bytes).ok()?;
    let ok = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(&raw_tmp)
        .args(["-frames:v", "1"])
        .arg(&path)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::fs::remove_file(&raw_tmp);
    if ok && path.is_file() {
        Some(path.to_string_lossy().to_string())
    } else {
        None
    }
}

pub fn parse_cliphist_lines(raw: &str) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let Some((id, rest)) = line.split_once('\t') else {
            continue;
        };
        let id = id.trim();
        let rest = rest.trim();
        if id.is_empty() || rest.is_empty() {
            continue;
        }
        let is_image = rest.starts_with("[[ binary data");
        let preview = if is_image {
            rest.trim_start_matches("[[")
                .trim_end_matches("]]")
                .trim()
                .to_string()
        } else {
            rest.to_string()
        };
        out.push((id.to_string(), preview, is_image));
    }
    out
}

pub fn gather_clipboard_snapshot() -> ClipboardSnapshot {
    let pins = load_pins();
    let mut items: Vec<ClipboardItem> = Vec::new();
    let mut pinned_previews: HashSet<String> = HashSet::new();

    for p in &pins {
        pinned_previews.insert(p.preview.clone());
        let thumb_path = p
            .media_path
            .as_ref()
            .filter(|mp| Path::new(mp).is_file())
            .cloned();
        items.push(ClipboardItem {
            id: format!("pin:{}", p.hash),
            preview: p.preview.clone(),
            is_image: p.is_image,
            pinned: true,
            kind: classify_clip(&p.preview, p.is_image).to_string(),
            thumb_path,
        });
    }

    let mut thumbs_loaded = 0usize;
    if let Ok(out) = Command::new("cliphist").arg("list").output()
        && out.status.success()
    {
        let raw = String::from_utf8_lossy(&out.stdout);
        for (id, preview, is_image) in parse_cliphist_lines(&raw).into_iter().take(MAX_HISTORY_ITEMS)
        {
            if !is_image && pinned_previews.contains(&preview) {
                // Keep history entry accessible too, or avoid visual duplicate right below pinned
                continue;
            }
            let thumb_path = if is_image && thumbs_loaded < MAX_IMAGE_THUMBS {
                thumbs_loaded += 1;
                ensure_png_thumb(&id)
            } else {
                None
            };
            let kind = classify_clip(&preview, is_image).to_string();
            items.push(ClipboardItem {
                id,
                preview,
                is_image,
                pinned: false,
                kind,
                thumb_path,
            });
        }
    }

    let watcher_active =
        is_wl_paste_watcher_running("text") || is_wl_paste_watcher_running("image");
    ClipboardSnapshot {
        items,
        watcher_active,
        scratchpad: load_scratchpad(),
    }
}

pub fn toggle_pin(id: &str) -> Result<ClipboardSnapshot> {
    let mut pins = load_pins();
    if let Some(hash) = id.strip_prefix("pin:") {
        if let Some(pos) = pins.iter().position(|p| p.hash == hash) {
            let removed = pins.remove(pos);
            if let Some(mp) = removed.media_path {
                let _ = std::fs::remove_file(mp);
            }
            save_pins(&pins)?;
        }
        return Ok(gather_clipboard_snapshot());
    }

    let bytes = decode_cliphist_bytes(id)?;
    let hash = fnv1a_hex(&bytes);
    if let Some(pos) = pins.iter().position(|p| p.hash == hash) {
        let removed = pins.remove(pos);
        if let Some(mp) = removed.media_path {
            let _ = std::fs::remove_file(mp);
        }
        save_pins(&pins)?;
        return Ok(gather_clipboard_snapshot());
    }

    let is_image = detect_image_mime(&bytes).is_some();
    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let (preview, text, media_path) = if is_image {
        let mdir = pinned_media_dir();
        std::fs::create_dir_all(&mdir)?;
        let dest = mdir.join(format!("{hash}.png"));
        if detect_image_mime(&bytes) == Some("image/png") {
            std::fs::write(&dest, &bytes)?;
        } else {
            let raw_tmp = mdir.join(format!("{hash}.raw"));
            std::fs::write(&raw_tmp, &bytes)?;
            let _ = Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(&raw_tmp)
                .args(["-frames:v", "1"])
                .arg(&dest)
                .status();
            let _ = std::fs::remove_file(&raw_tmp);
        }
        let kb = (bytes.len() / 1024).max(1);
        (
            format!("Pinned image ({kb} KiB)"),
            None,
            Some(dest.to_string_lossy().to_string()),
        )
    } else {
        let full = String::from_utf8_lossy(&bytes).to_string();
        let single_line = full
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let preview: String = single_line.chars().take(120).collect();
        (preview, Some(full), None)
    };

    pins.insert(
        0,
        PinnedClip {
            hash,
            preview,
            is_image,
            text,
            media_path,
            created_at,
        },
    );
    save_pins(&pins)?;
    Ok(gather_clipboard_snapshot())
}

fn pipe_to_wl_copy(bytes: &[u8], mime: Option<&str>) -> Result<()> {
    let mut cmd = Command::new("wl-copy");
    if let Some(wl) = detect_wayland_display() {
        cmd.env("WAYLAND_DISPLAY", wl);
    }
    if let Some(m) = mime {
        cmd.args(["--type", m]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow!("wl-copy spawn failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(bytes)?;
    }
    let _ = child.wait();
    Ok(())
}

pub fn copy_item(id: &str) -> Result<String> {
    if let Some(hash) = id.strip_prefix("pin:") {
        let pins = load_pins();
        let pin = pins
            .into_iter()
            .find(|p| p.hash == hash)
            .ok_or_else(|| anyhow!("pinned clip not found"))?;
        if pin.is_image {
            let mp = pin
                .media_path
                .ok_or_else(|| anyhow!("pinned image path missing"))?;
            let bytes = std::fs::read(&mp)?;
            pipe_to_wl_copy(&bytes, Some("image/png"))?;
            return Ok("copied pinned image".into());
        }
        let text = pin.text.unwrap_or(pin.preview);
        pipe_to_wl_copy(text.as_bytes(), None)?;
        return Ok("copied pinned text".into());
    }

    let bytes = decode_cliphist_bytes(id)?;
    let mime = detect_image_mime(&bytes);
    pipe_to_wl_copy(&bytes, mime)?;
    Ok(if mime.is_some() {
        "copied image".into()
    } else {
        "copied text".into()
    })
}

pub fn delete_item(id: &str) -> Result<ClipboardSnapshot> {
    if let Some(hash) = id.strip_prefix("pin:") {
        let mut pins = load_pins();
        if let Some(pos) = pins.iter().position(|p| p.hash == hash) {
            let removed = pins.remove(pos);
            if let Some(mp) = removed.media_path {
                let _ = std::fs::remove_file(mp);
            }
            save_pins(&pins)?;
        }
        return Ok(gather_clipboard_snapshot());
    }

    // `cliphist delete` reads `"<id>\t..."` from stdin; pass `"<id>\t"`
    if let Ok(mut ch) = Command::new("cliphist")
        .arg("delete")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = ch.stdin.take() {
            let _ = writeln!(stdin, "{id}\t");
        }
        let _ = ch.wait();
    }
    let safe_id: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if !safe_id.is_empty() {
        let _ = std::fs::remove_file(cache_dir().join(format!("clip_{safe_id}.png")));
    }
    Ok(gather_clipboard_snapshot())
}

pub fn clear_unpinned() -> Result<ClipboardSnapshot> {
    let _ = Command::new("cliphist").arg("wipe").status();
    if let Ok(rd) = std::fs::read_dir(cache_dir()) {
        for ent in rd.flatten() {
            let _ = std::fs::remove_file(ent.path());
        }
    }
    Ok(gather_clipboard_snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_text_url_color_code_and_image() {
        assert_eq!(classify_clip("binary data 10 KiB png", true), "image");
        assert_eq!(classify_clip("https://github.com/Luxion-AI/wibu-shell", false), "url");
        assert_eq!(classify_clip("#45d2c4", false), "color");
        assert_eq!(classify_clip("#fff", false), "color");
        assert_eq!(classify_clip("cargo test --workspace", false), "code");
        assert_eq!(classify_clip("fn main() { println!(\"hi\"); }", false), "code");
        assert_eq!(classify_clip("Catatan rapat besok pagi jam 9", false), "text");
    }

    #[test]
    fn parses_cliphist_lines_cleanly() {
        let sample = "287\t[[ binary data 10 KiB png 103x166 ]]\n286\twibu-ctl screenshot\n";
        let parsed = parse_cliphist_lines(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, "287");
        assert!(parsed[0].2);
        assert_eq!(parsed[0].1, "binary data 10 KiB png 103x166");
        assert_eq!(parsed[1].0, "286");
        assert!(!parsed[1].2);
        assert_eq!(parsed[1].1, "wibu-ctl screenshot");
    }
}
