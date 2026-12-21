//! Multi-provider live synced lyrics engine inside `wibud`.
//!
//! Waterfall order (fastest & highest sync accuracy first):
//! 1. Local disk cache (`~/.cache/wibu-shell/lyrics/<hash>.json`)
//! 2. LRCLIB (`https://lrclib.net/api/get` & `/api/search`) — clean synced LRC + instrumental flag
//! 3. NetEase Cloud Music (`music.163.com`) — top coverage for J-Pop, Anime, Vocaloid & Indo tracks
//!
//! Plus persistent per-track timing offset nudge (`~/.local/state/wibu-shell/lyrics-offsets.json`).

use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use wibu_proto::{LyricLine, LyricsSnapshot};

fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
        .join("wibu-shell/lyrics")
}

fn offsets_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("wibu-shell/lyrics-offsets.json")
}

fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn normalize_track_key(artist: &str, title: &str) -> String {
    let clean = |s: &str| -> String {
        s.to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!("{}::{}", clean(artist), clean(title))
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Parses standard LRC synced text (`[mm:ss.xx]` or `[mm:ss.xxx]`, including multi-timestamp lines)
/// into chronologically sorted `LyricLine`s.
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw_line in raw.lines() {
        let mut rest = raw_line.trim();
        let mut stamps = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some(close_idx) = after_open.find(']') else {
                break;
            };
            let tag = &after_open[..close_idx];
            if let Some(ms) = parse_lrc_timestamp(tag) {
                stamps.push(ms);
                rest = &after_open[close_idx + 1..];
            } else {
                // Metadata tag like [ar:...] or [ti:...] -> skip line
                stamps.clear();
                break;
            }
        }
        let text = rest.trim().to_string();
        if stamps.is_empty() || text.is_empty() {
            continue;
        }
        for time_ms in stamps {
            lines.push(LyricLine {
                time_ms,
                text: text.clone(),
            });
        }
    }
    lines.sort_by_key(|l| l.time_ms);
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (m_str, s_part) = tag.split_once(':')?;
    let mins: u64 = m_str.trim().parse().ok()?;
    let (sec_str, frac_str) = match s_part.split_once('.') {
        Some((s, f)) => (s, f),
        None => (s_part, "0"),
    };
    let secs: u64 = sec_str.trim().parse().ok()?;
    let frac_trim = frac_str.trim();
    let ms: u64 = if frac_trim.is_empty() {
        0
    } else if frac_trim.len() == 1 {
        frac_trim.parse::<u64>().ok()? * 100
    } else if frac_trim.len() == 2 {
        frac_trim.parse::<u64>().ok()? * 10
    } else {
        frac_trim[..3].parse::<u64>().ok()?
    };
    Some(mins * 60_000 + secs * 1_000 + ms)
}

fn parse_plain_lines(raw: &str) -> Vec<LyricLine> {
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .enumerate()
        .map(|(i, l)| LyricLine {
            time_ms: (i as u64) * 3000,
            text: l.to_string(),
        })
        .collect()
}

fn load_offsets() -> HashMap<String, i32> {
    fs::read_to_string(offsets_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_offsets(map: &HashMap<String, i32>) {
    let p = offsets_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(map) {
        let _ = fs::write(p, json);
    }
}

pub fn nudge_offset(track_key: &str, delta_ms: i32) -> i32 {
    let mut map = load_offsets();
    let next = map
        .get(track_key)
        .copied()
        .unwrap_or(0)
        .saturating_add(delta_ms)
        .clamp(-15_000, 15_000);
    if next == 0 {
        map.remove(track_key);
    } else {
        map.insert(track_key.to_string(), next);
    }
    save_offsets(&map);
    next
}

fn curl_json(url: &str, extra_headers: &[&str]) -> Option<Value> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsSL",
        "--max-time",
        "6",
        "-H",
        "User-Agent: Wibu-Shell/0.1 (https://github.com/Luxion-AI/wibu-shell)",
    ]);
    for h in extra_headers {
        cmd.args(["-H", h]);
    }
    cmd.arg(url);
    let out = cmd.output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

fn clean_title_for_search(title: &str) -> String {
    // Strip common YouTube/Spotify decorations like "(Official Video)", "[MV]", "ft. ..."
    let mut s = title.to_string();
    for pat in [
        "(Official Video)",
        "(Official Music Video)",
        "(Official Audio)",
        "(Lyric Video)",
        "(Lyrics)",
        "[Official Video]",
        "[MV]",
        "Official Video",
    ] {
        s = s.replace(pat, "");
    }
    if let Some(idx) = s.find(" | ") {
        s.truncate(idx);
    }
    s.trim().to_string()
}

fn fetch_lrclib(artist: &str, title: &str, album: &str, duration_secs: u64) -> Option<LyricsSnapshot> {
    let clean_t = clean_title_for_search(title);
    let mut url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}",
        url_encode(artist),
        url_encode(&clean_t)
    );
    if !album.trim().is_empty() {
        url.push_str(&format!("&album_name={}", url_encode(album)));
    }
    if duration_secs > 10 {
        url.push_str(&format!("&duration={duration_secs}"));
    }

    let val = curl_json(&url, &[]).or_else(|| {
        let q = if artist.trim().is_empty() {
            clean_t.clone()
        } else {
            format!("{artist} {clean_t}")
        };
        let search_url = format!("https://lrclib.net/api/search?q={}", url_encode(&q));
        let arr = curl_json(&search_url, &[])?;
        let list = arr.as_array()?;
        // Prefer an entry with syncedLyrics, matching duration closely if known
        list.iter()
            .filter(|v| v.get("syncedLyrics").and_then(|x| x.as_str()).is_some_and(|s| !s.trim().is_empty()))
            .min_by_key(|v| {
                let d = v.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0) as i64;
                if duration_secs > 0 {
                    (d - duration_secs as i64).abs()
                } else {
                    0
                }
            })
            .or_else(|| list.first())
            .cloned()
    })?;

    if val.get("instrumental").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Some(LyricsSnapshot {
            source: "LRCLIB".into(),
            state: "instrumental".into(),
            synced: false,
            ..Default::default()
        });
    }
    if let Some(synced) = val.get("syncedLyrics").and_then(|v| v.as_str()) {
        let lines = parse_lrc(synced);
        if !lines.is_empty() {
            return Some(LyricsSnapshot {
                source: "LRCLIB".into(),
                state: "ready".into(),
                synced: true,
                lines,
                ..Default::default()
            });
        }
    }
    if let Some(plain) = val.get("plainLyrics").and_then(|v| v.as_str()) {
        let lines = parse_plain_lines(plain);
        if !lines.is_empty() {
            return Some(LyricsSnapshot {
                source: "LRCLIB".into(),
                state: "ready".into(),
                synced: false,
                lines,
                ..Default::default()
            });
        }
    }
    None
}

fn fetch_netease(artist: &str, title: &str) -> Option<LyricsSnapshot> {
    let clean_t = clean_title_for_search(title);
    let q = if artist.trim().is_empty() {
        clean_t
    } else {
        format!("{artist} {clean_t}")
    };
    let search_url = format!(
        "https://music.163.com/api/search/get/web?s={}&type=1&offset=0&limit=5",
        url_encode(&q)
    );
    let headers = ["Referer: https://music.163.com/"];
    let res = curl_json(&search_url, &headers)?;
    let song_id = res
        .pointer("/result/songs/0/id")
        .and_then(|v| v.as_u64())?;

    let lyr_url = format!(
        "https://music.163.com/api/song/lyric?id={song_id}&lv=1&kv=1&tv=-1"
    );
    let lyr = curl_json(&lyr_url, &headers)?;
    let raw_lrc = lyr.pointer("/lrc/lyric").and_then(|v| v.as_str())?;
    let lines = parse_lrc(raw_lrc);
    if !lines.is_empty() {
        return Some(LyricsSnapshot {
            source: "NetEase".into(),
            state: "ready".into(),
            synced: true,
            lines,
            ..Default::default()
        });
    }
    let plain = parse_plain_lines(raw_lrc);
    if !plain.is_empty() {
        return Some(LyricsSnapshot {
            source: "NetEase".into(),
            state: "ready".into(),
            synced: false,
            lines: plain,
            ..Default::default()
        });
    }
    None
}

pub fn fetch_lyrics_sync(
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u64,
    force: bool,
) -> LyricsSnapshot {
    let t = title.trim();
    if t.is_empty() {
        return LyricsSnapshot {
            state: "idle".into(),
            ..Default::default()
        };
    }
    let key = normalize_track_key(artist, t);
    let offset_ms = load_offsets().get(&key).copied().unwrap_or(0);
    let cache_file = cache_dir().join(format!("{}.json", fnv1a_hex(&key)));

    if !force
        && let Ok(raw) = fs::read_to_string(&cache_file)
        && let Ok(mut cached) = serde_json::from_str::<LyricsSnapshot>(&raw)
    {
        cached.offset_ms = offset_ms;
        return cached;
    }

    let found = fetch_lrclib(artist, t, album, duration_secs)
        .or_else(|| fetch_netease(artist, t));

    let mut snap = found.unwrap_or_else(|| LyricsSnapshot {
        source: String::new(),
        state: "none".into(),
        synced: false,
        lines: Vec::new(),
        ..Default::default()
    });
    snap.track_key = key;
    snap.artist = artist.trim().to_string();
    snap.title = t.to_string();
    snap.offset_ms = offset_ms;

    if snap.state == "ready" || snap.state == "instrumental" {
        let dir = cache_dir();
        let _ = fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string(&snap) {
            let _ = fs::write(&cache_file, json);
        }
    }
    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_and_multi_timestamp_lrc() {
        let lrc = "\
[ti:Test Song]
[ar:Miku]
[00:12.50]First line
[00:05.125][01:02.00]Chorus line
[00:20.0]Third line
";
        let lines = parse_lrc(lrc);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].time_ms, 5125);
        assert_eq!(lines[0].text, "Chorus line");
        assert_eq!(lines[1].time_ms, 12500);
        assert_eq!(lines[2].time_ms, 20000);
        assert_eq!(lines[3].time_ms, 62000);
        assert_eq!(lines[3].text, "Chorus line");
    }

    #[test]
    fn normalizes_track_key_and_cleans_yt_titles() {
        assert_eq!(normalize_track_key("YOASOBI", "Idol (Official Video)"), "yoasobi::idol official video");
        assert_eq!(clean_title_for_search("Idol (Official Video) | Anime"), "Idol");
    }
}
