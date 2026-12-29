//! Wave E — Native 144Hz Animated Transitions (`Iris`, `Star`, `Ring`, `Blocks`, `Flash`, `Fade`),
//! Session Entrance Reveal (`SessionReveal`), and Seamless Power/Lock/Shutdown Curtain (`PowerCurtain`)
//! in active SekaiPop Dark Enamel theme colors.
//!
//! Spawns on-demand as a `Layer::Overlay` only while animating, then destroys itself back to 0 FDs!

use crate::sekai::{BOLD_FONT, MED_FONT, SekaiPalette, mix_col};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Size};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Instant;
use wibu_proto::ThemePalette;

pub const TRANSITION_SZ: (u32, u32) = (1920, 1080);
const PULSE_SECS: f32 = 0.62;
const REVEAL_SECS: f32 = 0.54;
const CURTAIN_CLOSE_SECS: f32 = 0.40;
const CURTAIN_LOCK_HOLD_SECS: f32 = 0.55;
const CURTAIN_LOCK_FADE_SECS: f32 = 0.22;
const CURTAIN_TERMINAL_TIMEOUT_SECS: f32 = 10.0;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerCurtainKind {
    Shutdown,
    Reboot,
    Firmware,
    Sleep,
    Hibernate,
    Lock,
    Logout,
}

impl PowerCurtainKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Shutdown => "Shutting down",
            Self::Reboot => "Restarting",
            Self::Firmware => "Entering UEFI setup",
            Self::Sleep => "Entering sleep",
            Self::Hibernate => "Hibernating",
            Self::Lock => "Locking session",
            Self::Logout => "Signing out",
        }
    }

    pub fn sublabel(self) -> &'static str {
        match self {
            Self::Shutdown => "WIBU-SHELL · POWERING OFF",
            Self::Reboot => "WIBU-SHELL · REBOOTING",
            Self::Firmware => "WIBU-SHELL · FIRMWARE",
            Self::Sleep => "WIBU-SHELL · SUSPEND & LOCK",
            Self::Hibernate => "WIBU-SHELL · SAVING STATE",
            Self::Lock => "WIBU-SHELL · SESSION LOCK",
            Self::Logout => "WIBU-SHELL · RETURNING TO LOGIN",
        }
    }

    /// Terminal actions keep the dark-enamel curtain opaque until Plymouth/SDDM takes over.
    pub fn holds_until_exit(self) -> bool {
        matches!(self, Self::Shutdown | Self::Reboot | Self::Firmware | Self::Logout)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionStep {
    Continue,
    ExecutePower {
        kind: PowerCurtainKind,
        lock_style: Option<String>,
    },
    Finished,
}

#[derive(Debug, Clone)]
enum TransitionMode {
    Idle,
    Pulse {
        style: TransitionStyle,
        started_at: Instant,
    },
    SessionReveal {
        style: TransitionStyle,
        started_at: Instant,
    },
    PowerCurtain {
        kind: PowerCurtainKind,
        style: TransitionStyle,
        started_at: Instant,
        executed: bool,
        lock_style: Option<String>,
    },
    WallpaperCine {
        wallpaper_name: String,
        shader_label: String,
        duration_secs: f32,
        started_at: Instant,
    },
}

pub struct TransitionFxState {
    pub style: TransitionStyle,
    pub reduced_motion: bool,
    mode: TransitionMode,
    pub progress: f32,
    elapsed_secs: f32,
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
            reduced_motion: false,
            mode: TransitionMode::Idle,
            progress: 0.0,
            elapsed_secs: 0.0,
        }
    }

    pub fn trigger(&mut self, style: TransitionStyle) -> bool {
        if self.reduced_motion || style == TransitionStyle::None {
            self.mode = TransitionMode::Idle;
            self.progress = 0.0;
            self.elapsed_secs = 0.0;
            return false;
        }
        self.style = style;
        self.mode = TransitionMode::Pulse {
            style,
            started_at: Instant::now(),
        };
        self.progress = 0.0;
        self.elapsed_secs = 0.0;
        true
    }

    pub fn trigger_session_reveal(&mut self, style: TransitionStyle) -> bool {
        if self.reduced_motion {
            self.mode = TransitionMode::Idle;
            self.progress = 0.0;
            self.elapsed_secs = 0.0;
            return false;
        }
        let effective = if style == TransitionStyle::None {
            TransitionStyle::Fade
        } else {
            style
        };
        self.style = effective;
        self.mode = TransitionMode::SessionReveal {
            style: effective,
            started_at: Instant::now(),
        };
        self.progress = 0.0;
        self.elapsed_secs = 0.0;
        true
    }

    pub fn trigger_power_curtain(
        &mut self,
        kind: PowerCurtainKind,
        style: TransitionStyle,
        lock_style: Option<String>,
    ) -> bool {
        let effective = if self.reduced_motion || style == TransitionStyle::None {
            TransitionStyle::Fade
        } else {
            style
        };
        self.style = effective;
        self.mode = TransitionMode::PowerCurtain {
            kind,
            style: effective,
            started_at: Instant::now(),
            executed: false,
            lock_style,
        };
        self.progress = 0.0;
        self.elapsed_secs = 0.0;
        true
    }

    pub fn trigger_wallpaper_cine(
        &mut self,
        wallpaper_name: String,
        shader_label: String,
        duration_ms: u32,
    ) -> bool {
        if self.reduced_motion || self.is_power_curtain() {
            return false;
        }
        let duration_secs = ((duration_ms as f32) / 1000.0 + 0.72).clamp(1.35, 2.35);
        self.mode = TransitionMode::WallpaperCine {
            wallpaper_name,
            shader_label,
            duration_secs,
            started_at: Instant::now(),
        };
        self.progress = 0.0;
        self.elapsed_secs = 0.0;
        true
    }

    pub fn is_power_curtain(&self) -> bool {
        matches!(self.mode, TransitionMode::PowerCurtain { .. })
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.mode, TransitionMode::Idle)
    }

    /// Advances animation and returns lifecycle events (`ExecutePower` / `Finished`).
    pub fn step_detailed(&mut self, now: Instant) -> TransitionStep {
        match &mut self.mode {
            TransitionMode::Idle => TransitionStep::Continue,
            TransitionMode::Pulse { started_at, .. } => {
                let elapsed = now.saturating_duration_since(*started_at).as_secs_f32();
                self.elapsed_secs = elapsed;
                let t = (elapsed / PULSE_SECS).clamp(0.0, 1.0);
                self.progress = t;
                if t >= 1.0 {
                    self.mode = TransitionMode::Idle;
                    self.progress = 0.0;
                    TransitionStep::Finished
                } else {
                    TransitionStep::Continue
                }
            }
            TransitionMode::SessionReveal { started_at, .. } => {
                let elapsed = now.saturating_duration_since(*started_at).as_secs_f32();
                self.elapsed_secs = elapsed;
                let t = (elapsed / REVEAL_SECS).clamp(0.0, 1.0);
                self.progress = t;
                if t >= 1.0 {
                    self.mode = TransitionMode::Idle;
                    self.progress = 0.0;
                    TransitionStep::Finished
                } else {
                    TransitionStep::Continue
                }
            }
            TransitionMode::WallpaperCine {
                duration_secs,
                started_at,
                ..
            } => {
                let elapsed = now.saturating_duration_since(*started_at).as_secs_f32();
                self.elapsed_secs = elapsed;
                let t = (elapsed / (*duration_secs).max(0.5)).clamp(0.0, 1.0);
                self.progress = t;
                if t >= 1.0 {
                    self.mode = TransitionMode::Idle;
                    self.progress = 0.0;
                    TransitionStep::Finished
                } else {
                    TransitionStep::Continue
                }
            }
            TransitionMode::PowerCurtain {
                kind,
                started_at,
                executed,
                lock_style,
                ..
            } => {
                let elapsed = now.saturating_duration_since(*started_at).as_secs_f32();
                self.elapsed_secs = elapsed;
                let close_t = (elapsed / CURTAIN_CLOSE_SECS).clamp(0.0, 1.0);
                self.progress = close_t;

                if !*executed && close_t >= 1.0 {
                    *executed = true;
                    return TransitionStep::ExecutePower {
                        kind: *kind,
                        lock_style: lock_style.clone(),
                    };
                }

                if kind.holds_until_exit() {
                    if elapsed >= CURTAIN_TERMINAL_TIMEOUT_SECS {
                        self.mode = TransitionMode::Idle;
                        self.progress = 0.0;
                        return TransitionStep::Finished;
                    }
                    TransitionStep::Continue
                } else {
                    let total = CURTAIN_CLOSE_SECS + CURTAIN_LOCK_HOLD_SECS + CURTAIN_LOCK_FADE_SECS;
                    if elapsed >= total {
                        self.mode = TransitionMode::Idle;
                        self.progress = 0.0;
                        TransitionStep::Finished
                    } else {
                        TransitionStep::Continue
                    }
                }
            }
        }
    }

    /// Backwards-compatible step wrapper returning `true` when finished.
    #[allow(dead_code)]
    pub fn step(&mut self, now: Instant) -> bool {
        matches!(self.step_detailed(now), TransitionStep::Finished)
    }

    pub fn view<'a, M: 'a>(&'a self, palette: &ThemePalette) -> Element<'a, M> {
        let (render_mode, cine_meta) = match &self.mode {
            TransitionMode::Idle => (RenderMode::Pulse(self.style), None),
            TransitionMode::Pulse { style, .. } => (RenderMode::Pulse(*style), None),
            TransitionMode::SessionReveal { style, .. } => (RenderMode::SessionReveal(*style), None),
            TransitionMode::PowerCurtain { kind, style, .. } => (
                RenderMode::PowerCurtain {
                    kind: *kind,
                    style: *style,
                    elapsed: self.elapsed_secs,
                },
                None,
            ),
            TransitionMode::WallpaperCine {
                wallpaper_name,
                shader_label,
                duration_secs,
                ..
            } => (
                RenderMode::WallpaperCine {
                    elapsed: self.elapsed_secs,
                    duration_secs: *duration_secs,
                },
                Some((wallpaper_name.clone(), shader_label.clone())),
            ),
        };
        Canvas::new(TransitionCanvas {
            render_mode,
            cine_meta,
            t: self.progress,
            c: SekaiPalette::from_theme(palette),
            bg_hex: palette.bg.clone(),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

#[derive(Debug, Clone, Copy)]
enum RenderMode {
    Pulse(TransitionStyle),
    SessionReveal(TransitionStyle),
    PowerCurtain {
        kind: PowerCurtainKind,
        style: TransitionStyle,
        elapsed: f32,
    },
    WallpaperCine {
        elapsed: f32,
        duration_secs: f32,
    },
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

fn ease_out_cubic(t: f32) -> f32 {
    let x = 1.0 - t.clamp(0.0, 1.0);
    1.0 - x * x * x
}

fn ease_in_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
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

fn diamond_path(cx: f32, cy: f32, r: f32) -> Path {
    Path::new(|b| {
        b.move_to(Point::new(cx, cy - r));
        b.line_to(Point::new(cx + r, cy));
        b.line_to(Point::new(cx, cy + r));
        b.line_to(Point::new(cx - r, cy));
        b.close();
    })
}

fn four_point_sparkle(cx: f32, cy: f32, r: f32) -> Path {
    Path::new(|b| {
        b.move_to(Point::new(cx, cy - r));
        b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx + r, cy));
        b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx, cy + r));
        b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx - r, cy));
        b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx, cy - r));
        b.close();
    })
}

/// Draws the signature 3-layer SekaiPop Diamond Crest + animated orbit rings matching Plymouth & SDDM.
fn draw_sekai_crest(
    frame: &mut Frame,
    cx: f32,
    cy: f32,
    scale: f32,
    alpha: f32,
    phase: f32,
    c: &SekaiPalette,
) {
    if alpha <= 0.01 || scale <= 0.05 {
        return;
    }
    let outer_r = 46.0 * scale;
    let ring_r = 40.0 * scale;
    let core_r = 32.0 * scale;

    // Rotating subtle orbit halo (2 arcs)
    let halo_r = 66.0 * scale;
    for i in 0..2 {
        let base_ang = phase * 1.4 + (i as f32) * std::f32::consts::PI;
        let arc = Path::new(|b| {
            let steps = 18usize;
            for s in 0..=steps {
                let a = base_ang + (s as f32 / steps as f32) * 1.35;
                let p = Point::new(cx + a.cos() * halo_r, cy + a.sin() * halo_r);
                if s == 0 {
                    b.move_to(p);
                } else {
                    b.line_to(p);
                }
            }
        });
        let col = if i == 0 { c.accent_mint } else { c.accent_cyan };
        frame.stroke(
            &arc,
            Stroke::default()
                .with_color(Color { a: 0.72 * alpha, ..col })
                .with_width(3.0 * scale),
        );
    }

    // Hard offset drop shadow (SekaiPop zero-blur shadow)
    frame.fill(
        &diamond_path(cx + 3.0 * scale, cy + 5.5 * scale, outer_r),
        Color {
            a: 0.85 * alpha,
            ..c.line_shadow
        },
    );
    // Layer 1: Dark outer ink rim
    frame.fill(
        &diamond_path(cx, cy, outer_r),
        Color { a: alpha, ..c.line },
    );
    // Layer 2: Crisp white inner sticker ring
    frame.fill(
        &diamond_path(cx, cy, ring_r),
        Color {
            a: alpha,
            ..c.ring_white
        },
    );
    // Layer 3: Accent enamel core
    let core = diamond_path(cx, cy, core_r);
    frame.fill(
        &core,
        Color {
            a: alpha,
            ..mix_col(c.accent_mint, c.accent_cyan, 0.50)
        },
    );
    // Inner recessed dark diamond mark
    frame.fill(
        &diamond_path(cx, cy, 13.0 * scale),
        Color {
            a: alpha,
            ..c.chip_fill
        },
    );
    frame.fill(
        &diamond_path(cx, cy, 5.5 * scale),
        Color {
            a: alpha,
            ..c.ring_white
        },
    );

    // 4-point orbiting sparkles
    let sp_pts: [(f32, f32, f32, f32); 4] = [
        (-78.0, -54.0, 11.0, 0.0),
        (82.0, -42.0, 9.0, 1.7),
        (72.0, 56.0, 12.0, 3.1),
        (-68.0, 48.0, 8.5, 4.6),
    ];
    for (idx, (dx, dy, rad, off)) in sp_pts.iter().enumerate() {
        let pulse = 0.45 + 0.55 * ((phase * 2.2 + off).sin() * 0.5 + 0.5);
        let col = if idx % 2 == 0 {
            c.accent_mint
        } else {
            c.ring_white
        };
        frame.fill(
            &four_point_sparkle(cx + dx * scale, cy + dy * scale, rad * scale * pulse),
            Color {
                a: 0.85 * alpha * pulse,
                ..col
            },
        );
    }
}

struct TransitionCanvas {
    render_mode: RenderMode,
    cine_meta: Option<(String, String)>,
    t: f32,
    c: SekaiPalette,
    bg_hex: String,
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

        match self.render_mode {
            RenderMode::Pulse(style) => {
                let env = wave_envelope(self.t);
                draw_style_wave(&mut frame, style, self.t, env, w, h, cx, cy, diag, &self.c);
            }
            RenderMode::SessionReveal(style) => {
                // Smooth curtain reveal from SDDM into Niri desktop:
                // subtle enamel sheen fades out while crisp double iris/ring sweeps outward.
                let inv = (1.0 - ease_out_cubic(self.t)).clamp(0.0, 1.0);
                let deep = crate::theme::hex_color(&self.bg_hex);
                frame.fill_rectangle(
                    Point::ORIGIN,
                    bounds.size(),
                    Color {
                        a: inv * 0.36,
                        ..deep
                    },
                );
                let sweep_env = ((1.0 - self.t).powf(1.35) * 0.95).clamp(0.0, 1.0);
                draw_style_wave(&mut frame, style, self.t, sweep_env, w, h, cx, cy, diag, &self.c);
            }
            RenderMode::WallpaperCine {
                elapsed,
                duration_secs,
            } => {
                // Non-blocking cinema framing around skwd-wall-vk's full-screen 144Hz Vulkan shader:
                // 1. Subtle twin prismatic perimeter border shimmer (never covers center wallpaper!)
                let wave_t = (elapsed / 0.85).clamp(0.0, 1.0);
                let frame_env = wave_envelope(wave_t);
                if frame_env > 0.02 {
                    let inset = 8.0;
                    let rim = Path::rounded_rectangle(
                        Point::new(inset, inset),
                        Size::new((w - inset * 2.0).max(10.0), (h - inset * 2.0).max(10.0)),
                        18.0.into(),
                    );
                    frame.stroke(
                        &rim,
                        Stroke::default()
                            .with_color(Color {
                                a: 0.62 * frame_env,
                                ..self.c.accent_mint
                            })
                            .with_width(4.5 * frame_env + 1.2),
                    );
                    let inner_rim = Path::rounded_rectangle(
                        Point::new(inset + 4.0, inset + 4.0),
                        Size::new(
                            (w - (inset + 4.0) * 2.0).max(10.0),
                            (h - (inset + 4.0) * 2.0).max(10.0),
                        ),
                        15.0.into(),
                    );
                    frame.stroke(
                        &inner_rim,
                        Stroke::default()
                            .with_color(Color {
                                a: 0.72 * frame_env,
                                ..self.c.ring_white
                            })
                            .with_width(1.8 * frame_env + 0.6),
                    );

                    // Whisper-thin transparent double ripple ring (frames shader without obscuring it)
                    let r1 = (ease_out_cubic(wave_t) * diag * 1.15).max(8.0);
                    frame.stroke(
                        &Path::circle(Point::new(cx, cy), r1),
                        Stroke::default()
                            .with_color(Color {
                                a: 0.50 * frame_env,
                                ..self.c.ring_white
                            })
                            .with_width(3.0 * frame_env + 0.8),
                    );
                    if r1 > 28.0 {
                        frame.stroke(
                            &Path::circle(Point::new(cx, cy), r1 - 18.0),
                            Stroke::default()
                                .with_color(Color {
                                    a: 0.42 * frame_env,
                                    ..self.c.accent_cyan
                                })
                                .with_width(2.0 * frame_env + 0.6),
                        );
                    }

                    // 4-corner twinkling SekaiPop 4-point sparkles
                    let corners = [
                        (38.0, 74.0, 12.0, 0.0),
                        (w - 38.0, 74.0, 10.5, 1.4),
                        (38.0, h - 38.0, 10.0, 2.7),
                        (w - 38.0, h - 38.0, 12.0, 4.1),
                    ];
                    for (idx, (sx, sy, rad, ph)) in corners.iter().enumerate() {
                        let pulse = 0.55 + 0.45 * ((elapsed * 6.5 + ph).sin() * 0.5 + 0.5);
                        let col = if idx.is_multiple_of(2) {
                            self.c.accent_mint
                        } else {
                            self.c.ring_white
                        };
                        frame.fill(
                            &four_point_sparkle(*sx, *sy, rad * frame_env * pulse),
                            Color {
                                a: 0.85 * frame_env * pulse,
                                ..col
                            },
                        );
                    }
                }

                // 2. Sleek Top-Center SekaiPop Cinema Banner Pill (below Top Bar)
                let in_k = ease_out_cubic((elapsed / 0.28).clamp(0.0, 1.0));
                let out_start = (duration_secs - 0.28).max(0.45);
                let out_k = if elapsed > out_start {
                    1.0 - ease_in_out_cubic(((elapsed - out_start) / 0.28).clamp(0.0, 1.0))
                } else {
                    1.0
                };
                let pill_a = (in_k * out_k).clamp(0.0, 1.0);
                if pill_a > 0.02
                    && let Some((wall_name, shader_lbl)) = &self.cine_meta
                {
                    let chip_ink = mix_col(self.c.ring_white, Color::WHITE, 0.78);
                    let display_name: String = wall_name.chars().take(24).collect();
                    let pill_w = (230.0
                        + (display_name.chars().count() as f32) * 7.2
                        + (shader_lbl.chars().count() as f32) * 6.2)
                        .clamp(310.0, 560.0);
                    let pill_h = 44.0;
                    let px = cx - pill_w * 0.5;
                    let py = 62.0 - (1.0 - in_k) * 28.0 - (1.0 - out_k) * 22.0;

                    // Hard offset shadow
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(px, py + 4.5),
                            Size::new(pill_w, pill_h),
                            16.0.into(),
                        ),
                        Color {
                            a: 0.82 * pill_a,
                            ..self.c.line_shadow
                        },
                    );
                    // Outer dark enamel rim
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(px - 2.0, py - 2.0),
                            Size::new(pill_w + 4.0, pill_h + 4.0),
                            18.0.into(),
                        ),
                        Color {
                            a: pill_a,
                            ..self.c.line
                        },
                    );
                    // Enamel body + crisp white inner ring
                    let pill_path = Path::rounded_rectangle(
                        Point::new(px, py),
                        Size::new(pill_w, pill_h),
                        16.0.into(),
                    );
                    frame.fill(
                        &pill_path,
                        Color {
                            a: 0.96 * pill_a,
                            ..self.c.surface
                        },
                    );
                    frame.stroke(
                        &pill_path,
                        Stroke::default()
                            .with_color(Color {
                                a: pill_a,
                                ..self.c.ring_white
                            })
                            .with_width(2.0),
                    );

                    // Left: 3 live palette swatch dots
                    let dots = [self.c.accent_mint, self.c.accent_cyan, self.c.accent_alt];
                    for (di, col) in dots.iter().enumerate() {
                        let dx = px + 22.0 + (di as f32) * 14.0;
                        let dy = py + pill_h * 0.5;
                        frame.fill(
                            &Path::circle(Point::new(dx, dy), 5.2),
                            Color { a: pill_a, ..*col },
                        );
                        frame.stroke(
                            &Path::circle(Point::new(dx, dy), 5.2),
                            Stroke::default()
                                .with_color(Color {
                                    a: 0.9 * pill_a,
                                    ..self.c.line
                                })
                                .with_width(1.2),
                        );
                    }

                    // Middle: Wallpaper filename
                    frame.fill_text(canvas::Text {
                        content: display_name,
                        position: Point::new(px + 66.0, py + pill_h * 0.5),
                        color: Color {
                            a: pill_a,
                            ..self.c.ink
                        },
                        size: 13.0.into(),
                        font: BOLD_FONT,
                        align_x: iced::alignment::Horizontal::Left.into(),
                        align_y: iced::alignment::Vertical::Center,
                        ..Default::default()
                    });

                    // Right: Shader badge chip
                    let badge_txt = format!("✦ {shader_lbl}");
                    let badge_w = ((badge_txt.chars().count() as f32) * 6.4 + 22.0).clamp(92.0, 170.0);
                    let badge_h = 26.0;
                    let bx = px + pill_w - badge_w - 10.0;
                    let by = py + (pill_h - badge_h) * 0.5;
                    let bp = Path::rounded_rectangle(
                        Point::new(bx, by),
                        Size::new(badge_w, badge_h),
                        10.0.into(),
                    );
                    frame.fill(
                        &bp,
                        Color {
                            a: pill_a,
                            ..self.c.chip_fill
                        },
                    );
                    frame.stroke(
                        &bp,
                        Stroke::default()
                            .with_color(Color {
                                a: 0.85 * pill_a,
                                ..self.c.ring_white
                            })
                            .with_width(1.2),
                    );
                    frame.fill_text(canvas::Text {
                        content: badge_txt,
                        position: Point::new(bx + badge_w * 0.5, by + badge_h * 0.5),
                        color: Color {
                            a: pill_a,
                            ..chip_ink
                        },
                        size: 10.2.into(),
                        font: BOLD_FONT,
                        align_x: iced::alignment::Horizontal::Center.into(),
                        align_y: iced::alignment::Vertical::Center,
                        ..Default::default()
                    });
                }
            }
            RenderMode::PowerCurtain {
                kind,
                style,
                elapsed,
            } => {
                let close_k = ease_in_out_cubic((elapsed / CURTAIN_CLOSE_SECS).clamp(0.0, 1.0));
                let out_alpha = if kind.holds_until_exit() {
                    1.0
                } else {
                    let fade_start = CURTAIN_CLOSE_SECS + CURTAIN_LOCK_HOLD_SECS;
                    if elapsed > fade_start {
                        (1.0 - ((elapsed - fade_start) / CURTAIN_LOCK_FADE_SECS).clamp(0.0, 1.0))
                            .powi(2)
                    } else {
                        1.0
                    }
                };
                let deep = crate::theme::hex_color(&self.bg_hex);
                let bg_alpha = (close_k * out_alpha).clamp(0.0, 1.0);

                // Solid dark-enamel canvas matching Plymouth `#11141b` / active `bg`
                frame.fill_rectangle(
                    Point::ORIGIN,
                    bounds.size(),
                    Color { a: bg_alpha, ..deep },
                );

                // Subtle SekaiPop halftone dot-field on the curtain
                if bg_alpha > 0.25 {
                    let step = 36.0;
                    let dot_col = Color {
                        a: 0.07 * bg_alpha,
                        ..self.c.accent_mint
                    };
                    let mut y = 18.0;
                    let mut row_i = 0usize;
                    while y < h {
                        let x_off = if row_i.is_multiple_of(2) { 18.0 } else { 36.0 };
                        let mut x = x_off;
                        while x < w {
                            frame.fill(&Path::circle(Point::new(x, y), 1.5), dot_col);
                            x += step;
                        }
                        y += step * 0.866;
                        row_i += 1;
                    }
                }

                // Closing style accent ring/sweep during the entrance phase
                if close_k < 0.98 {
                    let closing_env = (1.0 - (close_k - 0.5).abs() * 2.0).clamp(0.0, 1.0);
                    draw_style_wave(
                        &mut frame,
                        style,
                        1.0 - close_k,
                        closing_env * out_alpha,
                        w,
                        h,
                        cx,
                        cy,
                        diag,
                        &self.c,
                    );
                }

                // Centered 3-layer SekaiPop Diamond Crest + Enamel Action Pill (matches Plymouth!)
                let crest_k = ease_out_cubic(((elapsed - 0.12) / 0.28).clamp(0.0, 1.0));
                let crest_alpha = (crest_k * out_alpha).clamp(0.0, 1.0);
                let crest_scale = 0.72 + 0.28 * crest_k;
                draw_sekai_crest(
                    &mut frame,
                    cx,
                    cy - 34.0,
                    crest_scale,
                    crest_alpha,
                    elapsed,
                    &self.c,
                );

                if crest_alpha > 0.05 {
                    let pill_w = 340.0;
                    let pill_h = 56.0;
                    let px = cx - pill_w * 0.5;
                    let py = cy + 68.0 + (1.0 - crest_k) * 14.0;
                    // Hard offset shadow
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(px, py + 4.5),
                            Size::new(pill_w, pill_h),
                            18.0.into(),
                        ),
                        Color {
                            a: 0.85 * crest_alpha,
                            ..self.c.line_shadow
                        },
                    );
                    // Outer dark ink rim
                    frame.fill(
                        &Path::rounded_rectangle(
                            Point::new(px - 2.0, py - 2.0),
                            Size::new(pill_w + 4.0, pill_h + 4.0),
                            20.0.into(),
                        ),
                        Color {
                            a: crest_alpha,
                            ..self.c.line
                        },
                    );
                    // Enamel card body + crisp white inner ring
                    let pill = Path::rounded_rectangle(
                        Point::new(px, py),
                        Size::new(pill_w, pill_h),
                        18.0.into(),
                    );
                    frame.fill(
                        &pill,
                        Color {
                            a: 0.96 * crest_alpha,
                            ..self.c.surface
                        },
                    );
                    frame.stroke(
                        &pill,
                        Stroke::default()
                            .with_color(Color {
                                a: crest_alpha,
                                ..self.c.ring_white
                            })
                            .with_width(2.0),
                    );
                    frame.fill_text(canvas::Text {
                        content: kind.label().to_string(),
                        position: Point::new(cx, py + 21.0),
                        color: Color {
                            a: crest_alpha,
                            ..self.c.ink
                        },
                        size: 18.0.into(),
                        font: BOLD_FONT,
                        align_x: iced::alignment::Horizontal::Center.into(),
                        align_y: iced::alignment::Vertical::Center,
                        ..Default::default()
                    });
                    frame.fill_text(canvas::Text {
                        content: kind.sublabel().to_string(),
                        position: Point::new(cx, py + 41.0),
                        color: Color {
                            a: 0.78 * crest_alpha,
                            ..self.c.accent_mint
                        },
                        size: 10.5.into(),
                        font: MED_FONT,
                        align_x: iced::alignment::Horizontal::Center.into(),
                        align_y: iced::alignment::Vertical::Center,
                        ..Default::default()
                    });
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_style_wave(
    frame: &mut Frame,
    style: TransitionStyle,
    t: f32,
    env: f32,
    w: f32,
    h: f32,
    cx: f32,
    cy: f32,
    diag: f32,
    c: &SekaiPalette,
) {
    match style {
        TransitionStyle::None => {}
        TransitionStyle::Iris => {
            let r = (t * diag * 1.15).max(1.0);
            let fill_a = (env * 0.56).clamp(0.0, 0.70);
            let circle = Path::circle(Point::new(cx, cy), r);
            frame.fill(
                &circle,
                Color {
                    a: fill_a * 0.36,
                    ..c.accent_mint
                },
            );
            frame.stroke(
                &circle,
                Stroke::default()
                    .with_color(Color {
                        a: (env * 0.95).clamp(0.0, 1.0),
                        ..c.ring_white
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
                            ..c.accent_cyan
                        })
                        .with_width(6.0 * env + 1.5),
                );
            }
        }
        TransitionStyle::Star => {
            let r = (t * diag * 1.45).max(4.0);
            let rot = t * 1.65;
            let s_big = star_path(cx, cy, r, r * 0.44, rot);
            frame.fill(
                &s_big,
                Color {
                    a: (env * 0.50).clamp(0.0, 0.65),
                    ..c.accent_mint
                },
            );
            frame.stroke(
                &s_big,
                Stroke::default()
                    .with_color(Color {
                        a: env.clamp(0.0, 1.0),
                        ..c.ring_white
                    })
                    .with_width(8.0 * env + 2.0),
            );
            let s_mid = star_path(cx, cy, r * 0.68, r * 0.30, -rot * 0.7);
            frame.stroke(
                &s_mid,
                Stroke::default()
                    .with_color(Color {
                        a: (env * 0.85).clamp(0.0, 1.0),
                        ..c.accent_cyan
                    })
                    .with_width(4.0 * env + 1.5),
            );
        }
        TransitionStyle::Ring => {
            for i in 0..4 {
                let shift = (t - (i as f32) * 0.10).clamp(0.0, 1.0);
                if shift <= 0.001 {
                    continue;
                }
                let a = ((1.0 - shift) * 0.92 * env.max(0.25)).clamp(0.0, 1.0);
                let r = shift * diag * 1.25;
                let col = if i % 2 == 0 {
                    c.accent_mint
                } else {
                    c.ring_white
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
                    let local = ((t * 1.65) - diag_pos * 0.65).clamp(0.0, 1.0);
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
                        c.surface,
                        c.accent_mint,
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
                                ..c.ring_white
                            })
                            .with_width(1.6),
                    );
                }
            }
        }
        TransitionStyle::Flash => {
            let a = (env * 0.62).clamp(0.0, 0.75);
            frame.fill_rectangle(
                Point::ORIGIN,
                Size::new(w, h),
                Color {
                    a,
                    ..mix_col(c.ring_white, c.accent_mint, 0.35)
                },
            );
        }
        TransitionStyle::Fade => {
            let a = (env * 0.55).clamp(0.0, 0.65);
            frame.fill_rectangle(
                Point::ORIGIN,
                Size::new(w, h),
                Color { a, ..c.surface },
            );
        }
    }
}

/// Smoothly interpolates every hex color token between two `ThemePalette` states
/// so Bar, Dock, Widgets, and Popups crossfade seamlessly during wallpaper & theme switches!
pub fn lerp_palette(from: &ThemePalette, to: &ThemePalette, raw_t: f32) -> ThemePalette {
    let t = ease_out_cubic(raw_t);
    if t <= 0.001 {
        return from.clone();
    }
    if t >= 0.999 {
        return to.clone();
    }
    let lerp_hex = |a: &str, b: &str| -> String {
        let ca = crate::theme::hex_color(a);
        let cb = crate::theme::hex_color(b);
        let m = mix_col(ca, cb, t);
        format!(
            "#{:02x}{:02x}{:02x}",
            (m.r * 255.0).round().clamp(0.0, 255.0) as u8,
            (m.g * 255.0).round().clamp(0.0, 255.0) as u8,
            (m.b * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    };
    ThemePalette {
        bg: lerp_hex(&from.bg, &to.bg),
        surface: lerp_hex(&from.surface, &to.surface),
        surface_mid: lerp_hex(&from.surface_mid, &to.surface_mid),
        surface_high: lerp_hex(&from.surface_high, &to.surface_high),
        fg: lerp_hex(&from.fg, &to.fg),
        muted: lerp_hex(&from.muted, &to.muted),
        muted_hi: lerp_hex(&from.muted_hi, &to.muted_hi),
        border: lerp_hex(&from.border, &to.border),
        primary: lerp_hex(&from.primary, &to.primary),
        on_primary: lerp_hex(&from.on_primary, &to.on_primary),
        primary_cont: lerp_hex(&from.primary_cont, &to.primary_cont),
        secondary: lerp_hex(&from.secondary, &to.secondary),
        secondary_cont: lerp_hex(&from.secondary_cont, &to.secondary_cont),
        tertiary: lerp_hex(&from.tertiary, &to.tertiary),
        red: lerp_hex(&from.red, &to.red),
        green: lerp_hex(&from.green, &to.green),
        yellow: lerp_hex(&from.yellow, &to.yellow),
        blue: lerp_hex(&from.blue, &to.blue),
        magenta: lerp_hex(&from.magenta, &to.magenta),
        cyan: lerp_hex(&from.cyan, &to.cyan),
        sticker_border: lerp_hex(&from.sticker_border, &to.sticker_border),
        sticker_shadow: lerp_hex(&from.sticker_shadow, &to.sticker_shadow),
        deep: lerp_hex(&from.deep, &to.deep),
        light_surface: lerp_hex(&from.light_surface, &to.light_surface),
        light_surface_var: lerp_hex(&from.light_surface_var, &to.light_surface_var),
        light_accent: lerp_hex(&from.light_accent, &to.light_accent),
        is_dark: to.is_dark,
        theme_mode: to.theme_mode.clone(),
        theme_preset: to.theme_preset.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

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

    #[test]
    fn power_curtain_executes_once_and_lock_dismisses_cleanly() {
        let mut fx = TransitionFxState::new();
        assert!(fx.trigger_power_curtain(PowerCurtainKind::Lock, TransitionStyle::Iris, None));
        let now = Instant::now();
        assert_eq!(fx.step_detailed(now), TransitionStep::Continue);
        let at_exec = now + Duration::from_millis(450);
        assert_eq!(
            fx.step_detailed(at_exec),
            TransitionStep::ExecutePower {
                kind: PowerCurtainKind::Lock,
                lock_style: None,
            }
        );
        // Second step does not re-execute
        assert_eq!(
            fx.step_detailed(at_exec + Duration::from_millis(50)),
            TransitionStep::Continue
        );
        // Dismisses after hold + fade
        assert_eq!(
            fx.step_detailed(now + Duration::from_millis(1400)),
            TransitionStep::Finished
        );
        assert!(!fx.is_active());
    }

    #[test]
    fn session_reveal_finishes_cleanly() {
        let mut fx = TransitionFxState::new();
        assert!(fx.trigger_session_reveal(TransitionStyle::Iris));
        let now = Instant::now();
        assert_eq!(fx.step_detailed(now + Duration::from_millis(100)), TransitionStep::Continue);
        assert_eq!(fx.step_detailed(now + Duration::from_millis(700)), TransitionStep::Finished);
        assert!(!fx.is_active());
    }

    #[test]
    fn wallpaper_cine_and_palette_lerp_work_cleanly() {
        let mut fx = TransitionFxState::new();
        assert!(fx.trigger_wallpaper_cine("ibuki".into(), "Chromatic Bloom".into(), 950));
        let now = Instant::now();
        assert_eq!(fx.step_detailed(now + Duration::from_millis(200)), TransitionStep::Continue);
        assert_eq!(fx.step_detailed(now + Duration::from_millis(2000)), TransitionStep::Finished);

        let a = ThemePalette {
            primary: "#000000".into(),
            ..Default::default()
        };
        let b = ThemePalette {
            primary: "#ffffff".into(),
            ..Default::default()
        };
        let mid = lerp_palette(&a, &b, 0.5);
        assert_ne!(mid.primary, "#000000");
        assert_ne!(mid.primary, "#ffffff");
        assert_eq!(lerp_palette(&a, &b, 1.0).primary, "#ffffff");
    }
}
