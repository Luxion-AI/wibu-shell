//! Pure-Rust Real-Time PipeWire 2048-Point Sliding-Ring FFT Audio Spectrum Analyzer.
//!
//! - Uses a 2048-sample sliding window at 44.1 kHz (~21.5 Hz/bin resolution — 4x sharper bass!)
//! - Sub-bass linear bin interpolation (zero staircase duplication on 32Hz–125Hz)
//! - FabFilter Pro-Q 3 style +3.5 dB/octave pink-noise perceptual tilt + soft AGC
//! - Spawns `pw-cat --target easyeffects_sink.monitor` ONLY while Now Playing is open & playing;
//!   dropping the stream kills `pw-cat` immediately via RAII -> 0% idle CPU.

use iced::futures::SinkExt;
use std::f32::consts::PI;
use std::process::Stdio;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

pub const FFT_N: usize = 2048;
pub const CHUNK_N: usize = 512;
pub const SAMPLE_RATE: f32 = 44_100.0;
pub const NUM_BARS: usize = 40;

/// Smoothly tracked 40-point RTA spectrum state + floating peak-hold envelope + soft AGC.
#[derive(Debug, Clone)]
pub struct SpectrumState {
    pub bars: [f32; NUM_BARS],
    pub peaks: [f32; NUM_BARS],
    agc_ref: f32,
}

impl Default for SpectrumState {
    fn default() -> Self {
        Self {
            bars: [0.0; NUM_BARS],
            peaks: [0.0; NUM_BARS],
            agc_ref: 0.55,
        }
    }
}

impl SpectrumState {
    pub fn apply_sample(&mut self, raw: [f32; NUM_BARS]) {
        // Track soft rolling peak so quiet acoustic tracks dance nicely and loud drops never brick-clip
        let frame_max = raw.iter().copied().fold(0.0_f32, f32::max);
        if frame_max > 0.03 {
            let target_ref = frame_max.clamp(0.28, 1.0);
            if target_ref > self.agc_ref {
                self.agc_ref += (target_ref - self.agc_ref) * 0.22;
            } else {
                self.agc_ref += (target_ref - self.agc_ref) * 0.025;
            }
        }
        let inv_ref = (0.86 / self.agc_ref.max(0.28)).clamp(0.85, 2.2);

        for i in 0..NUM_BARS {
            let target = (raw[i] * inv_ref).clamp(0.0, 0.94);
            if target > self.bars[i] {
                // Fast silky attack
                self.bars[i] += (target - self.bars[i]) * 0.56;
            } else {
                // Smooth logarithmic release
                self.bars[i] = (self.bars[i] * 0.82 + target * 0.18).max(0.0);
                if self.bars[i] < 0.004 {
                    self.bars[i] = 0.0;
                }
            }
            if self.bars[i] >= self.peaks[i] {
                self.peaks[i] = self.bars[i];
            } else {
                self.peaks[i] = (self.peaks[i] - 0.009).max(self.bars[i]);
            }
        }
    }

    pub fn clear(&mut self) {
        self.bars = [0.0; NUM_BARS];
        self.peaks = [0.0; NUM_BARS];
        self.agc_ref = 0.55;
    }
}

struct KillOnDrop(Option<Child>);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        if let Some(mut ch) = self.0.take() {
            let _ = ch.start_kill();
        }
    }
}

/// Computes 40 smooth log-spaced RTA spectrum points (`28 Hz .. 16.5 kHz`) from 2048 mono f32 samples.
pub fn compute_fft_bars(samples: &[f32; FFT_N]) -> [f32; NUM_BARS] {
    let mut re = [0.0_f32; FFT_N];
    let mut im = [0.0_f32; FFT_N];

    // 1. Hann window
    let inv_n1 = 1.0 / ((FFT_N - 1) as f32);
    for i in 0..FFT_N {
        let w = 0.5 * (1.0 - (2.0 * PI * (i as f32) * inv_n1).cos());
        re[i] = samples[i] * w;
    }

    // 2. Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..FFT_N {
        let mut bit = FFT_N >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
        }
    }

    // 3. Iterative radix-2 Cooley-Tukey FFT
    let mut len = 2usize;
    while len <= FFT_N {
        let ang = -2.0 * PI / (len as f32);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let half = len >> 1;
        let mut i = 0usize;
        while i < FFT_N {
            let mut w_re = 1.0_f32;
            let mut w_im = 0.0_f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                let next_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
                w_im = next_im;
            }
            i += len;
        }
        len <<= 1;
    }

    // Precompute normalized linear magnitudes for bins 0..FFT_N/2
    let half_n = FFT_N / 2;
    let scale = 1.0 / (FFT_N as f32 * 0.25);
    let mut mags = [0.0_f32; FFT_N / 2];
    for bin in 1..half_n {
        mags[bin] = (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() * scale;
    }

    // 4. Sample 40 log-spaced frequencies (28 Hz .. 16.5 kHz) with fractional-bin interpolation
    //    at low frequencies & RMS energy integration at upper frequencies + 3.5 dB/oct pink tilt.
    let bin_hz = SAMPLE_RATE / (FFT_N as f32);
    let f_min = 28.0_f32;
    let f_max = 16_500.0_f32;
    let ratio = f_max / f_min;
    let mut raw = [0.0_f32; NUM_BARS];

    for (b, slot) in raw.iter_mut().enumerate() {
        let tc = (b as f32 + 0.5) / (NUM_BARS as f32);
        let t0 = (b as f32) / (NUM_BARS as f32);
        let t1 = ((b + 1) as f32) / (NUM_BARS as f32);
        let center_hz = f_min * ratio.powf(tc);
        let lo_hz = f_min * ratio.powf(t0);
        let hi_hz = f_min * ratio.powf(t1);

        let f_bin = (center_hz / bin_hz).clamp(1.0, (half_n - 2) as f32);
        let lo_bin = ((lo_hz / bin_hz).floor() as usize).clamp(1, half_n - 1);
        let hi_bin = ((hi_hz / bin_hz).ceil() as usize).clamp(lo_bin, half_n - 1);

        let mag = if hi_bin - lo_bin <= 1 {
            // Smooth linear interpolation between fractional FFT bins (eliminates bass staircase!)
            let i0 = f_bin.floor() as usize;
            let frac = f_bin - (i0 as f32);
            mags[i0] * (1.0 - frac) + mags[(i0 + 1).min(half_n - 1)] * frac
        } else {
            // Blend RMS energy + peak for silky musical body across mids & highs
            let mut sum_sq = 0.0_f32;
            let mut pk = 0.0_f32;
            for &m in &mags[lo_bin..=hi_bin] {
                sum_sq += m * m;
                if m > pk {
                    pk = m;
                }
            }
            let rms = (sum_sq / ((hi_bin - lo_bin + 1) as f32)).sqrt();
            rms * 0.65 + pk * 0.35
        };

        // Perceptual pink-noise tilt (+3.6 dB / octave relative to 250 Hz, Pro-Q 3 style)
        let octaves_from_250 = (center_hz / 250.0).log2();
        let tilt_db = octaves_from_250 * 3.6;
        let db = 20.0 * (mag + 1e-7).log10() + tilt_db;
        // Soft dynamic range -66 dB .. -2 dB -> 0.0 .. 1.0
        let norm = ((db + 66.0) / 64.0).clamp(0.0, 1.0);
        *slot = if norm.is_finite() { norm } else { 0.0 };
    }

    // 5. Gentle 3-tap spatial smoothing so the RTA wave reads like a studio analyzer
    let mut smooth = [0.0_f32; NUM_BARS];
    for i in 0..NUM_BARS {
        let prev = if i > 0 { raw[i - 1] } else { raw[i] };
        let next = if i + 1 < NUM_BARS { raw[i + 1] } else { raw[i] };
        smooth[i] = (prev * 0.22 + raw[i] * 0.56 + next * 0.22).clamp(0.0, 1.0);
    }
    smooth
}

fn spawn_pw_capture() -> Option<Child> {
    for target in [Some("easyeffects_sink.monitor"), None] {
        let mut cmd = Command::new("pw-cat");
        cmd.args([
            "--record",
            "--raw",
            "--rate",
            "44100",
            "--channels",
            "1",
            "--format",
            "f32",
            "--latency",
            "24ms",
        ]);
        if let Some(t) = target {
            cmd.args(["--target", t]);
        }
        cmd.arg("-")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        if let Ok(ch) = cmd.spawn() {
            return Some(ch);
        }
    }
    None
}

/// Async Iced subscription stream emitting ~30 FPS live 40-point RTA spectrum while active.
pub fn live_spectrum_stream() -> impl iced::futures::Stream<Item = [f32; NUM_BARS]> {
    iced::stream::channel(
        4,
        |mut tx: iced::futures::channel::mpsc::Sender<[f32; NUM_BARS]>| async move {
            let Some(mut child) = spawn_pw_capture() else {
                std::future::pending::<()>().await;
                return;
            };
            let Some(mut stdout) = child.stdout.take() else {
                let _ = child.start_kill();
                std::future::pending::<()>().await;
                return;
            };
            let _guard = KillOnDrop(Some(child));

            let mut chunk_bytes = [0u8; CHUNK_N * 4];
            let mut ring = [0.0_f32; FFT_N];
            let mut chunk_n: u8 = 0;

            loop {
                if stdout.read_exact(&mut chunk_bytes).await.is_err() {
                    break;
                }
                // Slide 2048-sample ring left by 512 samples and append newest 512 samples
                ring.copy_within(CHUNK_N..FFT_N, 0);
                let tail = &mut ring[FFT_N - CHUNK_N..FFT_N];
                for (dst, bytes) in tail.iter_mut().zip(chunk_bytes.as_chunks::<4>().0.iter()) {
                    let s = f32::from_le_bytes(*bytes);
                    *dst = if s.is_finite() { s } else { 0.0 };
                }

                chunk_n = chunk_n.wrapping_add(1);
                if !chunk_n.is_multiple_of(3) {
                    continue;
                }
                let bars = compute_fft_bars(&ring);
                if tx.send(bars).await.is_err() {
                    break;
                }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_detects_64hz_and_4000hz_sine_peaks_distinctly() {
        let mut bass = [0.0_f32; FFT_N];
        let mut high = [0.0_f32; FFT_N];
        for i in 0..FFT_N {
            let t = (i as f32) / SAMPLE_RATE;
            bass[i] = (2.0 * PI * 64.0 * t).sin() * 0.45;
            high[i] = (2.0 * PI * 4000.0 * t).sin() * 0.45;
        }
        let b_bass = compute_fft_bars(&bass);
        let b_high = compute_fft_bars(&high);
        let max_bass = b_bass
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let max_high = b_high
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        assert!(*max_bass.1 > 0.4, "expected strong 64Hz peak, got {:?}", b_bass);
        assert!(*max_high.1 > 0.5, "expected strong 4kHz peak, got {:?}", b_high);
        assert!(
            max_bass.0 < 10 && max_high.0 > 24,
            "expected well-separated peaks (64Hz={}, 4kHz={})",
            max_bass.0,
            max_high.0
        );
        assert!(b_bass.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
    }

    #[test]
    fn smoothing_rises_and_decays_without_nan() {
        let mut st = SpectrumState::default();
        st.apply_sample([0.8; NUM_BARS]);
        assert!(st.bars[0] > 0.35);
        assert!(st.peaks[0] >= st.bars[0]);
        st.apply_sample([0.0; NUM_BARS]);
        assert!(st.bars[0] < st.peaks[0]);
        assert!(st.bars.iter().all(|v| v.is_finite()));
    }
}
