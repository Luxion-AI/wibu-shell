//! Wave E — Native 144Hz Animated Wallpaper & Theme Transitions (`Iris`, `Star`, `Ring`,
//! `Blocks`, `Flash`, `Fade`) in active SekaiPop theme colors.
//!
//! Spawns on-demand as a 100% click-through `Layer::Overlay` for ~620ms whenever the user
//! changes wallpaper or switches theme preset/mode, then destroys itself back to 0 FDs!

use crate::sekai::{SekaiPalette, mix_col};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Size};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Instant;
use wibu_proto::ThemePalette;

pub const TRANSITION_SZ: (u32, u32) = (1920, 1080);
const TOTAL_SECS: f32 = 0.62;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionStyle {
    Iris,
    Star,
    Ring,
    Blocks,
    Flash,
    Fade,
    None,
}

impl TransitionStyle {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "star" => Self::Star,
            "ring" => Self::Ring,
            "blocks" => Self::Blocks,
            "flash" => Self::Flash,
            "fade" => Self::Fade,
            "none" | "off" => Self::None,
            _ => Self::Iris,
        }
    }
}

pub struct TransitionFxState {
    pub style: TransitionStyle,
    started_at: Option<Instant>,
    pub progress: f32,
}

impl Default for TransitionFxState {
    fn default() -> Self {
        Self::new()
    }
}

impl TransitionFxState {
    pub fn new() -> Self {
        Self {
            style: TransitionStyle::Iris,
            started_at: None,
            progress: 0.0,
        }
    }

    pub fn trigger(&mut self, style: TransitionStyle) -> bool {
        if style == TransitionStyle::None {
            self.started_at = None;
            self.progress = 0.0;
            return false;
        }
        self.style = style;
        self.started_at = Some(Instant::now());
        self.progress = 0.0;
        true
    }

    pub fn is_active(&self) -> bool {
        self.started_at.is_some()
    }

    /// Advances animation; returns `true` when finished and surface should be destroyed.
    pub fn step(&mut self, now: Instant) -> bool {
        let Some(t0) = self.started_at else {
            return false;
        };
        let t = (now.saturating_duration_since(t0).as_secs_f32() / TOTAL_SECS).clamp(0.0, 1.0);
        self.progress = t;
        if t >= 1.0 {
            self.started_at = None;
            self.progress = 0.0;
            return true;
        }
        false
    }

    pub fn view<'a, M: 'a>(&'a self, palette: &ThemePalette) -> Element<'a, M> {
        Canvas::new(TransitionCanvas {
            style: self.style,
            t: self.progress,
            c: SekaiPalette::from_theme(palette),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

/// Smooth triangular pulse: 0 -> 1 over `[0, 0.42]`, 1 -> 0 over `[0.42, 1.0]`.
fn wave_envelope(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.42 {
        let k = t / 0.42;
        1.0 - (1.0 - k).powi(3)
    } else {
        let k = (t - 0.42) / 0.58;
        (1.0 - k).powi(2)
    }
}

fn star_path(cx: f32, cy: f32, outer_r: f32, inner_r: f32, rot: f32) -> Path {
    Path::new(|b| {
        for i in 0..10 {
            let r = if i % 2 == 0 { outer_r } else { inner_r };
            let ang = rot - FRAC_PI_2 + (i as f32) * (TAU / 10.0);
            let p = Point::new(cx + ang.cos() * r, cy + ang.sin() * r);
            if i == 0 {
                b.move_to(p);
            } else {
                b.line_to(p);
            }
        }
        b.close();
    })
}

struct TransitionCanvas {
    style: TransitionStyle,
    t: f32,
    c: SekaiPalette,
}

impl<M> canvas::Program<M> for TransitionCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let cx = w * 0.5;
        let cy = h * 0.5;
        let diag = (w * w + h * h).sqrt() * 0.56;
        let env = wave_envelope(self.t);

        match self.style {
            TransitionStyle::None => {}
            TransitionStyle::Iris => {
                let r = (self.t * diag * 1.15).max(1.0);
                let fill_a = (env * 0.62).clamp(0.0, 0.72);
                let circle = Path::circle(Point::new(cx, cy), r);
                frame.fill(
                    &circle,
                    Color {
                        a: fill_a * 0.42,
                        ..self.c.accent_mint
                    },
                );
                frame.stroke(
                    &circle,
                    Stroke::default()
                        .with_color(Color {
                            a: (env * 0.95).clamp(0.0, 1.0),
                            ..self.c.ring_white
                        })
                        .with_width(14.0 * env + 3.0),
                );
                if r > 36.0 {
                    let inner = Path::circle(Point::new(cx, cy), r - 24.0);
                    frame.stroke(
                        &inner,
                        Stroke::default()
                            .with_color(Color {
                                a: (env * 0.85).clamp(0.0, 1.0),
                                ..self.c.accent_cyan
                            })
                            .with_width(6.0 * env + 1.5),
                    );
                }
            }
            TransitionStyle::Star => {
                let r = (self.t * diag * 1.45).max(4.0);
                let rot = self.t * 1.65;
                let s_big = star_path(cx, cy, r, r * 0.44, rot);
                frame.fill(
                    &s_big,
                    Color {
                        a: (env * 0.52).clamp(0.0, 0.65),
                        ..self.c.accent_mint
                    },
                );
                frame.stroke(
                    &s_big,
                    Stroke::default()
                        .with_color(Color {
                            a: env.clamp(0.0, 1.0),
                            ..self.c.ring_white
                        })
                        .with_width(8.0 * env + 2.0),
                );
                let s_mid = star_path(cx, cy, r * 0.68, r * 0.30, -rot * 0.7);
                frame.stroke(
                    &s_mid,
                    Stroke::default()
                        .with_color(Color {
                            a: (env * 0.85).clamp(0.0, 1.0),
                            ..self.c.accent_cyan
                        })
                        .with_width(4.0 * env + 1.5),
                );
            }
            TransitionStyle::Ring => {
                for i in 0..4 {
                    let shift = (self.t - (i as f32) * 0.10).clamp(0.0, 1.0);
                    if shift <= 0.001 {
                        continue;
                    }
                    let a = ((1.0 - shift) * 0.92).clamp(0.0, 1.0);
                    let r = shift * diag * 1.25;
                    let col = if i % 2 == 0 {
                        self.c.accent_mint
                    } else {
                        self.c.ring_white
                    };
                    frame.stroke(
                        &Path::circle(Point::new(cx, cy), r),
                        Stroke::default()
                            .with_color(Color { a, ..col })
                            .with_width((16.0 - (i as f32) * 3.0) * a + 2.0),
                    );
                }
            }
            TransitionStyle::Blocks => {
                let cols = 12usize;
                let rows = 7usize;
                let bw = w / (cols as f32);
                let bh = h / (rows as f32);
                for r in 0..rows {
                    for c_i in 0..cols {
                        let diag_pos = ((r + c_i) as f32) / ((cols + rows - 2) as f32);
                        let local = ((self.t * 1.65) - diag_pos * 0.65).clamp(0.0, 1.0);
                        let b_env = wave_envelope(local);
                        if b_env < 0.02 {
                            continue;
                        }
                        let scale = 0.25 + b_env * 0.78;
                        let tw = bw * scale;
                        let th = bh * scale;
                        let tx = (c_i as f32) * bw + (bw - tw) * 0.5;
                        let ty = (r as f32) * bh + (bh - th) * 0.5;
                        let col = mix_col(
                            self.c.surface,
                            self.c.accent_mint,
                            ((r + c_i) % 3) as f32 * 0.35,
                        );
                        let tile = Path::rounded_rectangle(
                            Point::new(tx, ty),
                            Size::new(tw, th),
                            10.0.into(),
                        );
                        frame.fill(
                            &tile,
                            Color {
                                a: (b_env * 0.72).clamp(0.0, 0.80),
                                ..col
                            },
                        );
                        frame.stroke(
                            &tile,
                            Stroke::default()
                                .with_color(Color {
                                    a: (b_env * 0.55).clamp(0.0, 0.8),
                                    ..self.c.ring_white
                                })
                                .with_width(1.6),
                        );
                    }
                }
            }
            TransitionStyle::Flash => {
                let a = (env * 0.68).clamp(0.0, 0.75);
                frame.fill_rectangle(
                    Point::ORIGIN,
                    bounds.size(),
                    Color {
                        a,
                        ..mix_col(self.c.ring_white, self.c.accent_mint, 0.35)
                    },
                );
            }
            TransitionStyle::Fade => {
                let a = (env * 0.55).clamp(0.0, 0.65);
                frame.fill_rectangle(
                    Point::ORIGIN,
                    bounds.size(),
                    Color { a, ..self.c.surface },
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_styles_and_envelope_peaks_smoothly() {
        assert_eq!(TransitionStyle::from_str_lossy("star"), TransitionStyle::Star);
        assert_eq!(TransitionStyle::from_str_lossy("blocks"), TransitionStyle::Blocks);
        assert_eq!(TransitionStyle::from_str_lossy("off"), TransitionStyle::None);
        assert_eq!(TransitionStyle::from_str_lossy("unknown"), TransitionStyle::Iris);
        assert!(wave_envelope(0.0) < 0.01);
        assert!(wave_envelope(0.42) > 0.98);
        assert!(wave_envelope(1.0) < 0.01);
    }
}
