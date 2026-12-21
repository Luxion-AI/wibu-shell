//! Pure-Rust Real-Time PipeWire FFT Audio Spectrum Analyzer (512-pt Cooley-Tukey FFT).
//!
//! Spawns `pw-cat --record --raw --rate 44100 --channels 1 --format f32 --target easyeffects_sink.monitor`
//! ONLY while the Now Playing popup is open AND audio is actively playing.
//! Dropping the stream kills `pw-cat` immediately via RAII -> 0% idle CPU & 0 background processes.

use iced::futures::SinkExt;
use std::f32::consts::PI;
use std::process::Stdio;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

pub const FFT_N: usize = 512;
pub const SAMPLE_RATE: f32 = 44_100.0;
pub const NUM_BARS: usize = 20;

/// Smoothly tracked 20-bar spectrum state + peak-hold caps.
#[derive(Debug, Clone)]
pub struct SpectrumState {
    pub bars: [f32; NUM_BARS],
    pub peaks: [f32; NUM_BARS],
}

impl Default for SpectrumState {
    fn default() -> Self {
        Self {
            bars: [0.0; NUM_BARS],
            peaks: [0.0; NUM_BARS],
        }
    }
}

impl SpectrumState {
    pub fn apply_sample(&mut self, raw: [f32; NUM_BARS]) {
        for i in 0..NUM_BARS {
            let target = raw[i].clamp(0.0, 1.0);
            if target > self.bars[i] {
                self.bars[i] += (target - self.bars[i]) * 0.62;
            } else {
                self.bars[i] = (self.bars[i] * 0.80 + target * 0.20).max(0.0);
            }
            if self.bars[i] >= self.peaks[i] {
                self.peaks[i] = self.bars[i];
            } else {
                self.peaks[i] = (self.peaks[i] - 0.018).max(self.bars[i]);
            }
        }
    }

    pub fn clear(&mut self) {
        self.bars = [0.0; NUM_BARS];
        self.peaks = [0.0; NUM_BARS];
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

/// Computes 20 log-spaced perceptual frequency bar levels (`32 Hz .. 16 kHz`) from 512 mono f32 samples.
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

    // 3. Iterative radix-2 Cooley-Tukey butterfly stages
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

    // 4. Magnitude spectrum mapped onto 20 log-spaced bands (26 Hz .. 16.5 kHz)
    let half_n = FFT_N / 2;
    let bin_hz = SAMPLE_RATE / (FFT_N as f32);
    let f_min = 28.0_f32;
    let f_max = 16_500.0_f32;
    let ratio = f_max / f_min;
    let mut bars = [0.0_f32; NUM_BARS];

    for (b, slot) in bars.iter_mut().enumerate() {
        let t0 = (b as f32) / (NUM_BARS as f32);
        let t1 = ((b + 1) as f32) / (NUM_BARS as f32);
        let lo_hz = f_min * ratio.powf(t0);
        let hi_hz = f_min * ratio.powf(t1);
        let lo_bin = ((lo_hz / bin_hz).floor() as usize).clamp(1, half_n - 1);
        let hi_bin = ((hi_hz / bin_hz).ceil() as usize).clamp(lo_bin, half_n - 1);

        let mut peak_mag = 0.0_f32;
        for bin in lo_bin..=hi_bin {
            let mag = (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() / (FFT_N as f32 * 0.25);
            if mag > peak_mag {
                peak_mag = mag;
            }
        }
        // Subtle treble tilt so upper-mid vocals & sparkle stay visually balanced with sub-bass
        let tilt = 1.0 + (b as f32 / NUM_BARS as f32) * 1.45;
        let weighted = peak_mag * tilt;
        let db = 20.0 * (weighted + 1e-6).log10();
        // Map -58 dB .. -4 dB -> 0.0 .. 1.0
        let norm = ((db + 58.0) / 54.0).clamp(0.0, 1.0);
        *slot = if norm.is_finite() { norm.powf(1.18) } else { 0.0 };
    }
    bars
}

fn spawn_pw_capture() -> Option<Child> {
    // Prefer post-EQ easyeffects monitor so EQ adjustments immediately reflect in the visualizer!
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
            "32ms",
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

/// Async Iced subscription stream emitting ~30 FPS live 20-band FFT bars while active.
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

            // 512 f32 samples = 2048 bytes (~11.6ms); emit every 3 chunks (~35ms = ~29 FPS)
            let mut raw_buf = [0u8; FFT_N * 4];
            let mut samples = [0.0_f32; FFT_N];
            let mut chunk_n: u8 = 0;

            loop {
                if stdout.read_exact(&mut raw_buf).await.is_err() {
                    break;
                }
                chunk_n = chunk_n.wrapping_add(1);
                if !chunk_n.is_multiple_of(3) {
                    continue;
                }
                for (i, bytes) in raw_buf.as_chunks::<4>().0.iter().enumerate() {
                    let s = f32::from_le_bytes(*bytes);
                    samples[i] = if s.is_finite() { s } else { 0.0 };
                }
                let bars = compute_fft_bars(&samples);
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
    fn fft_detects_250hz_and_4000hz_sine_peaks() {
        let mut low = [0.0_f32; FFT_N];
        let mut high = [0.0_f32; FFT_N];
        for i in 0..FFT_N {
            let t = (i as f32) / SAMPLE_RATE;
            low[i] = (2.0 * PI * 250.0 * t).sin() * 0.5;
            high[i] = (2.0 * PI * 4000.0 * t).sin() * 0.5;
        }
        let b_low = compute_fft_bars(&low);
        let b_high = compute_fft_bars(&high);
        let max_low = b_low
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        let max_high = b_high
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        assert!(*max_low.1 > 0.5, "expected strong 250Hz bar, got {:?}", b_low);
        assert!(*max_high.1 > 0.5, "expected strong 4kHz bar, got {:?}", b_high);
        assert!(
            max_low.0 < max_high.0,
            "250Hz bin ({}) should be lower than 4kHz bin ({})",
            max_low.0,
            max_high.0
        );
        assert!(b_low.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
    }

    #[test]
    fn smoothing_rises_and_decays_without_nan() {
        let mut st = SpectrumState::default();
        st.apply_sample([0.8; NUM_BARS]);
        assert!(st.bars[0] > 0.4);
        assert!(st.peaks[0] >= st.bars[0]);
        st.apply_sample([0.0; NUM_BARS]);
        assert!(st.bars[0] < st.peaks[0]);
        assert!(st.bars.iter().all(|v| v.is_finite()));
    }
}
