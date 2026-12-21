//! Wallhaven.cc online wallpaper browser & downloader inside `wibud`.
//!
//! - SFW only (`purity=100`), no API key required
//! - Caches 320px PNG thumbnails in `~/.cache/wibu-shell/wallhaven-thumbs/` (parallel curl+ffmpeg)
//! - Downloads full-resolution wallpapers straight into `~/Pictures/Wallpapers/wallhaven-<id>.<ext>`

use anyhow::{Result, anyhow};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use wibu_proto::{WallhavenItem, WallhavenSearchResult};

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn wallpapers_dir() -> PathBuf {
    home_dir().join("Pictures/Wallpapers")
}

fn thumb_cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".cache"))
        .join("wibu-shell/wallhaven-thumbs")
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn existing_wallhaven_ids() -> HashSet<String> {
    let mut ids = HashSet::new();
    if let Ok(rd) = fs::read_dir(wallpapers_dir()) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if let Some(rest) = name.strip_prefix("wallhaven-")
                && let Some((id, _)) = rest.split_once('.')
            {
                ids.insert(id.to_string());
            }
        }
    }
    ids
}

fn fetch_thumb_png(id: &str, thumb_url: &str) -> Option<String> {
    let dir = thumb_cache_dir();
    let _ = fs::create_dir_all(&dir);
    let dest = dir.join(format!("{id}.png"));
    if dest.is_file() && dest.metadata().map(|m| m.len() > 256).unwrap_or(false) {
        return Some(dest.to_string_lossy().to_string());
    }
    let tmp_img = dir.join(format!("{id}.tmpimg"));
    let dl = Command::new("curl")
        .args(["-fsSL", "--max-time", "8", "-o"])
        .arg(&tmp_img)
        .arg(thumb_url)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !dl || !tmp_img.is_file() {
        let _ = fs::remove_file(&tmp_img);
        return None;
    }
    let ok = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(&tmp_img)
        .args(["-vf", "scale=320:-1:force_original_aspect_ratio=decrease", "-frames:v", "1"])
        .arg(&dest)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = fs::remove_file(&tmp_img);
    if ok && dest.is_file() {
        Some(dest.to_string_lossy().to_string())
    } else {
        None
    }
}

pub fn build_search_url(query: &str, sort: &str, category: &str, page: u32) -> String {
    let sorting = match sort {
        "hot" => "hot",
        "random" => "random",
        "date_added" => "date_added",
        "relevance" => "relevance",
        _ => "toplist",
    };
    let cats = match category {
        "anime" => "010",
        "general" => "100",
        "people" => "001",
        _ => "110", // General + Anime (clean desktop default)
    };
    let mut url = format!(
        "https://wallhaven.cc/api/v1/search?purity=100&categories={cats}&sorting={sorting}&ratios=landscape&atleast=1920x1080&page={}",
        page.max(1)
    );
    if sorting == "toplist" {
        url.push_str("&topRange=1M");
    }
    let q = query.trim();
    if !q.is_empty() {
        url.push_str(&format!("&q={}", url_encode(q)));
    }
    url
}

pub fn search_sync(query: &str, sort: &str, category: &str, page: u32) -> WallhavenSearchResult {
    let url = build_search_url(query, sort, category, page);
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "10",
            "-H",
            "User-Agent: Wibu-Shell/0.1",
            &url,
        ])
        .output();

    let Ok(out) = out else {
        return WallhavenSearchResult {
            query: query.into(),
            sort: sort.into(),
            category: category.into(),
            page: page.max(1),
            error: "curl tidak ditemukan".into(),
            ..Default::default()
        };
    };
    if !out.status.success() || out.stdout.is_empty() {
        return WallhavenSearchResult {
            query: query.into(),
            sort: sort.into(),
            category: category.into(),
            page: page.max(1),
            error: "Gagal menghubungi wallhaven.cc (offline / rate-limit)".into(),
            ..Default::default()
        };
    }
    let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) else {
        return WallhavenSearchResult {
            query: query.into(),
            sort: sort.into(),
            category: category.into(),
            page: page.max(1),
            error: "Respon Wallhaven tidak valid".into(),
            ..Default::default()
        };
    };

    let have = existing_wallhaven_ids();
    let cur_page = val
        .pointer("/meta/current_page")
        .and_then(|v| v.as_u64())
        .unwrap_or(page.max(1) as u64) as u32;
    let last_page = val
        .pointer("/meta/last_page")
        .and_then(|v| v.as_u64())
        .unwrap_or(1) as u32;
    let total = val
        .pointer("/meta/total")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;

    let mut raw_items: Vec<WallhavenItem> = Vec::new();
    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        for ent in arr.iter().take(12) {
            let id = ent.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let full_url = ent.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let thumb_url = ent
                .pointer("/thumbs/small")
                .or_else(|| ent.pointer("/thumbs/large"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if id.is_empty() || full_url.is_empty() {
                continue;
            }
            let resolution = ent
                .get("resolution")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let cat = ent
                .get("category")
                .and_then(|v| v.as_str())
                .unwrap_or("general")
                .to_string();
            raw_items.push(WallhavenItem {
                downloaded: have.contains(&id),
                id,
                url: full_url,
                thumb_url,
                thumb_path: None,
                resolution,
                category: cat,
            });
        }
    }

    // Download thumbnails in parallel using scoped std threads (fast ~0.6s for 12 thumbs!)
    std::thread::scope(|s| {
        let handles: Vec<_> = raw_items
            .iter()
            .map(|it| {
                let id = it.id.clone();
                let tu = it.thumb_url.clone();
                s.spawn(move || fetch_thumb_png(&id, &tu))
            })
            .collect();
        for (item, h) in raw_items.iter_mut().zip(handles) {
            item.thumb_path = h.join().ok().flatten();
        }
    });

    WallhavenSearchResult {
        query: query.into(),
        sort: sort.into(),
        category: category.into(),
        page: cur_page,
        last_page,
        total,
        items: raw_items,
        error: String::new(),
    }
}

pub fn download_sync(id: &str, url: &str) -> Result<String> {
    let clean_id: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if clean_id.is_empty() {
        return Err(anyhow!("invalid wallhaven id"));
    }
    let ext = url
        .rsplit('.')
        .next()
        .filter(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp"))
        .unwrap_or("jpg");
    let dir = wallpapers_dir();
    fs::create_dir_all(&dir)?;
    let dest = dir.join(format!("wallhaven-{clean_id}.{ext}"));
    if !dest.is_file() {
        let tmp = dest.with_extension("part");
        let st = Command::new("curl")
            .args(["-fsSL", "--max-time", "30", "-o"])
            .arg(&tmp)
            .arg(url)
            .status()?;
        if !st.success() || !tmp.is_file() {
            let _ = fs::remove_file(&tmp);
            return Err(anyhow!("gagal mengunduh wallpaper dari Wallhaven"));
        }
        fs::rename(&tmp, &dest)?;
    }
    Ok(dest.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_clean_sfw_wallhaven_urls() {
        let u = build_search_url("hatsune miku", "toplist", "anime", 2);
        assert!(u.contains("purity=100"));
        assert!(u.contains("categories=010"));
        assert!(u.contains("sorting=toplist"));
        assert!(u.contains("topRange=1M"));
        assert!(u.contains("page=2"));
        assert!(u.contains("q=hatsune+miku"));
    }
}
