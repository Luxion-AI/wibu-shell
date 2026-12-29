//! Pure-Rust Synthesized Tactile Enamel UI SFX Engine (`pw-play`, zero binary bloat).
//!
//! Generates soft, short Japanese arcade / enamel WAV micro-sounds into
//! `$XDG_RUNTIME_DIR/wibu-sfx/` once on first use and plays them non-blockingly via
//! PipeWire (`pw-play`). Zero background CPU usage and respects `cfg.ui_sfx_enabled`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SAMPLE_RATE: u32 = 44_100;

fn sfx_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("wibu-sfx")
}

fn encode_wav_i16(samples: &[f32]) -> Vec<u8> {
    let num_samples = samples.len() as u32;
    let data_bytes = num_samples * 2;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM linear
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-0.98, 0.98) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn synth_tone_sweep(f0: f32, f1: f32, dur_ms: u32, amp: f32, decay: f32) -> Vec<f32> {
    let n = ((SAMPLE_RATE as u64 * u64::from(dur_ms)) / 1000).max(1) as usize;
    let mut phase = 0.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        let freq = f0 + (f1 - f0) * t;
        phase += std::f32::consts::TAU * freq / SAMPLE_RATE as f32;
        let attack = (t / 0.04).min(1.0);
        let env = attack * (-decay * t).exp();
        // Fundamental + gentle glassy 2nd harmonic
        let sig = phase.sin() + 0.18 * (phase * 2.0).sin();
        out.push(sig * env * amp);
    }
    out
}

fn synth_two_note(f_a: f32, f_b: f32, gap_ms: u32, note_ms: u32, amp: f32) -> Vec<f32> {
    let a = synth_tone_sweep(f_a, f_a * 1.008, note_ms, amp, 4.8);
    let b = synth_tone_sweep(f_b, f_b * 1.008, note_ms + 45, amp, 4.0);
    let gap = ((SAMPLE_RATE as u64 * u64::from(gap_ms)) / 1000) as usize;
    let total = a.len().max(gap + b.len());
    let mut out = vec![0.0f32; total];
    for (i, v) in a.iter().enumerate() {
        out[i] += v;
    }
    for (i, v) in b.iter().enumerate() {
        out[gap + i] += v;
    }
    out
}

fn synth_shutter() -> Vec<f32> {
    let n = ((SAMPLE_RATE as u64 * 90) / 1000) as usize;
    let mut rng: u32 = 0x51a7_7e2d;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = ((rng >> 8) as f32 / (1u32 << 24) as f32) * 2.0 - 1.0;
        let click1 = (-((t - 0.06).max(0.0)) * 55.0).exp() * if t >= 0.02 { 1.0 } else { 0.0 };
        let click2 = (-((t - 0.42).max(0.0)) * 38.0).exp() * if t >= 0.42 { 0.65 } else { 0.0 };
        let thump = (std::f32::consts::TAU * 190.0 * t).sin() * (-t * 28.0).exp() * 0.25;
        out.push((noise * (click1 + click2) * 0.26 + thump) * 0.72);
    }
    out
}

fn synth_event(name: &str) -> Option<Vec<f32>> {
    match name {
        "tick" => Some(synth_tone_sweep(980.0, 680.0, 32, 0.16, 7.5)),
        "select" => Some(synth_two_note(587.33, 880.0, 38, 82, 0.20)), // D5 -> A5
        "wallpaper" => {
            let mut s = synth_two_note(523.25, 783.99, 48, 120, 0.17); // C5 -> G5
            let hi = synth_tone_sweep(1046.5, 1054.0, 180, 0.10, 4.5);
            let off = ((SAMPLE_RATE as u64 * 92) / 1000) as usize;
            if s.len() < off + hi.len() {
                s.resize(off + hi.len(), 0.0);
            }
            for (i, v) in hi.iter().enumerate() {
                s[off + i] += v;
            }
            Some(s)
        }
        "shutter" => Some(synth_shutter()),
        "chime" => Some(synth_two_note(659.25, 987.77, 65, 120, 0.18)), // E5 -> B5
        "lock" => Some(synth_two_note(659.25, 493.88, 55, 110, 0.16)),  // E5 -> B4
        "unlock" => Some(synth_two_note(493.88, 739.99, 55, 110, 0.16)), // B4 -> F#5
        _ => None,
    }
}

fn ensure_wav(name: &str) -> Option<PathBuf> {
    let dir = sfx_dir();
    let path = dir.join(format!("{name}.wav"));
    if path.is_file() {
        return Some(path);
    }
    let samples = synth_event(name)?;
    let _ = fs::create_dir_all(&dir);
    let wav = encode_wav_i16(&samples);
    let tmp = path.with_extension("wav.tmp");
    fs::write(&tmp, wav).ok()?;
    fs::rename(tmp, &path).ok()?;
    Some(path)
}

pub fn prewarm_pack() {
    for ev in ["tick", "select", "wallpaper", "shutter", "chime", "lock", "unlock"] {
        let _ = ensure_wav(ev);
    }
}

/// Plays a tactile UI sound asynchronously via PipeWire (`pw-play`).
/// Never blocks the caller and fails silently if audio is unavailable.
pub fn play(event: &str, enabled: bool) {
    if !enabled {
        return;
    }
    let ev = match event.trim().to_ascii_lowercase().as_str() {
        "tick" | "hover" => "tick",
        "select" | "apply" | "confirm" => "select",
        "wallpaper" | "wall" => "wallpaper",
        "shutter" | "screenshot" => "shutter",
        "chime" | "plug" | "hotplug" | "charger" => "chime",
        "lock" => "lock",
        "unlock" => "unlock",
        _ => return,
    };
    let Some(path) = ensure_wav(ev) else {
        return;
    };
    play_file(&path);
}

fn play_file(path: &Path) {
    let _ = Command::new("pw-play")
        .arg("--volume=0.45")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_pcm_wav_headers_for_all_events() {
        for ev in ["tick", "select", "wallpaper", "shutter", "chime", "lock", "unlock"] {
            let samples = synth_event(ev).expect("known sfx event");
            assert!(!samples.is_empty());
            let wav = encode_wav_i16(&samples);
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[36..40], b"data");
            assert_eq!(wav.len(), 44 + samples.len() * 2);
        }
    }
}
