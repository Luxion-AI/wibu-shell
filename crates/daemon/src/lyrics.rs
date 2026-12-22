//! Multi-provider live synced + word-by-word karaoke lyrics engine inside `wibud`.
//!
//! Waterfall order (fastest & highest sync accuracy first):
//! 1. Local disk cache (`~/.cache/wibu-shell/lyrics/<hash>.json`)
//! 2. Local `.lrc` files inside `~/Music` (non-recursive + 1 level deep)
//! 3. LRCLIB (`https://lrclib.net/api/get` & `/api/search`) — clean synced/enhanced LRC + instrumental flag
//! 4. NetEase Cloud Music (`music.163.com`) — YRC word-level karaoke + LRC fallback (top J-Pop/Anime/Indo)
//! 5. Kugou (`lyrics.kugou.com`) — pure-Rust base64 LRC download
//! 6. QQ Music (`c.y.qq.com`) — secondary C-Pop/J-Pop/Pop fallback
//!
//! Plus persistent per-track timing offset nudge (`~/.local/state/wibu-shell/lyrics-offsets.json`).

use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use wibu_proto::{LyricLine, LyricWord, LyricsSnapshot};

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

fn music_dir() -> PathBuf {
    std::env::var_os("XDG_MUSIC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Music")
        })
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

/// Pure-Rust base64 decoder (zero external crate bloat, used by Kugou/QQ lyrics).
pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

/// Parses inline Enhanced LRC word tags (`<mm:ss.xx>word <mm:ss.xx>word2`) into clean text
/// and chronological `LyricWord` timings.
fn parse_enhanced_words(raw_text: &str) -> (String, Vec<LyricWord>) {
    if !raw_text.contains('<') {
        return (raw_text.trim().to_string(), Vec::new());
    }
    let mut pairs: Vec<(u64, String)> = Vec::new();
    let mut rest = raw_text;
    let mut plain = String::new();

    while let Some(open) = rest.find('<') {
        let before = &rest[..open];
        if !before.is_empty() {
            if let Some(last) = pairs.last_mut() {
                last.1.push_str(before);
            }
            plain.push_str(before);
        }
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('>') else {
            plain.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let tag = &after_open[..close];
        if let Some(ms) = parse_lrc_timestamp(tag) {
            pairs.push((ms, String::new()));
            rest = &after_open[close + 1..];
        } else {
            // Not a timestamp tag — preserve verbatim
            let lit = &rest[open..open + 1 + close + 1];
            if let Some(last) = pairs.last_mut() {
                last.1.push_str(lit);
            }
            plain.push_str(lit);
            rest = &after_open[close + 1..];
        }
    }
    if !rest.is_empty() {
        if let Some(last) = pairs.last_mut() {
            last.1.push_str(rest);
        }
        plain.push_str(rest);
    }

    let mut words = Vec::new();
    for i in 0..pairs.len() {
        let (start_ms, ref txt) = pairs[i];
        if txt.is_empty() {
            continue;
        }
        let end_ms = pairs
            .get(i + 1)
            .map(|(n_ms, _)| (*n_ms).max(start_ms + 80))
            .unwrap_or(start_ms + 650);
        words.push(LyricWord {
            start_ms,
            end_ms,
            text: txt.clone(),
        });
    }
    (plain.trim().to_string(), words)
}

/// Parses standard & Enhanced LRC synced text (`[mm:ss.xx]` or `[mm:ss.xxx]`, including
/// multi-timestamp lines and `<mm:ss.xx>` word-level tags) into chronologically sorted `LyricLine`s.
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
                stamps.clear();
                break;
            }
        }
        let (text, words) = parse_enhanced_words(rest);
        if stamps.is_empty() || text.is_empty() {
            continue;
        }
        for time_ms in stamps {
            lines.push(LyricLine {
                time_ms,
                text: text.clone(),
                words: words.clone(),
            });
        }
    }
    lines.sort_by_key(|l| l.time_ms);
    lines
}

/// Parses NetEase YRC word-level karaoke format:
/// `[line_start_ms,line_dur_ms](word_start_ms,word_dur_ms,0)Word `
pub fn parse_netease_yrc(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw_line in raw.lines() {
        let s = raw_line.trim();
        if !s.starts_with('[') {
            continue;
        }
        let Some(close) = s.find(']') else { continue };
        let header = &s[1..close];
        let Some((st_s, _dur_s)) = header.split_once(',') else {
            continue;
        };
        let Ok(line_start) = st_s.trim().parse::<u64>() else {
            continue;
        };
        let mut rest = &s[close + 1..];
        let mut words = Vec::new();
        let mut full_text = String::new();

        while let Some(open) = rest.find('(') {
            let after_open = &rest[open + 1..];
            let Some(c_idx) = after_open.find(')') else {
                break;
            };
            let meta = &after_open[..c_idx];
            let after_close = &after_open[c_idx + 1..];
            let next_open = after_close.find('(').unwrap_or(after_close.len());
            let word_txt = &after_close[..next_open];
            rest = &after_close[next_open..];

            let mut parts = meta.split(',');
            let w_start = parts.next().and_then(|v| v.trim().parse::<u64>().ok());
            let w_dur = parts.next().and_then(|v| v.trim().parse::<u64>().ok());
            if let (Some(ws), Some(wd)) = (w_start, w_dur)
                && !word_txt.is_empty()
            {
                full_text.push_str(word_txt);
                words.push(LyricWord {
                    start_ms: ws,
                    end_ms: ws.saturating_add(wd.max(60)),
                    text: word_txt.to_string(),
                });
            }
        }
        let cleaned = full_text.trim().to_string();
        if !cleaned.is_empty() {
            lines.push(LyricLine {
                time_ms: line_start,
                text: cleaned,
                words,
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
            words: Vec::new(),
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
    if cfg!(test) {
        return;
    }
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

fn norm_simple(s: &str) -> String {
    s.to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn scan_lrc_dir(dir: &Path, title_norm: &str, depth: u8) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("lrc"))
        {
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .map(norm_simple)
                .unwrap_or_default();
            if !stem.is_empty() && (stem.contains(title_norm) || title_norm.contains(&stem)) {
                return Some(p);
            }
        } else if p.is_dir() && depth > 0
            && let Some(found) = scan_lrc_dir(&p, title_norm, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

fn fetch_local_lrc(title: &str) -> Option<LyricsSnapshot> {
    let tn = norm_simple(&clean_title_for_search(title));
    if tn.len() < 3 {
        return None;
    }
    let path = scan_lrc_dir(&music_dir(), &tn, 1)?;
    let raw = fs::read_to_string(path).ok()?;
    let lines = parse_lrc(&raw);
    if !lines.is_empty() {
        return Some(LyricsSnapshot {
            source: "Local LRC".into(),
            state: "ready".into(),
            synced: true,
            lines,
            ..Default::default()
        });
    }
    None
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
        list.iter()
            .filter(|v| {
                v.get("syncedLyrics")
                    .and_then(|x| x.as_str())
                    .is_some_and(|s| !s.trim().is_empty())
            })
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
    let song_id = res.pointer("/result/songs/0/id").and_then(|v| v.as_u64())?;

    // Request yv=1 (word-timed YRC karaoke!) + lv=1 (standard LRC)
    let lyr_url = format!(
        "https://music.163.com/api/song/lyric?id={song_id}&lv=1&kv=1&yv=1&tv=-1"
    );
    let lyr = curl_json(&lyr_url, &headers)?;
    if let Some(raw_yrc) = lyr.pointer("/yrc/lyric").and_then(|v| v.as_str()) {
        let yrc_lines = parse_netease_yrc(raw_yrc);
        if !yrc_lines.is_empty() {
            return Some(LyricsSnapshot {
                source: "NetEase YRC".into(),
                state: "ready".into(),
                synced: true,
                lines: yrc_lines,
                ..Default::default()
            });
        }
    }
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

fn fetch_kugou(artist: &str, title: &str) -> Option<LyricsSnapshot> {
    let clean_t = clean_title_for_search(title);
    let q = if artist.trim().is_empty() {
        clean_t
    } else {
        format!("{artist} - {clean_t}")
    };
    let search_url = format!(
        "https://lyrics.kugou.com/search?ver=1&man=yes&client=pc&keyword={}",
        url_encode(&q)
    );
    let res = curl_json(&search_url, &[])?;
    let cand = res.pointer("/candidates/0")?;
    let id = cand.get("id").and_then(|v| v.as_str())?;
    let key = cand.get("accesskey").and_then(|v| v.as_str())?;
    let dl_url = format!(
        "https://lyrics.kugou.com/download?ver=1&client=pc&id={}&accesskey={}&fmt=lrc&charset=utf8",
        url_encode(id),
        url_encode(key)
    );
    let dl = curl_json(&dl_url, &[])?;
    let b64 = dl.get("content").and_then(|v| v.as_str())?;
    let decoded = decode_base64(b64)?;
    let raw = String::from_utf8(decoded).ok()?;
    let lines = parse_lrc(&raw);
    if !lines.is_empty() {
        return Some(LyricsSnapshot {
            source: "Kugou".into(),
            state: "ready".into(),
            synced: true,
            lines,
            ..Default::default()
        });
    }
    None
}

fn fetch_qq_music(artist: &str, title: &str) -> Option<LyricsSnapshot> {
    let clean_t = clean_title_for_search(title);
    let q = if artist.trim().is_empty() {
        clean_t
    } else {
        format!("{artist} {clean_t}")
    };
    let search_url = format!(
        "https://c.y.qq.com/soso/fcgi-bin/client_search_cp?w={}&format=json&n=3",
        url_encode(&q)
    );
    let headers = ["Referer: https://y.qq.com/"];
    let res = curl_json(&search_url, &headers)?;
    let mid = res
        .pointer("/data/song/list/0/songmid")
        .and_then(|v| v.as_str())?;
    let lyr_url = format!(
        "https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid={}&format=json&nobase64=1",
        url_encode(mid)
    );
    let lyr = curl_json(&lyr_url, &headers)?;
    let raw = lyr.get("lyric").and_then(|v| v.as_str())?;
    let lines = parse_lrc(raw);
    if !lines.is_empty() {
        return Some(LyricsSnapshot {
            source: "QQ Music".into(),
            state: "ready".into(),
            synced: true,
            lines,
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

    let found = fetch_local_lrc(t)
        .or_else(|| fetch_lrclib(artist, t, album, duration_secs))
        .or_else(|| fetch_netease(artist, t))
        .or_else(|| fetch_kugou(artist, t))
        .or_else(|| fetch_qq_music(artist, t));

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
    fn parses_enhanced_lrc_and_netease_yrc_word_timings() {
        let enhanced = "[00:10.00]<00:10.00>Hello <00:10.45>Sekai <00:11.10>World";
        let el = parse_lrc(enhanced);
        assert_eq!(el.len(), 1);
        assert_eq!(el[0].text, "Hello Sekai World");
        assert_eq!(el[0].words.len(), 3);
        assert_eq!(el[0].words[0].start_ms, 10_000);
        assert_eq!(el[0].words[0].end_ms, 10_450);
        assert_eq!(el[0].words[1].text, "Sekai ");

        let yrc = "[12000,2500](12000,400,0)Kimi (12400,600,0)no (13000,900,0)na";
        let yl = parse_netease_yrc(yrc);
        assert_eq!(yl.len(), 1);
        assert_eq!(yl[0].time_ms, 12_000);
        assert_eq!(yl[0].text, "Kimi no na");
        assert_eq!(yl[0].words.len(), 3);
        assert_eq!(yl[0].words[1].start_ms, 12_400);
        assert_eq!(yl[0].words[1].end_ms, 13_000);
    }

    #[test]
    fn decodes_base64_and_normalizes_titles() {
        let dec = decode_base64("WzAwOjAxLjAwXUhlbGxv").expect("base64");
        assert_eq!(String::from_utf8(dec).unwrap(), "[00:01.00]Hello");
        assert_eq!(
            normalize_track_key("YOASOBI", "Idol (Official Video)"),
            "yoasobi::idol official video"
        );
        assert_eq!(clean_title_for_search("Idol (Official Video) | Anime"), "Idol");
    }
}
