//! EasyEffects 8.3.3 (Qt6/KConfig) + PipeWire (`pactl`/`wpctl`/`pw-metadata`) audiophile backend.

use anyhow::{Context, Result, anyhow};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use wibu_proto::{
    AudioDevice, AudioSnapshot, AudioStream, AutoEqConfig, AutoEqRule, EasyEffectsState, EqBand,
};

pub const LIVE_EQ_PRESET: &str = "Wibu Live EQ";
pub const DEFAULT_FREQS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

#[derive(Debug, Default)]
pub struct AudioStore {
    /// Remembers the last non-"Wibu Live EQ" preset so live EQ tweaks preserve active convolver/spatial/limiter chains.
    pub base_preset: String,
    /// Remembers the most recently loaded preset name (fallback if EasyEffects isn't reachable via CLI).
    pub last_loaded_preset: String,
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn ee_presets_dir() -> PathBuf {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share"));
    data.join("easyeffects/output")
}

fn ee_db_dir() -> PathBuf {
    let cfg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"));
    cfg.join("easyeffects/db")
}

fn run_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn is_proc_running(target: &str) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for ent in entries.flatten() {
        let name = ent.file_name();
        if !name.as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        if let Ok(comm) = std::fs::read_to_string(ent.path().join("comm"))
            && comm.trim() == target
        {
            return true;
        }
    }
    false
}

/// Parses EasyEffects 8 `easyeffectsrc` KConfig INI for active preset, most-used presets, and active plugin chain.
pub fn parse_easyeffectsrc(raw: &str) -> (String, Vec<String>, Vec<String>) {
    let mut section = String::new();
    let mut active = String::new();
    let mut most_used: Vec<String> = Vec::new();
    let mut plugins: Vec<String> = Vec::new();

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            section = t[1..t.len() - 1].to_string();
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match (section.as_str(), key) {
            ("Presets", "lastLoadedOutputPreset") => active = val.to_string(),
            ("StreamOutputs", "mostUsedPresets") => {
                most_used = val
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && *s != LIVE_EQ_PRESET)
                    .map(str::to_string)
                    .collect();
            }
            ("StreamOutputs", "plugins") => {
                plugins = val
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            _ => {}
        }
    }

    (active, most_used, plugins)
}

/// Parses EasyEffects 8 `equalizerrc` KConfig INI into `(input_gain_db, 10 bands)`.
pub fn parse_equalizerrc(raw: &str) -> (f32, Vec<EqBand>) {
    let mut section = String::new();
    let mut input_gain = 0.0_f32;
    let mut num_bands: usize = 10;
    let mut freqs: BTreeMap<usize, f32> = BTreeMap::new();
    let mut gains: BTreeMap<usize, f32> = BTreeMap::new();
    let mut qs: BTreeMap<usize, f32> = BTreeMap::new();

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if t.starts_with('[') {
            section = t.to_string();
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if section == "[soe][Equalizer#0]" {
            if key == "numBands"
                && let Ok(n) = val.parse::<usize>()
            {
                num_bands = n.clamp(1, 32);
            } else if key == "inputGain"
                && let Ok(g) = val.parse::<f32>()
            {
                input_gain = g.clamp(-12.0, 12.0);
            }
        } else if section == "[soe][Equalizer#0#left]"
            && let Some(rest) = key.strip_prefix("band")
        {
            if let Some(idx_str) = rest.strip_suffix("Frequency") {
                if let (Ok(idx), Ok(f)) = (idx_str.parse::<usize>(), val.parse::<f32>()) {
                    freqs.insert(idx, f);
                }
            } else if let Some(idx_str) = rest.strip_suffix("Gain") {
                if let (Ok(idx), Ok(g)) = (idx_str.parse::<usize>(), val.parse::<f32>()) {
                    gains.insert(idx, g.clamp(-12.0, 12.0));
                }
            } else if let Some(idx_str) = rest.strip_suffix('Q')
                && let (Ok(idx), Ok(q)) = (idx_str.parse::<usize>(), val.parse::<f32>())
            {
                qs.insert(idx, q);
            }
        }
    }

    let count = num_bands.min(10);
    let mut bands = Vec::with_capacity(10);
    for (i, &def_f) in DEFAULT_FREQS.iter().enumerate() {
        let freq = if i < count {
            freqs.get(&i).copied().unwrap_or(def_f)
        } else {
            def_f
        };
        let gain = if i < count {
            gains.get(&i).copied().unwrap_or(0.0)
        } else {
            0.0
        };
        let q = qs.get(&i).copied().unwrap_or(1.414);
        bands.push(EqBand { freq, gain, q });
    }
    (input_gain, bands)
}

/// Builds a non-destructive EasyEffects 8 JSON preset that preserves all non-EQ DSP plugins
/// from `base` (e.g. `convolver#0`, `limiter#0`, `bass_enhancer#0`) while injecting the 10-band EQ.
pub fn build_live_eq_json(base: Option<&Value>, input_gain: f32, bands: &[EqBand]) -> Value {
    let mut root = base.cloned().unwrap_or_else(|| json!({ "output": {} }));
    if !root.is_object() {
        root = json!({ "output": {} });
    }
    let root_obj = root.as_object_mut().expect("root object");
    let out_val = root_obj
        .entry("output")
        .or_insert_with(|| Value::Object(Map::new()));
    if !out_val.is_object() {
        *out_val = Value::Object(Map::new());
    }
    let out = out_val.as_object_mut().expect("output object");

    // Remove legacy unindexed "equalizer" key if present so EasyEffects 8 uses equalizer#0 cleanly.
    out.remove("equalizer");

    // Ensure plugins_order exists and includes "equalizer#0".
    let mut order: Vec<String> = out
        .get("plugins_order")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .map(|s| {
                    if s == "equalizer" {
                        "equalizer#0".to_string()
                    } else {
                        s.to_string()
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    if !order.iter().any(|p| p == "equalizer#0") {
        order.insert(0, "equalizer#0".to_string());
    }
    out.insert(
        "plugins_order".to_string(),
        Value::Array(order.into_iter().map(Value::String).collect()),
    );
    out.entry("blocklist")
        .or_insert_with(|| Value::Array(Vec::new()));

    let mut side = Map::new();
    let band_count = bands.len().clamp(1, 32);
    for (i, b) in bands.iter().take(band_count).enumerate() {
        let freq = if b.freq > 10.0 {
            b.freq
        } else {
            DEFAULT_FREQS.get(i).copied().unwrap_or(1000.0)
        };
        let q = if b.q > 0.1 { b.q } else { 1.414 };
        side.insert(
            format!("band{i}"),
            json!({
                "frequency": (freq * 10.0).round() / 10.0,
                "gain": (b.gain.clamp(-12.0, 12.0) * 10.0).round() / 10.0,
                "mode": "RLC (BT)",
                "mute": false,
                "q": q,
                "slope": "x1",
                "solo": false,
                "type": "Bell",
                "width": 4.0
            }),
        );
    }

    let eq_obj = json!({
        "balance": 0.0,
        "bypass": false,
        "input-gain": (input_gain.clamp(-12.0, 12.0) * 10.0).round() / 10.0,
        "left": Value::Object(side.clone()),
        "mode": "IIR",
        "num-bands": band_count,
        "output-gain": 0.0,
        "pitch-left": 0.0,
        "pitch-right": 0.0,
        "right": Value::Object(side),
        "split-channels": false
    });
    out.insert("equalizer#0".to_string(), eq_obj);
    root
}

fn list_output_presets() -> Vec<String> {
    let dir = ee_presets_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = rd
        .flatten()
        .filter_map(|ent| {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                p.file_stem().and_then(|s| s.to_str()).map(str::to_string)
            } else {
                None
            }
        })
        .collect();
    names.sort_by_key(|s| s.to_ascii_lowercase());
    names
}

fn parse_pct_from_vol_obj(vol: &Value) -> u8 {
    let Some(map) = vol.as_object() else {
        return 0;
    };
    for (_ch, v) in map {
        if let Some(s) = v.get("value_percent").and_then(|x| x.as_str())
            && let Ok(n) = s.trim_end_matches('%').trim().parse::<u16>()
        {
            return n.min(150) as u8;
        }
    }
    0
}

fn parse_sample_spec(spec: &str) -> (String, u32) {
    let mut fmt = String::new();
    let mut rate = 48000u32;
    for tok in spec.split_whitespace() {
        if let Some(hz) = tok.strip_suffix("Hz") {
            if let Ok(r) = hz.parse::<u32>() {
                rate = r;
            }
        } else if fmt.is_empty() && !tok.ends_with("ch") {
            fmt = tok.to_string();
        }
    }
    let short_fmt = match fmt.as_str() {
        "float32le" | "float32be" => "32f".to_string(),
        "s32le" | "s32be" => "32b".to_string(),
        "s24le" | "s24_32le" => "24b".to_string(),
        "s16le" | "s16be" => "16b".to_string(),
        other => other.to_string(),
    };
    (short_fmt, rate)
}

fn read_pw_quantum() -> u32 {
    let Some(raw) = run_cmd("pw-metadata", &["-n", "settings", "0"]) else {
        return 1024;
    };
    for line in raw.lines() {
        if line.contains("'clock.quantum'")
            && let Some(val) = line.split("value:'").nth(1)
            && let Some(num) = val.split('\'').next()
            && let Ok(q) = num.parse::<u32>()
        {
            return q;
        }
    }
    1024
}

/// Parses an EasyEffects 8 output preset JSON file into `(input_gain_db, 10 bands, plugins_order)`.
/// Handles standard 10-band `"equalizer#0"`, legacy `"equalizer"`, >10-band (e.g. 30-band AutoEQ)
/// by nearest log-frequency sampling, and convolver-only presets (returning a clean flat 0 dB curve).
pub fn parse_preset_json(raw: &str) -> Option<(f32, Vec<EqBand>, Vec<String>)> {
    let root: Value = serde_json::from_str(raw).ok()?;
    let out = root.get("output")?.as_object()?;

    let plugins: Vec<String> = out
        .get("plugins_order")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let flat_bands = || -> Vec<EqBand> {
        DEFAULT_FREQS
            .iter()
            .map(|&freq| EqBand {
                freq,
                gain: 0.0,
                q: 1.414,
            })
            .collect()
    };

    let Some(eq) = out
        .get("equalizer#0")
        .or_else(|| out.get("equalizer"))
        .and_then(|v| v.as_object())
    else {
        return Some((0.0, flat_bands(), plugins));
    };

    let input_gain = eq
        .get("input-gain")
        .and_then(|v| v.as_f64())
        .map(|g| (g as f32).clamp(-12.0, 12.0))
        .unwrap_or(0.0);

    let mut parsed: BTreeMap<usize, EqBand> = BTreeMap::new();
    if let Some(left) = eq.get("left").and_then(|v| v.as_object()) {
        for (k, v) in left {
            if let Some(idx_s) = k.strip_prefix("band")
                && let Ok(idx) = idx_s.parse::<usize>()
                && let Some(obj) = v.as_object()
            {
                let freq = obj
                    .get("frequency")
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or_else(|| DEFAULT_FREQS.get(idx).copied().unwrap_or(1000.0));
                let gain = obj
                    .get("gain")
                    .and_then(|x| x.as_f64())
                    .map(|x| (x as f32).clamp(-12.0, 12.0))
                    .unwrap_or(0.0);
                let q = obj
                    .get("q")
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(1.414);
                let muted = obj.get("mute").and_then(|x| x.as_bool()).unwrap_or(false);
                parsed.insert(
                    idx,
                    EqBand {
                        freq,
                        gain: if muted { 0.0 } else { gain },
                        q,
                    },
                );
            }
        }
    }

    let num_bands = eq
        .get("num-bands")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .unwrap_or(parsed.len());

    let bands = if parsed.is_empty() {
        flat_bands()
    } else if num_bands <= 10 && parsed.len() <= 10 {
        let mut out_bands = Vec::with_capacity(10);
        for (i, &def_f) in DEFAULT_FREQS.iter().enumerate() {
            if let Some(b) = parsed.get(&i)
                && i < num_bands.max(parsed.len())
            {
                out_bands.push(b.clone());
            } else {
                out_bands.push(EqBand {
                    freq: def_f,
                    gain: 0.0,
                    q: 1.414,
                });
            }
        }
        out_bands
    } else {
        // >10-band preset (e.g. 30-band AutoEQ): sample closest band in log-frequency space for each of the 10 UI bands.
        let list: Vec<&EqBand> = parsed.values().take(num_bands.max(1)).collect();
        DEFAULT_FREQS
            .iter()
            .map(|&target_f| {
                let target_log = target_f.max(1.0).log2();
                let best = list
                    .iter()
                    .min_by(|a, b| {
                        let da = (a.freq.max(1.0).log2() - target_log).abs();
                        let db = (b.freq.max(1.0).log2() - target_log).abs();
                        da.total_cmp(&db)
                    })
                    .copied();
                match best {
                    Some(b) => EqBand {
                        freq: target_f,
                        gain: b.gain,
                        q: b.q,
                    },
                    None => EqBand {
                        freq: target_f,
                        gain: 0.0,
                        q: 1.414,
                    },
                }
            })
            .collect()
    };

    Some((input_gain, bands, plugins))
}

fn read_preset_json_state(name: &str) -> Option<(f32, Vec<EqBand>, Vec<String>)> {
    if name.trim().is_empty() {
        return None;
    }
    let path = ee_presets_dir().join(format!("{}.json", name.trim()));
    let raw = std::fs::read_to_string(path).ok()?;
    parse_preset_json(&raw)
}

pub fn gather_audio_snapshot(store: &mut AudioStore) -> AudioSnapshot {
    let db = ee_db_dir();
    let ee_rc = std::fs::read_to_string(db.join("easyeffectsrc")).unwrap_or_default();
    let eq_rc = std::fs::read_to_string(db.join("equalizerrc")).unwrap_or_default();

    let (rc_active, most_used, rc_plugins) = parse_easyeffectsrc(&ee_rc);
    let (rc_gain, rc_bands) = parse_equalizerrc(&eq_rc);

    let running = is_proc_running("easyeffects");
    let bypassed = if running {
        run_cmd("easyeffects", &["-b", "3"])
            .map(|s| s.trim() == "1")
            .unwrap_or(false)
    } else {
        true
    };

    // EasyEffects 8.3.3 keeps KConfig in memory and does NOT flush easyeffectsrc/equalizerrc
    // on `easyeffects -l`. Query live active preset via `easyeffects -a output` first!
    let live_active = if running {
        run_cmd("easyeffects", &["-a", "output"]).filter(|s| !s.is_empty())
    } else {
        None
    };
    let active_preset = live_active
        .or_else(|| {
            if !store.last_loaded_preset.is_empty() {
                Some(store.last_loaded_preset.clone())
            } else {
                None
            }
        })
        .unwrap_or(rc_active);

    if !active_preset.is_empty() {
        store.last_loaded_preset = active_preset.clone();
    }
    if !active_preset.is_empty() && active_preset != LIVE_EQ_PRESET {
        store.base_preset = active_preset.clone();
    } else if store.base_preset.is_empty()
        && let Some(first) = most_used.first()
    {
        store.base_preset = first.clone();
    }

    // Read live EQ curve, preamp, and plugin chain from the active preset JSON so switching presets
    // updates BOTH visual preset selection and EQ curve immediately (even while equalizerrc is stale).
    let (input_gain, bands, active_plugins) =
        if let Some((g, b, p)) = read_preset_json_state(&active_preset) {
            (g, b, if p.is_empty() { rc_plugins } else { p })
        } else {
            (rc_gain, rc_bands, rc_plugins)
        };

    let presets = list_output_presets();

    let default_sink = run_cmd("pactl", &["get-default-sink"]).unwrap_or_default();
    let default_source = run_cmd("pactl", &["get-default-source"]).unwrap_or_default();

    let mut sinks = Vec::new();
    let mut sink_vol_pct = 50u8;
    let mut sink_muted = false;
    let mut sample_rate = 48000u32;
    let mut sample_format = "32f".to_string();

    if let Some(raw) = run_cmd("pactl", &["--format=json", "list", "sinks"])
        && let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw)
    {
        for s in arr {
            let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let spec = s
                .get("sample_specification")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if name == "easyeffects_sink" {
                let (f, r) = parse_sample_spec(spec);
                if !f.is_empty() {
                    sample_format = f;
                }
                sample_rate = r;
                continue;
            }
            let id = s.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let desc = s
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or(&name)
                .to_string();
            let active_port = s.get("active_port").and_then(|v| v.as_str()).unwrap_or("");
            let port_label = s
                .get("ports")
                .and_then(|v| v.as_array())
                .and_then(|ports| {
                    ports.iter().find(|p| {
                        p.get("name").and_then(|n| n.as_str()) == Some(active_port)
                    })
                })
                .and_then(|p| p.get("description").and_then(|d| d.as_str()))
                .unwrap_or("")
                .to_string();
            let is_default = name == default_sink;
            if is_default {
                sink_vol_pct = s.get("volume").map(parse_pct_from_vol_obj).unwrap_or(50);
                sink_muted = s.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
                if !running {
                    let (f, r) = parse_sample_spec(spec);
                    if !f.is_empty() {
                        sample_format = f;
                    }
                    sample_rate = r;
                }
            }
            sinks.push(AudioDevice {
                id,
                name,
                description: desc,
                port_label,
                is_default,
            });
        }
    }

    let mut sources = Vec::new();
    let mut source_vol_pct = 100u8;
    let mut source_muted = false;
    if let Some(raw) = run_cmd("pactl", &["--format=json", "list", "sources"])
        && let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw)
    {
        for s in arr {
            let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if name.ends_with(".monitor") || name == "easyeffects_source" {
                continue;
            }
            let id = s.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let desc = s
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or(&name)
                .to_string();
            let is_default = name == default_source;
            if is_default {
                source_vol_pct = s.get("volume").map(parse_pct_from_vol_obj).unwrap_or(100);
                source_muted = s.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
            }
            sources.push(AudioDevice {
                id,
                name,
                description: desc,
                port_label: String::new(),
                is_default,
            });
        }
    }

    let mut streams = Vec::new();
    if let Some(raw) = run_cmd("pactl", &["--format=json", "list", "sink-inputs"])
        && let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw)
    {
        for st in arr {
            let id = st.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let props = st.get("properties").unwrap_or(&Value::Null);
            let app_name = props
                .get("application.name")
                .and_then(|v| v.as_str())
                .or_else(|| props.get("node.name").and_then(|v| v.as_str()))
                .unwrap_or("App")
                .to_string();
            if app_name.to_ascii_lowercase().contains("easyeffects") {
                continue;
            }
            let media_name = props
                .get("media.name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let volume_pct = st.get("volume").map(parse_pct_from_vol_obj).unwrap_or(100);
            let muted = st.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
            streams.push(AudioStream {
                id,
                app_name,
                media_name,
                volume_pct,
                muted,
            });
        }
    }

    let active_dev = detect_active_output_device(&sinks);
    let mut auto_eq = load_auto_eq_config();
    auto_eq.active_device_key = active_dev.0;
    auto_eq.active_device_label = active_dev.1;

    AudioSnapshot {
        easyeffects: EasyEffectsState {
            running,
            bypassed,
            active_preset,
            base_preset: store.base_preset.clone(),
            active_plugins,
            most_used,
            presets,
            input_gain,
            bands,
            sample_rate,
            sample_format,
            quantum: read_pw_quantum(),
        },
        sinks,
        sources,
        streams,
        sink_vol_pct,
        sink_muted,
        source_vol_pct,
        source_muted,
        auto_eq,
    }
}

pub fn set_bypass(store: &mut AudioStore, bypassed: bool) -> Result<AudioSnapshot> {
    let flag = if bypassed { "1" } else { "2" };
    let st = Command::new("easyeffects")
        .args(["-b", flag])
        .status()
        .context("running easyeffects -b")?;
    if !st.success() {
        return Err(anyhow!("easyeffects bypass command failed"));
    }
    Ok(gather_audio_snapshot(store))
}

pub fn load_preset(store: &mut AudioStore, name: &str) -> Result<AudioSnapshot> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("preset name is empty"));
    }
    let st = Command::new("easyeffects")
        .args(["-l", trimmed])
        .status()
        .context("running easyeffects -l")?;
    if !st.success() {
        return Err(anyhow!("failed loading EasyEffects preset '{trimmed}'"));
    }
    store.last_loaded_preset = trimmed.to_string();
    if trimmed != LIVE_EQ_PRESET {
        store.base_preset = trimmed.to_string();
    }
    Ok(gather_audio_snapshot(store))
}

pub fn apply_eq(
    store: &mut AudioStore,
    input_gain: f32,
    bands: &[EqBand],
    save_as: Option<&str>,
) -> Result<AudioSnapshot> {
    let dir = ee_presets_dir();
    std::fs::create_dir_all(&dir).context("creating easyeffects output dir")?;

    // Resolve base preset JSON so active convolver/spatial/limiter chains are preserved!
    let base_name = if !store.base_preset.is_empty() && store.base_preset != LIVE_EQ_PRESET {
        store.base_preset.clone()
    } else {
        let rc = std::fs::read_to_string(ee_db_dir().join("easyeffectsrc")).unwrap_or_default();
        let (active, most, _) = parse_easyeffectsrc(&rc);
        if !active.is_empty() && active != LIVE_EQ_PRESET {
            store.base_preset = active.clone();
            active
        } else {
            most.into_iter().next().unwrap_or_default()
        }
    };

    let base_json = if !base_name.is_empty() {
        std::fs::read_to_string(dir.join(format!("{base_name}.json")))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    } else {
        None
    };

    let target_name = save_as
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(LIVE_EQ_PRESET);
    let sanitized: String = target_name
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0'))
        .collect();
    if sanitized.is_empty() {
        return Err(anyhow!("invalid preset name"));
    }

    let doc = build_live_eq_json(base_json.as_ref(), input_gain, bands);
    let dest = dir.join(format!("{sanitized}.json"));
    let body = serde_json::to_string_pretty(&doc)?;
    std::fs::write(&dest, body).context("writing EasyEffects preset JSON")?;

    let st = Command::new("easyeffects")
        .args(["-l", &sanitized])
        .status()
        .context("loading updated EasyEffects EQ preset")?;
    if !st.success() {
        return Err(anyhow!("easyeffects failed loading '{sanitized}'"));
    }
    store.last_loaded_preset = sanitized.clone();
    if sanitized != LIVE_EQ_PRESET {
        store.base_preset = sanitized;
    }
    Ok(gather_audio_snapshot(store))
}

pub fn set_default_sink(store: &mut AudioStore, name: &str) -> Result<AudioSnapshot> {
    let _ = Command::new("pactl").args(["set-default-sink", name]).status();
    Ok(gather_audio_snapshot(store))
}

pub fn set_default_source(store: &mut AudioStore, name: &str) -> Result<AudioSnapshot> {
    let _ = Command::new("pactl")
        .args(["set-default-source", name])
        .status();
    Ok(gather_audio_snapshot(store))
}

pub fn set_source_volume(store: &mut AudioStore, percent: u8) -> Result<AudioSnapshot> {
    let pct = format!("{}%", percent.min(150));
    let _ = Command::new("pactl")
        .args(["set-source-volume", "@DEFAULT_SOURCE@", &pct])
        .status();
    Ok(gather_audio_snapshot(store))
}

pub fn set_stream_volume(store: &mut AudioStore, id: u32, percent: u8) -> Result<AudioSnapshot> {
    let id_s = id.to_string();
    let pct = format!("{}%", percent.min(150));
    let _ = Command::new("pactl")
        .args(["set-sink-input-volume", &id_s, &pct])
        .status();
    Ok(gather_audio_snapshot(store))
}

pub fn toggle_stream_mute(store: &mut AudioStore, id: u32) -> Result<AudioSnapshot> {
    let id_s = id.to_string();
    let _ = Command::new("pactl")
        .args(["set-sink-input-mute", &id_s, "toggle"])
        .status();
    Ok(gather_audio_snapshot(store))
}

// ---------------------------------------------------------------------------
// Event-driven Auto-EQ per Audio Output Device (`pactl subscribe`)
// ---------------------------------------------------------------------------

fn auto_eq_config_path() -> PathBuf {
    let cfg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"));
    cfg.join("wibu-shell/auto-eq.json")
}

fn default_auto_eq_rules() -> Vec<AutoEqRule> {
    vec![
        AutoEqRule {
            match_key: "headphones".into(),
            label: "Headphones / IEM".into(),
            preset: String::new(),
        },
        AutoEqRule {
            match_key: "speaker".into(),
            label: "Laptop Speakers".into(),
            preset: String::new(),
        },
        AutoEqRule {
            match_key: "bluetooth".into(),
            label: "Bluetooth TWS".into(),
            preset: String::new(),
        },
        AutoEqRule {
            match_key: "usb".into(),
            label: "USB DAC / Audio".into(),
            preset: String::new(),
        },
    ]
}

pub fn load_auto_eq_config() -> AutoEqConfig {
    if let Ok(raw) = std::fs::read_to_string(auto_eq_config_path())
        && let Ok(mut cfg) = serde_json::from_str::<AutoEqConfig>(&raw)
    {
        if cfg.rules.is_empty() {
            cfg.rules = default_auto_eq_rules();
        }
        return cfg;
    }
    AutoEqConfig {
        enabled: false,
        active_device_key: String::new(),
        active_device_label: String::new(),
        rules: default_auto_eq_rules(),
    }
}

pub fn save_auto_eq_config(enabled: bool, rules: Vec<AutoEqRule>) -> Result<AutoEqConfig> {
    let path = auto_eq_config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let final_rules = if rules.is_empty() {
        default_auto_eq_rules()
    } else {
        rules
    };
    let cfg = AutoEqConfig {
        enabled,
        active_device_key: String::new(),
        active_device_label: String::new(),
        rules: final_rules,
    };
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&cfg)?)?;
    std::fs::rename(tmp, path)?;
    Ok(cfg)
}

pub fn classify_output_device(name: &str, desc: &str, port: &str) -> (String, String) {
    let n = name.to_ascii_lowercase();
    let d = desc.to_ascii_lowercase();
    let p = port.to_ascii_lowercase();
    if n.contains("bluez") || d.contains("bluetooth") {
        return ("bluetooth".into(), "Bluetooth TWS".into());
    }
    if n.contains("usb") || d.contains("usb") || d.contains("dac") {
        return ("usb".into(), "USB DAC / Audio".into());
    }
    if p.contains("headphone") || p.contains("headset") || d.contains("headphone") {
        return ("headphones".into(), "Headphones / IEM".into());
    }
    if p.contains("hdmi") || n.contains("hdmi") {
        return ("hdmi".into(), "HDMI Audio".into());
    }
    ("speaker".into(), "Laptop Speakers".into())
}

pub fn detect_active_output_device(sinks: &[AudioDevice]) -> (String, String) {
    let chosen = sinks
        .iter()
        .find(|s| s.is_default && !s.name.contains("easyeffects"))
        .or_else(|| sinks.iter().find(|s| !s.name.contains("easyeffects")));
    if let Some(s) = chosen {
        classify_output_device(&s.name, &s.description, &s.port_label)
    } else {
        ("speaker".into(), "Laptop Speakers".into())
    }
}

pub fn set_auto_eq(
    store: &mut AudioStore,
    enabled: bool,
    rules: Vec<AutoEqRule>,
) -> Result<AudioSnapshot> {
    save_auto_eq_config(enabled, rules)?;
    let snap = gather_audio_snapshot(store);
    if enabled
        && let Some(rule) = snap
            .auto_eq
            .rules
            .iter()
            .find(|r| r.match_key == snap.auto_eq.active_device_key && !r.preset.trim().is_empty())
    {
        let _ = load_preset(store, &rule.preset);
        return Ok(gather_audio_snapshot(store));
    }
    Ok(snap)
}

/// Pure event-driven PipeWire output watcher (`pactl subscribe`) that switches EasyEffects presets
/// automatically when headphones/IEM, speakers, USB DAC, or Bluetooth TWS become active (0% idle CPU).
pub async fn run_auto_eq_watcher(
    store: std::sync::Arc<std::sync::Mutex<AudioStore>>,
    notifs: std::sync::Arc<tokio::sync::RwLock<crate::notifications::NotifyStore>>,
) {
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::process::Command as TokioCommand;
    use tokio::time::{Duration, sleep};

    let mut last_key = String::new();
    loop {
        let Ok(mut child) = TokioCommand::new("pactl")
            .arg("subscribe")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
        else {
            sleep(Duration::from_secs(10)).await;
            continue;
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill().await;
            sleep(Duration::from_secs(5)).await;
            continue;
        };
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if !line.contains("on sink") && !line.contains("on card") && !line.contains("on server")
            {
                continue;
            }
            sleep(Duration::from_millis(320)).await;
            let st = store.clone();
            let maybe_applied = tokio::task::spawn_blocking(move || {
                let mut g = st.lock().ok()?;
                let snap = gather_audio_snapshot(&mut g);
                let key = snap.auto_eq.active_device_key.clone();
                let label = snap.auto_eq.active_device_label.clone();
                if !snap.auto_eq.enabled {
                    return Some((key, label, None));
                }
                let preset = snap
                    .auto_eq
                    .rules
                    .iter()
                    .find(|r| r.match_key == key && !r.preset.trim().is_empty())
                    .map(|r| r.preset.clone());
                Some((key, label, preset))
            })
            .await
            .ok()
            .flatten();

            if let Some((key, label, preset)) = maybe_applied
                && !key.is_empty()
                && key != last_key
            {
                last_key = key;
                if let Some(preset_name) = preset {
                    let st2 = store.clone();
                    let p_clone = preset_name.clone();
                    let ok = tokio::task::spawn_blocking(move || {
                        let mut g = st2.lock().ok()?;
                        load_preset(&mut g, &p_clone).ok()
                    })
                    .await
                    .ok()
                    .flatten()
                    .is_some();
                    if ok {
                        let show = {
                            let mut n = notifs.write().await;
                            let _ = n.push(
                                0,
                                "Wibu Auto-EQ".into(),
                                String::new(),
                                format!("Output: {label}"),
                                format!("Preset EasyEffects: {preset_name}"),
                                0,
                                3600,
                            );
                            !n.dnd
                        };
                        if show {
                            tokio::spawn(crate::notifications::trigger_ui_notify());
                        }
                    }
                }
            }
        }
        let _ = child.wait().await;
        sleep(Duration::from_secs(3)).await;
    }
}

/// Captures 7 seconds of the default PipeWire output monitor via `ffmpeg` and identifies the song
/// via `songrec` (Shazam CLI). Copies the recognized track to clipboard and returns its label.
pub fn recognize_playing_audio() -> Result<String> {
    let has_songrec = Command::new("which")
        .arg("songrec")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_songrec {
        return Err(anyhow!(
            "songrec belum terpasang (install: paru -S songrec)"
        ));
    }
    let has_ffmpeg = Command::new("which")
        .arg("ffmpeg")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_ffmpeg {
        return Err(anyhow!("ffmpeg belum terpasang"));
    }

    let sink_out = Command::new("pactl")
        .arg("get-default-sink")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if sink_out.is_empty() {
        return Err(anyhow!("default audio sink tidak ditemukan"));
    }
    let monitor = format!("{sink_out}.monitor");
    let wav = std::env::temp_dir().join(format!("wibu-shazam-{}.wav", std::process::id()));

    let rec_ok = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "pulse",
            "-i",
            &monitor,
            "-t",
            "7",
            "-ac",
            "1",
            "-ar",
            "16000",
        ])
        .arg(&wav)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !rec_ok || !wav.is_file() {
        let _ = std::fs::remove_file(&wav);
        return Err(anyhow!("gagal merekam audio sistem"));
    }

    let out = Command::new("songrec")
        .arg("recognize")
        .arg(&wav)
        .output()
        .or_else(|_| {
            Command::new("songrec")
                .arg("audio-file-to-recognized-song")
                .arg(&wav)
                .output()
        });
    let _ = std::fs::remove_file(&wav);

    let out = out.map_err(|e| anyhow!("songrec gagal dijalankan: {e}"))?;
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let label = parse_songrec_output(&raw).ok_or_else(|| anyhow!("Lagu tidak dikenali"))?;

    if let Ok(mut ch) = Command::new("wl-copy")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = ch.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(label.as_bytes());
        }
        let _ = ch.wait();
    }
    Ok(label)
}

pub fn parse_songrec_output(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{')
        && let Ok(v) = serde_json::from_str::<Value>(trimmed)
    {
        let track = v.get("track").unwrap_or(&v);
        let title = track.get("title").and_then(|x| x.as_str()).unwrap_or("").trim();
        let artist = track.get("subtitle").and_then(|x| x.as_str()).unwrap_or("").trim();
        if !title.is_empty() {
            return Some(if artist.is_empty() {
                title.to_string()
            } else {
                format!("{artist} - {title}")
            });
        }
    }
    Some(trimmed.lines().next().unwrap_or(trimmed).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_audio_output_devices_for_auto_eq() {
        assert_eq!(
            classify_output_device(
                "alsa_output.pci-0000_00_1f.3.analog-stereo",
                "Built-in Audio",
                "analog-output-headphones"
            )
            .0,
            "headphones"
        );
        assert_eq!(
            classify_output_device(
                "alsa_output.pci-0000_00_1f.3.analog-stereo",
                "Built-in Audio",
                "analog-output-speaker"
            )
            .0,
            "speaker"
        );
        assert_eq!(
            classify_output_device("bluez_output.AA_BB_CC.1", "Moondrop Robin", "headset").0,
            "bluetooth"
        );
        assert_eq!(
            classify_output_device("alsa_output.usb-FiiO_KA11-00.analog-stereo", "FiiO KA11", "").0,
            "usb"
        );
    }

    #[test]
    fn parses_easyeffectsrc_and_equalizerrc() {
        let rc = r#"
[Presets]
lastLoadedOutputPreset=Bass Enhancing + Perfect EQ - Low Latency

[StreamOutputs]
mostUsedPresets=Dolby Atmos,LibreAtmos Movie,Wibu Live EQ,Perfect EQ
plugins=equalizer#0,convolver#0,limiter#0
"#;
        let (active, most, plugins) = parse_easyeffectsrc(rc);
        assert_eq!(active, "Bass Enhancing + Perfect EQ - Low Latency");
        assert_eq!(most, vec!["Dolby Atmos", "LibreAtmos Movie", "Perfect EQ"]);
        assert_eq!(plugins, vec!["equalizer#0", "convolver#0", "limiter#0"]);

        let eq = r#"
[soe][Equalizer#0]
numBands=10
inputGain=-2.5

[soe][Equalizer#0#left]
band0Frequency=32
band0Gain=4
band5Frequency=1000
band5Gain=-2
band9Frequency=16000
band9Gain=3
"#;
        let (pre, bands) = parse_equalizerrc(eq);
        assert!((pre + 2.5).abs() < 0.01);
        assert_eq!(bands.len(), 10);
        assert!((bands[0].gain - 4.0).abs() < 0.01);
        assert!((bands[5].gain + 2.0).abs() < 0.01);
        assert!((bands[9].gain - 3.0).abs() < 0.01);
    }

    #[test]
    fn live_eq_json_preserves_convolver_and_updates_bands() {
        let base = json!({
            "output": {
                "blocklist": [],
                "convolver#0": { "kernel-name": "Razor Surround", "bypass": false },
                "limiter#0": { "bypass": false },
                "plugins_order": ["convolver#0", "limiter#0"]
            }
        });
        let bands: Vec<EqBand> = DEFAULT_FREQS
            .iter()
            .enumerate()
            .map(|(i, &f)| EqBand {
                freq: f,
                gain: if i == 0 { 5.5 } else { 0.0 },
                q: 1.5,
            })
            .collect();
        let out = build_live_eq_json(Some(&base), -1.5, &bands);
        assert_eq!(out["output"]["convolver#0"]["kernel-name"], "Razor Surround");
        assert_eq!(out["output"]["limiter#0"]["bypass"], false);
        assert_eq!(out["output"]["equalizer#0"]["input-gain"], -1.5);
        assert_eq!(out["output"]["equalizer#0"]["left"]["band0"]["gain"], 5.5);
        assert_eq!(out["output"]["equalizer#0"]["right"]["band0"]["gain"], 5.5);
        let order = out["output"]["plugins_order"].as_array().unwrap();
        assert!(order.iter().any(|v| v == "equalizer#0"));
        assert!(order.iter().any(|v| v == "convolver#0"));
    }

    #[test]
    fn parses_preset_json_for_10band_30band_and_convolver_only() {
        // 1. Standard 10-band preset
        let p10 = json!({
            "output": {
                "plugins_order": ["equalizer#0", "limiter#0"],
                "equalizer#0": {
                    "input-gain": -2.0,
                    "num-bands": 10,
                    "left": {
                        "band0": { "frequency": 32.0, "gain": 4.5, "q": 1.2 },
                        "band5": { "frequency": 1000.0, "gain": -1.5, "q": 1.4 }
                    }
                }
            }
        });
        let (g, b, pl) = parse_preset_json(&p10.to_string()).expect("parse 10-band");
        assert!((g + 2.0).abs() < 0.01);
        assert_eq!(b.len(), 10);
        assert!((b[0].gain - 4.5).abs() < 0.01);
        assert!((b[5].gain + 1.5).abs() < 0.01);
        assert_eq!(pl, vec!["equalizer#0", "limiter#0"]);

        // 2. Convolver-only preset (no equalizer key) -> resets curve cleanly to flat 0 dB
        let p_conv = json!({
            "output": {
                "plugins_order": ["convolver#0"],
                "convolver#0": { "kernel-name": "Atmos" }
            }
        });
        let (g2, b2, pl2) = parse_preset_json(&p_conv.to_string()).expect("parse convolver");
        assert!((g2).abs() < 0.01);
        assert_eq!(b2.len(), 10);
        assert!(b2.iter().all(|x| x.gain.abs() < 0.01));
        assert_eq!(pl2, vec!["convolver#0"]);

        // 3. >10-band legacy "equalizer" preset -> samples closest bands across 32Hz..16kHz
        let mut left = Map::new();
        for i in 0..16 {
            let f = 20.0 * 1.55_f32.powi(i);
            left.insert(
                format!("band{i}"),
                json!({ "frequency": f, "gain": if f > 8000.0 { 3.0 } else { 0.0 }, "q": 1.4 }),
            );
        }
        let p_big = json!({
            "output": {
                "plugins_order": ["equalizer"],
                "equalizer": { "input-gain": -1.0, "num-bands": 16, "left": left }
            }
        });
        let (g3, b3, _) = parse_preset_json(&p_big.to_string()).expect("parse >10-band");
        assert!((g3 + 1.0).abs() < 0.01);
        assert_eq!(b3.len(), 10);
        assert!((b3[9].gain - 3.0).abs() < 0.01);
    }
}
