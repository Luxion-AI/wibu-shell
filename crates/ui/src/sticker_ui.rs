use crate::config::local_hm_and_date;
use crate::desktop_info::DesktopExtras;
use crate::theme::hex_color;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{button, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Shadow, Size, Vector};
use std::time::Instant;
use wibu_proto::{LaptopStatus, NiriSnapshot, ThemePalette};

#[derive(Debug, Clone, Copy)]
pub enum PowerAction {
    Lock,
    Sleep,
    Hibernate,
    Reboot,
    Shutdown,
    Firmware,
    Logout,
    Monitor,
}

#[derive(Debug, Clone)]
pub enum ViewAction {
    SetPowerMode(String),
    SetFanMode(String),
    SetKbdRgb(u8, u8, u8, u8),
    ToggleFnLock,
    SetCharge(u8, u8),
    FocusWorkspace(u64),
    FocusWindow(u64),
    Power(PowerAction),
    MediaToggle,
    RunCommand(&'static str),
    OpenLauncher,
    OpenHub,
    OpenPowerMenu,
    Close,
}

// ---------------------------------------------------------------------------
// Animated OSD state (reuses existing layer-shell surface, zero flicker/delay)
// ---------------------------------------------------------------------------

const OSD_OPEN_SECS: f32 = 0.24;
const OSD_CLOSE_SECS: f32 = 0.20;
const OSD_HIDDEN_Y: f32 = -116.0;
const OSD_ENTRY_Y: f32 = -46.0;

pub struct OsdState {
    pub title: String,
    pub target_value: Option<u8>,
    pub shown_value: f32,
    pub muted: bool,
    pub y_offset: f32,
    pub pulse: f32,
    open_pending: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    last_tick: Instant,
}

impl Default for OsdState {
    fn default() -> Self {
        Self::new()
    }
}

impl OsdState {
    pub fn new() -> Self {
        Self {
            title: "Volume".into(),
            target_value: Some(50),
            shown_value: 50.0,
            muted: false,
            y_offset: OSD_HIDDEN_Y,
            pulse: 0.0,
            open_pending: false,
            open_started: None,
            close_started: None,
            last_tick: Instant::now(),
        }
    }

    /// Triggers or seamlessly updates the OSD without closing the layer window.
    pub fn trigger(&mut self, title: String, value: Option<u8>, already_open: bool) {
        let now = Instant::now();
        let muted = value == Some(0) || title.to_ascii_lowercase().contains("mute");
        let target_num = value.unwrap_or(100) as f32;
        self.title = title;
        self.target_value = value;
        self.muted = muted;
        self.pulse = 1.0;
        self.last_tick = now;

        if already_open {
            // Re-open smoothly if we were mid-slide-out, otherwise keep locked at y=0 and lerp bar!
            if self.close_started.is_some() {
                self.close_started = None;
                self.open_pending = false;
                self.open_started = Some(now);
            }
        } else {
            self.close_started = None;
            self.open_started = None;
            self.open_pending = true;
            self.y_offset = OSD_ENTRY_Y;
            self.shown_value = target_num * 0.65;
        }
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.open_pending && self.open_started.is_none() {
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
    }

    pub fn start_close_animation(&mut self) {
        if self.close_started.is_some() {
            return;
        }
        self.open_pending = false;
        self.open_started = None;
        self.close_started = Some(Instant::now());
        self.last_tick = Instant::now();
    }

    pub fn has_active_animation(&self) -> bool {
        let target_num = self.target_value.unwrap_or(100) as f32;
        self.open_pending
            || self.open_started.is_some()
            || self.close_started.is_some()
            || self.pulse > 0.01
            || (self.shown_value - target_num).abs() > 0.25
    }

    /// Advances animations; returns `(dirty_cache, finished_close)`.
    pub fn step_animations(&mut self, now: Instant) -> (bool, bool) {
        if self.open_pending && self.open_started.is_none() {
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.04);
        self.last_tick = now;

        let prev_y = self.y_offset;
        let prev_val = self.shown_value;
        let prev_pulse = self.pulse;
        let was_moving = self.open_started.is_some() || self.close_started.is_some();

        // Smooth slanted-gauge interpolation
        let target_num = self.target_value.unwrap_or(100) as f32;
        let val_alpha = 1.0 - (-dt * 20.0).exp();
        self.shown_value += (target_num - self.shown_value) * val_alpha;
        if (self.shown_value - target_num).abs() <= 0.25 {
            self.shown_value = target_num;
        }

        // Keycap bounce decay
        self.pulse *= (-dt * 12.0).exp();
        if self.pulse <= 0.01 {
            self.pulse = 0.0;
        }

        let mut finished_close = false;
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OSD_OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            let k = 1.0 + 2.2 * inv.powi(3) + 1.2 * inv.powi(2); // ease_out_back
            self.y_offset = (1.0 - k) * OSD_ENTRY_Y;
            if t >= 1.0 {
                self.open_started = None;
                self.y_offset = 0.0;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OSD_CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * t;
            self.y_offset = k * OSD_HIDDEN_Y;
            if t >= 1.0 {
                self.close_started = None;
                finished_close = true;
            }
        } else {
            self.y_offset = 0.0;
        }

        let still_moving = self.open_started.is_some() || self.close_started.is_some();
        let changed = (self.y_offset - prev_y).abs() > 0.05
            || (self.shown_value - prev_val).abs() > 0.05
            || (self.pulse - prev_pulse).abs() > 0.005
            || (was_moving && !still_moving);

        (changed, finished_close)
    }
}

// ---------------------------------------------------------------------------
// Crisp vector icon primitives
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum VectorGlyph {
    VolumeHigh,
    VolumeMuted,
    Brightness,
    Mic,
    Apps,
    Sliders,
    Shutdown,
    Wifi { signal: u8 },
    Bluetooth,
    WeatherSun,
    WeatherCloud,
    WeatherRain,
    Calendar,
    Play,
    Pause,
    Camera,
    Eyedropper,
    Overview,
    Bolt,
}

struct VectorIconCanvas {
    glyph: VectorGlyph,
    ink: Color,
}

impl<M> canvas::Program<M> for VectorIconCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        draw_vector_glyph(
            &mut frame,
            self.glyph,
            bounds.width * 0.5,
            bounds.height * 0.5,
            bounds.width.min(bounds.height) * 0.40,
            self.ink,
        );
        vec![frame.into_geometry()]
    }
}

fn draw_vector_glyph(frame: &mut canvas::Frame, glyph: VectorGlyph, cx: f32, cy: f32, r: f32, ink: Color) {
    let st = Stroke::default()
        .with_color(ink)
        .with_width((r * 0.25).clamp(1.5, 2.6))
        .with_line_cap(canvas::LineCap::Round)
        .with_line_join(canvas::LineJoin::Round);

    match glyph {
        VectorGlyph::VolumeHigh => {
            let body = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.85, cy - r * 0.34));
                b.line_to(Point::new(cx - r * 0.34, cy - r * 0.34));
                b.line_to(Point::new(cx + r * 0.14, cy - r * 0.72));
                b.line_to(Point::new(cx + r * 0.14, cy + r * 0.72));
                b.line_to(Point::new(cx - r * 0.34, cy + r * 0.34));
                b.line_to(Point::new(cx - r * 0.85, cy + r * 0.34));
                b.close();
            });
            frame.fill(&body, ink);
            for scale in [0.46_f32, 0.82_f32] {
                let arc = Path::new(|b| {
                    b.move_to(Point::new(cx + r * (0.28 + scale * 0.34), cy - r * scale * 0.56));
                    b.quadratic_curve_to(
                        Point::new(cx + r * (0.58 + scale * 0.52), cy),
                        Point::new(cx + r * (0.28 + scale * 0.34), cy + r * scale * 0.56),
                    );
                });
                frame.stroke(&arc, st);
            }
        }
        VectorGlyph::VolumeMuted => {
            let body = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.85, cy - r * 0.34));
                b.line_to(Point::new(cx - r * 0.34, cy - r * 0.34));
                b.line_to(Point::new(cx + r * 0.1, cy - r * 0.7));
                b.line_to(Point::new(cx + r * 0.1, cy + r * 0.7));
                b.line_to(Point::new(cx - r * 0.34, cy + r * 0.34));
                b.line_to(Point::new(cx - r * 0.85, cy + r * 0.34));
                b.close();
            });
            frame.fill(&body, ink);
            let x_mark = Path::new(|b| {
                b.move_to(Point::new(cx + r * 0.35, cy - r * 0.35));
                b.line_to(Point::new(cx + r * 0.9, cy + r * 0.35));
                b.move_to(Point::new(cx + r * 0.9, cy - r * 0.35));
                b.line_to(Point::new(cx + r * 0.35, cy + r * 0.35));
            });
            frame.stroke(&x_mark, st);
        }
        VectorGlyph::Brightness => {
            frame.fill(&Path::circle(Point::new(cx, cy), r * 0.42), ink);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let ray = Path::new(|b| {
                    b.move_to(Point::new(cx + a.cos() * r * 0.65, cy + a.sin() * r * 0.65));
                    b.line_to(Point::new(cx + a.cos() * r * 0.95, cy + a.sin() * r * 0.95));
                });
                frame.stroke(&ray, st);
            }
        }
        VectorGlyph::Mic => {
            let cap = Path::rounded_rectangle(
                Point::new(cx - r * 0.28, cy - r * 0.82),
                Size::new(r * 0.56, r * 0.95),
                (r * 0.28).into(),
            );
            frame.fill(&cap, ink);
            let cradle = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.58, cy - r * 0.1));
                b.quadratic_curve_to(Point::new(cx, cy + r * 0.72), Point::new(cx + r * 0.58, cy - r * 0.1));
                b.move_to(Point::new(cx, cy + r * 0.35));
                b.line_to(Point::new(cx, cy + r * 0.82));
                b.move_to(Point::new(cx - r * 0.35, cy + r * 0.82));
                b.line_to(Point::new(cx + r * 0.35, cy + r * 0.82));
            });
            frame.stroke(&cradle, st);
        }
        VectorGlyph::Shutdown => {
            let ring = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.48, cy - r * 0.45));
                b.quadratic_curve_to(Point::new(cx - r * 0.92, cy + r * 0.22), Point::new(cx, cy + r * 0.78));
                b.quadratic_curve_to(Point::new(cx + r * 0.92, cy + r * 0.22), Point::new(cx + r * 0.48, cy - r * 0.45));
                b.move_to(Point::new(cx, cy - r * 0.85));
                b.line_to(Point::new(cx, cy - r * 0.05));
            });
            frame.stroke(&ring, st);
        }
        VectorGlyph::Apps => {
            for gx in [-0.46_f32, 0.2] {
                for gy in [-0.46_f32, 0.2] {
                    let dot = Path::rounded_rectangle(
                        Point::new(cx + r * gx - r * 0.16, cy + r * gy - r * 0.16),
                        Size::new(r * 0.54, r * 0.54),
                        (r * 0.15).into(),
                    );
                    frame.fill(&dot, ink);
                }
            }
        }
        VectorGlyph::Sliders => {
            for &(yy, kx) in &[(-0.46_f32, -0.22_f32), (0.04, 0.28), (0.54, -0.05)] {
                let line = Path::new(|b| {
                    b.move_to(Point::new(cx - r * 0.8, cy + r * yy));
                    b.line_to(Point::new(cx + r * 0.8, cy + r * yy));
                });
                frame.stroke(&line, st);
                frame.fill(&Path::circle(Point::new(cx + r * kx, cy + r * yy), r * 0.24), ink);
            }
        }
        VectorGlyph::Wifi { signal } => {
            let dim = Color::from_rgba(ink.r, ink.g, ink.b, 0.28);
            frame.fill(&Path::circle(Point::new(cx, cy + r * 0.56), r * 0.18), ink);
            let arcs = [(0.42_f32, signal >= 25), (0.82_f32, signal >= 65)];
            for (rad, lit) in arcs {
                let arc = Path::new(|b| {
                    b.move_to(Point::new(cx - r * rad, cy + r * (0.28 - rad * 0.35)));
                    b.quadratic_curve_to(
                        Point::new(cx, cy + r * (0.28 - rad * 1.15)),
                        Point::new(cx + r * rad, cy + r * (0.28 - rad * 0.35)),
                    );
                });
                frame.stroke(&arc, st.with_color(if lit { ink } else { dim }));
            }
        }
        VectorGlyph::Bluetooth => {
            let bt = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.42, cy - r * 0.36));
                b.line_to(Point::new(cx + r * 0.46, cy + r * 0.36));
                b.line_to(Point::new(cx, cy + r * 0.8));
                b.line_to(Point::new(cx, cy - r * 0.8));
                b.line_to(Point::new(cx + r * 0.46, cy - r * 0.36));
                b.line_to(Point::new(cx - r * 0.42, cy + r * 0.36));
            });
            frame.stroke(&bt, st);
        }
        VectorGlyph::WeatherSun => {
            frame.fill(&Path::circle(Point::new(cx, cy), r * 0.46), ink);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let ray = Path::new(|b| {
                    b.move_to(Point::new(cx + a.cos() * r * 0.68, cy + a.sin() * r * 0.68));
                    b.line_to(Point::new(cx + a.cos() * r * 0.96, cy + a.sin() * r * 0.96));
                });
                frame.stroke(&ray, st);
            }
        }
        VectorGlyph::WeatherCloud => {
            let base = Path::rounded_rectangle(
                Point::new(cx - r * 0.82, cy - r * 0.14),
                Size::new(r * 1.64, r * 0.72),
                (r * 0.36).into(),
            );
            frame.fill(&base, ink);
            frame.fill(&Path::circle(Point::new(cx - r * 0.2, cy - r * 0.2), r * 0.44), ink);
            frame.fill(&Path::circle(Point::new(cx + r * 0.3, cy - r * 0.08), r * 0.34), ink);
        }
        VectorGlyph::WeatherRain => {
            let base = Path::rounded_rectangle(
                Point::new(cx - r * 0.82, cy - r * 0.34),
                Size::new(r * 1.64, r * 0.66),
                (r * 0.32).into(),
            );
            frame.fill(&base, ink);
            frame.fill(&Path::circle(Point::new(cx - r * 0.2, cy - r * 0.38), r * 0.40), ink);
            frame.fill(&Path::circle(Point::new(cx + r * 0.3, cy - r * 0.26), r * 0.32), ink);
            for dx in [-0.46_f32, 0.0, 0.46] {
                let drop = Path::new(|b| {
                    b.move_to(Point::new(cx + r * dx, cy + r * 0.46));
                    b.line_to(Point::new(cx + r * (dx - 0.14), cy + r * 0.86));
                });
                frame.stroke(&drop, st);
            }
        }
        VectorGlyph::Calendar => {
            let box_p = Path::rounded_rectangle(
                Point::new(cx - r * 0.74, cy - r * 0.56),
                Size::new(r * 1.48, r * 1.32),
                (r * 0.24).into(),
            );
            frame.stroke(&box_p, st);
            let bar = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.74, cy - r * 0.1));
                b.line_to(Point::new(cx + r * 0.74, cy - r * 0.1));
                b.move_to(Point::new(cx - r * 0.36, cy - r * 0.82));
                b.line_to(Point::new(cx - r * 0.36, cy - r * 0.4));
                b.move_to(Point::new(cx + r * 0.36, cy - r * 0.82));
                b.line_to(Point::new(cx + r * 0.36, cy - r * 0.4));
            });
            frame.stroke(&bar, st);
        }
        VectorGlyph::Play => {
            let tri = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.45, cy - r * 0.68));
                b.line_to(Point::new(cx + r * 0.72, cy));
                b.line_to(Point::new(cx - r * 0.45, cy + r * 0.68));
                b.close();
            });
            frame.fill(&tri, ink);
        }
        VectorGlyph::Pause => {
            let left = Path::rounded_rectangle(
                Point::new(cx - r * 0.58, cy - r * 0.65),
                Size::new(r * 0.40, r * 1.3),
                (r * 0.12).into(),
            );
            let right = Path::rounded_rectangle(
                Point::new(cx + r * 0.18, cy - r * 0.65),
                Size::new(r * 0.40, r * 1.3),
                (r * 0.12).into(),
            );
            frame.fill(&left, ink);
            frame.fill(&right, ink);
        }
        VectorGlyph::Camera => {
            let body = Path::rounded_rectangle(
                Point::new(cx - r * 0.84, cy - r * 0.48),
                Size::new(r * 1.68, r * 1.12),
                (r * 0.24).into(),
            );
            frame.stroke(&body, st);
            frame.stroke(&Path::circle(Point::new(cx, cy + r * 0.08), r * 0.32), st);
            let hump = Path::rounded_rectangle(
                Point::new(cx - r * 0.3, cy - r * 0.74),
                Size::new(r * 0.6, r * 0.26),
                (r * 0.1).into(),
            );
            frame.fill(&hump, ink);
        }
        VectorGlyph::Eyedropper => {
            let p = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.72, cy + r * 0.72));
                b.line_to(Point::new(cx - r * 0.52, cy + r * 0.18));
                b.line_to(Point::new(cx + r * 0.32, cy - r * 0.66));
                b.line_to(Point::new(cx + r * 0.66, cy - r * 0.32));
                b.line_to(Point::new(cx - r * 0.18, cy + r * 0.52));
                b.close();
                b.move_to(Point::new(cx + r * 0.04, cy - r * 0.52));
                b.line_to(Point::new(cx + r * 0.52, cy - r * 0.04));
            });
            frame.stroke(&p, st);
        }
        VectorGlyph::Overview => {
            for dx in [-0.72_f32, 0.14] {
                let p = Path::rounded_rectangle(
                    Point::new(cx + r * dx, cy - r * 0.62),
                    Size::new(r * 0.58, r * 1.24),
                    (r * 0.16).into(),
                );
                frame.stroke(&p, st);
            }
        }
        VectorGlyph::Bolt => {
            let bolt = Path::new(|b| {
                b.move_to(Point::new(cx + r * 0.16, cy - r * 0.85));
                b.line_to(Point::new(cx - r * 0.56, cy + r * 0.08));
                b.line_to(Point::new(cx + r * 0.02, cy + r * 0.08));
                b.line_to(Point::new(cx - r * 0.18, cy + r * 0.85));
                b.line_to(Point::new(cx + r * 0.56, cy - r * 0.1));
                b.line_to(Point::new(cx - r * 0.02, cy - r * 0.1));
                b.close();
            });
            frame.fill(&bolt, ink);
        }
    }
}

// ---------------------------------------------------------------------------
// SekaiPop Animated OSD Canvas (entire pill + text + keycap slides seamlessly)
// ---------------------------------------------------------------------------

struct OsdSekaiCanvas<'a> {
    title: &'a str,
    target_value: Option<u8>,
    shown_value: f32,
    muted: bool,
    y_offset: f32,
    pulse: f32,
    border_col: Color,
    shadow_col: Color,
    surface: Color,
    plate_col: Color,
    cache: &'a canvas::Cache,
}

impl<'a, M> canvas::Program<M> for OsdSekaiCanvas<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let geom = self.cache.draw(renderer, bounds.size(), |frame| {
            let w = bounds.width - 14.0;
            let h = 114.0;
            let ox = 7.0;
            let oy = 24.0 + self.y_offset;

            // 1. Housing hard offset shadow
            frame.fill(
                &Path::rounded_rectangle(Point::new(ox, oy + 6.0), Size::new(w, h), 28.0.into()),
                self.shadow_col,
            );

            // 2. Outer dark outline + crisp white sticker ring + surface
            let outer = Path::rounded_rectangle(Point::new(ox, oy), Size::new(w, h), 28.0.into());
            frame.fill(&outer, Color::WHITE);
            frame.stroke(&outer, Stroke::default().with_color(self.border_col).with_width(2.8));

            let surf_rect = Path::rounded_rectangle(
                Point::new(ox + 5.0, oy + 5.0),
                Size::new(w - 10.0, h - 10.0),
                23.0.into(),
            );
            frame.fill(&surf_rect, self.surface);

            // 3. Inner SekaiPlate
            let px = ox + 11.0;
            let py = oy + 11.0;
            let pw = w - 22.0;
            let ph = h - 24.0;
            let plate_fill = if self.muted {
                Color::from_rgb8(0xc7, 0xb8, 0xea)
            } else if self.target_value.unwrap_or(0) > 100 {
                Color::from_rgb8(0xff, 0xa8, 0xd0)
            } else {
                self.plate_col
            };
            frame.fill(
                &Path::rounded_rectangle(Point::new(px + 2.0, py + 4.0), Size::new(pw, ph), 20.0.into()),
                self.shadow_col,
            );
            let plate = Path::rounded_rectangle(Point::new(px, py), Size::new(pw, ph), 20.0.into());
            frame.fill(&plate, plate_fill);
            frame.stroke(&plate, Stroke::default().with_color(self.border_col).with_width(2.4));

            // 4. Keycap icon with spring bounce pulse
            let scale = 1.0 + self.pulse * 0.14;
            let ksz = 40.0 * scale;
            let kcx = px + 32.0;
            let kcy = py + 30.0;
            let kx = kcx - ksz * 0.5;
            let ky = kcy - ksz * 0.5;
            frame.fill(
                &Path::rounded_rectangle(Point::new(kx, ky + 3.0), Size::new(ksz, ksz), (12.0 * scale).into()),
                self.shadow_col,
            );
            let keycap = Path::rounded_rectangle(Point::new(kx, ky), Size::new(ksz, ksz), (12.0 * scale).into());
            frame.fill(&keycap, Color::WHITE);
            frame.stroke(&keycap, Stroke::default().with_color(self.border_col).with_width(2.2));

            let low = self.title.to_ascii_lowercase();
            let glyph = if low.contains("bright") {
                VectorGlyph::Brightness
            } else if low.contains("mic") {
                VectorGlyph::Mic
            } else if self.muted {
                VectorGlyph::VolumeMuted
            } else {
                VectorGlyph::VolumeHigh
            };
            draw_vector_glyph(frame, glyph, kcx, kcy, 12.0 * scale, self.border_col);

            // 5. Title + bold badge readout drawn directly inside canvas (moves perfectly with y_offset)
            let osd_font = iced::Font {
                family: iced::font::Family::Name("Google Sans Flex"),
                weight: iced::font::Weight::Bold,
                ..Default::default()
            };
            let label_text = if self.muted && self.title.eq_ignore_ascii_case("mute") {
                "AUDIO".to_string()
            } else {
                self.title.to_ascii_uppercase()
            };
            frame.fill_text(canvas::Text {
                content: label_text,
                position: Point::new(px + 64.0, py + 29.0),
                color: self.border_col,
                size: 16.0.into(),
                font: osd_font,
                align_x: iced::alignment::Horizontal::Left.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

            let readout = if self.muted {
                "MUTE".to_string()
            } else if let Some(v) = self.target_value {
                format!("{v}%")
            } else {
                "OK".to_string()
            };
            let bw = if self.muted { 84.0 } else { 78.0 };
            let bh = 36.0;
            let bx = px + pw - bw - 14.0;
            let by = py + 11.0;
            let badge_fill = if self.muted {
                Color::from_rgb8(0xfb, 0x71, 0x85)
            } else {
                Color::WHITE
            };
            frame.fill(
                &Path::rounded_rectangle(Point::new(bx, by + 2.5), Size::new(bw, bh), 14.0.into()),
                self.shadow_col,
            );
            let badge = Path::rounded_rectangle(Point::new(bx, by), Size::new(bw, bh), 14.0.into());
            frame.fill(&badge, badge_fill);
            frame.stroke(&badge, Stroke::default().with_color(self.border_col).with_width(2.2));
            frame.fill_text(canvas::Text {
                content: readout,
                position: Point::new(bx + bw * 0.5, by + bh * 0.5),
                color: if self.muted { Color::WHITE } else { self.border_col },
                size: 20.0.into(),
                font: osd_font,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

            // 6. Ten slanted parallelogram segments with smooth animated fill
            let gx = px + 14.0;
            let gy = py + ph - 26.0;
            let gw = pw - 28.0;
            let gh = 14.0;
            let segs = 10usize;
            let gap = 5.0;
            let skew = 4.5;
            let seg_w = (gw - gap * ((segs - 1) as f32) - skew) / (segs as f32);
            let fill_val = (self.shown_value / 100.0).clamp(0.0, 1.0);

            for i in 0..segs {
                let sx = gx + (i as f32) * (seg_w + gap);
                let seg_start = (i as f32) / (segs as f32);
                let seg_end = ((i + 1) as f32) / (segs as f32);
                let frac = ((fill_val - seg_start) / (seg_end - seg_start)).clamp(0.0, 1.0);

                let slot = slanted_poly(sx, gy, seg_w, gh, skew);
                frame.fill(&slot, Color::from_rgba(self.border_col.r, self.border_col.g, self.border_col.b, 0.22));
                if frac > 0.01 {
                    let lit = slanted_poly(sx, gy, seg_w * frac, gh, skew);
                    let lit_col = if self.muted {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.45)
                    } else {
                        Color::WHITE
                    };
                    frame.fill(&lit, lit_col);
                    frame.stroke(&lit, Stroke::default().with_color(self.border_col).with_width(1.6));
                }
            }
        });
        vec![geom]
    }
}

fn slanted_poly(x: f32, y: f32, w: f32, h: f32, skew: f32) -> Path {
    Path::new(|b| {
        b.move_to(Point::new(x + skew, y));
        b.line_to(Point::new(x + w + skew, y));
        b.line_to(Point::new(x + w, y + h));
        b.line_to(Point::new(x, y + h));
        b.close();
    })
}

pub fn view_osd<'a, M>(
    palette: &ThemePalette,
    osd: &'a OsdState,
    cache: &'a canvas::Cache,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    Canvas::new(OsdSekaiCanvas {
        title: &osd.title,
        target_value: osd.target_value,
        shown_value: osd.shown_value,
        muted: osd.muted,
        y_offset: osd.y_offset,
        pulse: osd.pulse,
        border_col: hex_color(&palette.sticker_border),
        shadow_col: hex_color(&palette.sticker_shadow),
        surface: hex_color(&palette.light_surface),
        plate_col: hex_color(&palette.primary),
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

// ---------------------------------------------------------------------------
// SekaiPop Float Bar (dark-teal double-ring islands, white glyphs, live EQ)
// ---------------------------------------------------------------------------

struct EqBarsCanvas {
    playing: bool,
    phase: f32,
    color: Color,
}

impl<M> canvas::Program<M> for EqBarsCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let bar_w = 2.6;
        let gap = 2.0;
        let max_h = bounds.height - 2.0;
        for i in 0..3 {
            let h = if self.playing {
                let s = (self.phase * 5.2 + (i as f32) * 1.9).sin() * 0.5 + 0.5;
                3.5 + s * (max_h - 3.5)
            } else {
                3.5 + (i as f32) * 1.2
            };
            let x = (i as f32) * (bar_w + gap);
            let y = bounds.height - h - 1.0;
            frame.fill(
                &Path::rounded_rectangle(Point::new(x, y), Size::new(bar_w, h), 1.3.into()),
                self.color,
            );
        }
        vec![frame.into_geometry()]
    }
}

struct BatteryGaugeCanvas {
    percent: u8,
    charging: bool,
    ink: Color,
    fill: Color,
}

impl<M> canvas::Program<M> for BatteryGaugeCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let bw = bounds.width - 5.0;
        let bh = 13.0;
        let by = (bounds.height - bh) * 0.5;
        let body = Path::rounded_rectangle(Point::new(1.0, by), Size::new(bw, bh), 3.5.into());
        frame.stroke(&body, Stroke::default().with_color(self.ink).with_width(1.8));
        // Terminal nub
        frame.fill(
            &Path::rounded_rectangle(Point::new(bw + 2.0, by + 3.5), Size::new(2.6, 6.0), 1.2.into()),
            self.ink,
        );
        // Inner charge fill
        let frac = (self.percent as f32 / 100.0).clamp(0.06, 1.0);
        let fw = (bw - 5.0) * frac;
        frame.fill(
            &Path::rounded_rectangle(Point::new(3.5, by + 2.5), Size::new(fw, bh - 5.0), 2.0.into()),
            self.fill,
        );
        if self.charging {
            draw_vector_glyph(&mut frame, VectorGlyph::Bolt, 1.0 + bw * 0.5, bounds.height * 0.5, 5.2, self.ink);
        }
        vec![frame.into_geometry()]
    }
}

fn bar_island<'a, M: Clone + 'a>(
    inner: Element<'a, M>,
    fill: Color,
    border_col: Color,
    shadow_col: Color,
    pad_x: u16,
    on_press: Option<M>,
) -> Element<'a, M> {
    let inner_box = container(inner)
        .height(29)
        .align_y(Alignment::Center)
        .padding([0, pad_x])
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: border_col,
                width: 1.6,
                radius: 999.0.into(),
            },
            ..Default::default()
        });

    let shadow = Shadow {
        color: Color::from_rgba(shadow_col.r, shadow_col.g, shadow_col.b, 0.9),
        offset: Vector::new(0.0, 2.5),
        blur_radius: 0.0,
    };

    if let Some(msg) = on_press {
        button(inner_box)
            .padding(2.5)
            .style(move |_, status| {
                let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov {
                        Color::from_rgb8(0xff, 0xf2, 0xf6)
                    } else {
                        Color::WHITE
                    })),
                    border: Border {
                        color: border_col,
                        width: 2.0,
                        radius: 999.0.into(),
                    },
                    shadow,
                    ..Default::default()
                }
            })
            .on_press(msg)
            .into()
    } else {
        container(inner_box)
            .padding(2.5)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::WHITE)),
                border: Border {
                    color: border_col,
                    width: 2.0,
                    radius: 999.0.into(),
                },
                shadow,
                ..Default::default()
            })
            .into()
    }
}

fn bar_tool_icon<'a, M: Clone + 'a>(
    glyph: VectorGlyph,
    ink: Color,
    hover_bg: Color,
    msg: M,
) -> Element<'a, M> {
    button(
        Canvas::new(VectorIconCanvas { glyph, ink })
            .width(14)
            .height(14),
    )
    .width(24)
    .height(23)
    .padding(0)
    .style(move |_, status| {
        let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hov.then_some(Background::Color(hover_bg)),
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .on_press(msg)
    .into()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn view_bar<'a, M>(
    palette: &ThemePalette,
    laptop: &LaptopStatus,
    niri: &NiriSnapshot,
    extras: &DesktopExtras,
    eq_phase: f32,
    map_msg: fn(ViewAction) -> M,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let dark = hex_color(&palette.sticker_border); // Deep SekaiPop teal (#043639 / #00504f)
    let shadow_col = hex_color(&palette.sticker_shadow);
    let mint = hex_color(&palette.primary);
    let rose = Color::from_rgb8(0xf6, 0xa4, 0xbd);
    let amber = Color::from_rgb8(0xfd, 0xd8, 0x6c);
    let danger = Color::from_rgb8(0xfb, 0x71, 0x85);
    let surf = hex_color(&palette.light_surface);
    let white = Color::WHITE;
    let muted_white = Color::from_rgba(1.0, 1.0, 1.0, 0.72);
    let off_white = Color::from_rgba(1.0, 1.0, 1.0, 0.34);

    let (clock_hm, date_str) = local_hm_and_date();

    // ---------------- Left Zone: Active Window + Media Pill ----------------
    let focused_win = niri.windows.iter().find(|w| w.is_focused);
    let app_name = focused_win
        .and_then(|w| w.app_id.as_deref())
        .map(|s| truncate_chars(s, 14))
        .unwrap_or_else(|| "Wibu-Shell".into());
    let win_title = focused_win
        .and_then(|w| w.title.as_deref())
        .map(|s| truncate_chars(s, 22))
        .unwrap_or_else(|| "Desktop".into());

    let app_badge = container(
        Canvas::new(VectorIconCanvas {
            glyph: VectorGlyph::Apps,
            ink: dark,
        })
        .width(11)
        .height(11),
    )
    .width(19)
    .height(19)
    .center_x(19)
    .center_y(19)
    .style(move |_| container::Style {
        background: Some(Background::Color(mint)),
        border: Border {
            color: white,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    });

    let active_island = bar_island(
        row![
            app_badge,
            text(app_name).size(12).color(white),
            text(format!("· {win_title}")).size(11).color(muted_white),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        dark,
        dark,
        shadow_col,
        9,
        Some(map_msg(ViewAction::OpenLauncher)),
    );

    let mut left_zone = row![active_island].spacing(7).align_y(Alignment::Center);

    if !extras.media_title.is_empty() {
        let track = truncate_chars(&extras.media_title, 20);
        let media_glyph = if extras.media_playing {
            VectorGlyph::Pause
        } else {
            VectorGlyph::Play
        };
        let media_island = bar_island(
            row![
                Canvas::new(VectorIconCanvas {
                    glyph: media_glyph,
                    ink: mint,
                })
                .width(11)
                .height(11),
                text(track).size(11).color(white),
                Canvas::new(EqBarsCanvas {
                    playing: extras.media_playing,
                    phase: eq_phase,
                    color: if extras.media_playing { rose } else { muted_white },
                })
                .width(13)
                .height(13),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            dark,
            dark,
            shadow_col,
            10,
            Some(map_msg(ViewAction::MediaToggle)),
        );
        left_zone = left_zone.push(media_island);
    }

    // ---------------- Center Zone: Status, Weather, Workspaces, Clock, Date ----------------
    let wifi_ink = if extras.wifi_on { white } else { off_white };
    let bt_ink = if extras.bt_on { white } else { off_white };
    let spk_glyph = if extras.volume_muted || extras.volume_pct == 0 {
        VectorGlyph::VolumeMuted
    } else {
        VectorGlyph::VolumeHigh
    };
    let spk_ink = if extras.volume_muted { rose } else { white };

    let status_island = bar_island(
        row![
            Canvas::new(VectorIconCanvas {
                glyph: VectorGlyph::Wifi {
                    signal: extras.wifi_signal,
                },
                ink: wifi_ink,
            })
            .width(14)
            .height(14),
            Canvas::new(VectorIconCanvas {
                glyph: VectorGlyph::Bluetooth,
                ink: bt_ink,
            })
            .width(14)
            .height(14),
            Canvas::new(VectorIconCanvas {
                glyph: spk_glyph,
                ink: spk_ink,
            })
            .width(14)
            .height(14),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into(),
        dark,
        dark,
        shadow_col,
        10,
        Some(map_msg(ViewAction::OpenHub)),
    );

    let weather_glyph = match extras.weather_kind.as_str() {
        "sun" => VectorGlyph::WeatherSun,
        "rain" => VectorGlyph::WeatherRain,
        _ => VectorGlyph::WeatherCloud,
    };
    let weather_island = bar_island(
        row![
            Canvas::new(VectorIconCanvas {
                glyph: weather_glyph,
                ink: if extras.weather_kind == "sun" { amber } else { mint },
            })
            .width(15)
            .height(15),
            text(extras.weather_temp.clone()).size(12).color(white),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
        dark,
        dark,
        shadow_col,
        10,
        None,
    );

    let mut ws_row = row![].spacing(4).align_y(Alignment::Center);
    for ws in &niri.workspaces {
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        let active = ws.is_focused || ws.is_active;
        let occupied = niri.windows.iter().any(|w| w.workspace_id == Some(ws.id));
        let outer_sz = if active { 34.0 } else { 30.0 };
        let inner_fill = if active {
            rose
        } else if occupied {
            mint
        } else {
            surf
        };
        let ws_btn = button(
            container(text(label).size(if active { 13 } else { 12 }).color(dark))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(inner_fill)),
                    border: Border {
                        color: dark,
                        width: 1.5,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                }),
        )
        .width(outer_sz)
        .height(outer_sz)
        .padding(2.5)
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hov {
                    Color::from_rgb8(0xff, 0xf2, 0xf6)
                } else {
                    white
                })),
                border: Border {
                    color: dark,
                    width: if active { 2.4 } else { 2.0 },
                    radius: 999.0.into(),
                },
                shadow: Shadow {
                    color: shadow_col,
                    offset: Vector::new(0.0, 2.5),
                    blur_radius: 0.0,
                },
                ..Default::default()
            }
        })
        .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)));
        ws_row = ws_row.push(ws_btn);
    }

    let clock_island = bar_island(
        text(clock_hm).size(13).color(white).into(),
        dark,
        dark,
        shadow_col,
        12,
        None,
    );

    let date_island = bar_island(
        row![
            Canvas::new(VectorIconCanvas {
                glyph: VectorGlyph::Calendar,
                ink: white,
            })
            .width(13)
            .height(13),
            text(date_str).size(12).color(white),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        dark,
        dark,
        shadow_col,
        11,
        None,
    );

    // ---------------- Right Zone: Quick Tools + Battery Gauge + Mode Badge ----------------
    let tool_hover = Color::from_rgba(1.0, 1.0, 1.0, 0.16);
    let tools_island = bar_island(
        row![
            bar_tool_icon(
                VectorGlyph::Camera,
                white,
                tool_hover,
                map_msg(ViewAction::RunCommand("screenshot")),
            ),
            bar_tool_icon(
                VectorGlyph::Eyedropper,
                white,
                tool_hover,
                map_msg(ViewAction::RunCommand("picker")),
            ),
            bar_tool_icon(
                VectorGlyph::Overview,
                white,
                tool_hover,
                map_msg(ViewAction::RunCommand("overview")),
            ),
            bar_tool_icon(
                VectorGlyph::Apps,
                mint,
                tool_hover,
                map_msg(ViewAction::OpenLauncher),
            ),
            bar_tool_icon(
                VectorGlyph::Sliders,
                mint,
                tool_hover,
                map_msg(ViewAction::OpenHub),
            ),
            bar_tool_icon(
                VectorGlyph::Shutdown,
                rose,
                Color::from_rgba(rose.r, rose.g, rose.b, 0.22),
                map_msg(ViewAction::OpenPowerMenu),
            ),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
        .into(),
        dark,
        dark,
        shadow_col,
        6,
        None,
    );

    let cap = laptop.power_supply.battery_capacity.clamp(0, 100) as u8;
    let ac = laptop.power_supply.ac_online;
    let bat_fill = if cap <= 15 && !ac {
        danger
    } else if cap <= 30 && !ac {
        amber
    } else {
        mint
    };
    let bat_island = bar_island(
        row![
            Canvas::new(BatteryGaugeCanvas {
                percent: cap,
                charging: ac,
                ink: white,
                fill: bat_fill,
            })
            .width(26)
            .height(16),
            text(format!("{cap}%")).size(12).color(white),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        dark,
        dark,
        shadow_col,
        10,
        Some(map_msg(ViewAction::OpenHub)),
    );

    let (mode_letter, mode_bg) = match laptop.mode.as_str() {
        "performance" => ("P", rose),
        "battery" => ("S", Color::from_rgb8(0xb2, 0xc8, 0xe8)),
        _ => ("B", mint),
    };
    let mode_badge = bar_island(
        text(mode_letter).size(12).color(dark).into(),
        mode_bg,
        dark,
        shadow_col,
        8,
        Some(map_msg(ViewAction::OpenHub)),
    );

    container(
        row![
            container(left_zone)
                .width(Length::FillPortion(3))
                .align_x(Alignment::Start),
            row![status_island, weather_island, ws_row, clock_island, date_island]
                .spacing(6)
                .align_y(Alignment::Center),
            container(
                row![tools_island, bat_island, mode_badge]
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .width(Length::FillPortion(3))
            .align_x(Alignment::End),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([4, 4])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
