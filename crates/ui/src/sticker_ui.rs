use crate::config::{ActiveAppIcon, local_calendar_info, local_hm_and_date};
use crate::desktop_info::DesktopExtras;
use crate::theme::hex_color;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{button, column, container, row, rule, text};
use iced::{
    Alignment, Background, Border, Color, Element, Gradient, Length, Point, Radians, Rectangle,
    Shadow, Size, Vector,
};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarPopup {
    None,
    Calendar,
    Weather,
    Resources,
    Battery,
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
    MediaPrev,
    MediaNext,
    ToggleMic,
    CyclePowerMode,
    ToggleBarPopup(BarPopup),
    RunCommand(&'static str),
    OpenLauncher,
    OpenHub,
    OpenPowerMenu,
    Close,
}

// ---------------------------------------------------------------------------
// Material Symbols Rounded codepoints (verified against system TTF cmap)
// ---------------------------------------------------------------------------

const MS_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Material Symbols Rounded"),
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

fn ms_icon<'a, M: 'a>(cp: &'static str, size: f32, color: Color) -> Element<'a, M> {
    container(
        text(cp)
            .font(MS_FONT)
            .size(size)
            .color(color)
            .line_height(1.0)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .center_x(Length::Shrink)
    .center_y(Length::Fill)
    .into()
}

fn ms_icon_box<'a, M: 'a>(cp: &'static str, size: f32, color: Color, w: f32, h: f32) -> Element<'a, M> {
    container(
        text(cp)
            .font(MS_FONT)
            .size(size)
            .color(color)
            .line_height(1.0)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .width(w)
    .height(h)
    .center_x(w)
    .center_y(h)
    .into()
}

fn mix_col(a: Color, b: Color, t: f32) -> Color {
    let k = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r + (b.r - a.r) * k,
        a.g + (b.g - a.g) * k,
        a.b + (b.b - a.b) * k,
        a.a + (b.a - a.a) * k,
    )
}

/// Tactile glossy keycap texture layer drawn inside every pill & workspace cap:
/// vertical enamel gradient, top glass sheen, subtle halftone micro-dots, and inner bevel rim.
struct KeycapTextureCanvas {
    top_col: Color,
    bot_col: Color,
    radius: f32,
    light_mode: bool,
    is_circle: bool,
}

impl<M> canvas::Program<M> for KeycapTextureCanvas {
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
        let w = bounds.width;
        let h = bounds.height;
        let r = if self.is_circle { w.min(h) * 0.5 } else { self.radius.min(h * 0.5) };

        // 1. Base vertical gradient body
        let body = Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into());
        let grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::new(0.0, 0.0), Point::new(0.0, h))
                .add_stop(0.0, self.top_col)
                .add_stop(0.55, mix_col(self.top_col, self.bot_col, 0.45))
                .add_stop(1.0, self.bot_col),
        );
        frame.fill(&body, grad);

        // 2. Subtle bottom bevel lip
        let lip_col = if self.light_mode {
            Color::from_rgba(0.0, 0.25, 0.26, 0.16)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.30)
        };
        let lip = Path::rounded_rectangle(
            Point::new(1.5, h - 4.0),
            Size::new((w - 3.0).max(2.0), 3.0),
            2.0.into(),
        );
        frame.fill(&lip, lip_col);

        // 3. Delicate halftone micro-dot texture along lower/right band
        let dot_col = if self.light_mode {
            Color::from_rgba(0.0, 0.30, 0.31, 0.09)
        } else {
            Color::from_rgba(0.75, 1.0, 0.98, 0.075)
        };
        let step_x = 7.0;
        let step_y = 6.0;
        let start_x = 6.0;
        let mut row_idx = 0usize;
        let mut y = 5.5;
        while y < h - 4.0 {
            let offset = if row_idx % 2 == 1 { step_x * 0.5 } else { 0.0 };
            let mut x = start_x + offset;
            while x < w - 5.5 {
                let edge_ok = if self.is_circle {
                    let dx = x - w * 0.5;
                    let dy = y - h * 0.5;
                    dx * dx + dy * dy <= (r - 4.0).max(1.0).powi(2)
                } else {
                    true
                };
                if edge_ok {
                    frame.fill(&Path::circle(Point::new(x, y), 1.05), dot_col);
                }
                x += step_x;
            }
            y += step_y;
            row_idx += 1;
        }

        // 4. Glossy top acrylic sheen bar (soft so dark & light text stay razor sharp)
        let sheen_a = if self.light_mode { 0.24 } else { 0.11 };
        let sheen_h = (h * 0.38).max(5.0);
        let sheen_inset = if self.is_circle { w * 0.20 } else { 5.0 };
        let sheen_w = (w - sheen_inset * 2.0).max(4.0);
        let sheen = Path::rounded_rectangle(
            Point::new(sheen_inset, 2.0),
            Size::new(sheen_w, sheen_h),
            (sheen_h * 0.5).into(),
        );
        let sheen_grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::new(0.0, 2.0), Point::new(0.0, 2.0 + sheen_h))
                .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, sheen_a))
                .add_stop(1.0, Color::from_rgba(1.0, 1.0, 1.0, 0.02)),
        );
        frame.fill(&sheen, sheen_grad);

        // 5. Crisp inner rim highlight stroke
        let rim_col = if self.light_mode {
            Color::from_rgba(1.0, 1.0, 1.0, 0.42)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.14)
        };
        let rim = Path::rounded_rectangle(
            Point::new(0.8, 0.8),
            Size::new((w - 1.6).max(2.0), (h - 1.6).max(2.0)),
            (r - 0.8).max(2.0).into(),
        );
        frame.stroke(&rim, Stroke::default().with_color(rim_col).with_width(1.0));

        vec![frame.into_geometry()]
    }
}

// ---------------------------------------------------------------------------
// Animated OSD state (persistent surface -> instant 0-frame pop-in!)
// ---------------------------------------------------------------------------

const OSD_OPEN_SECS: f32 = 0.24;
const OSD_CLOSE_SECS: f32 = 0.22;
const OSD_HIDDEN_Y: f32 = -124.0;
const OSD_ENTRY_Y: f32 = -52.0;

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

    pub fn trigger(&mut self, title: String, value: Option<u8>, already_open: bool, surface_ready: bool) {
        let now = Instant::now();
        let muted = value == Some(0) || title.to_ascii_lowercase().contains("mute");
        let target_num = value.unwrap_or(100) as f32;
        self.title = title;
        self.target_value = value;
        self.muted = muted;
        self.pulse = 1.0;
        self.last_tick = now;

        if already_open {
            if self.close_started.is_some() {
                self.close_started = None;
                self.open_pending = false;
                self.open_started = Some(now);
            }
        } else {
            self.close_started = None;
            if surface_ready {
                self.open_pending = false;
                self.open_started = Some(now);
            } else {
                self.open_started = None;
                self.open_pending = true;
            }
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

        let target_num = self.target_value.unwrap_or(100) as f32;
        let val_alpha = 1.0 - (-dt * 20.0).exp();
        self.shown_value += (target_num - self.shown_value) * val_alpha;
        if (self.shown_value - target_num).abs() <= 0.25 {
            self.shown_value = target_num;
        }

        self.pulse *= (-dt * 12.0).exp();
        if self.pulse <= 0.01 {
            self.pulse = 0.0;
        }

        let mut finished_close = false;
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OSD_OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            let k = 1.0 + 2.2 * inv.powi(3) + 1.2 * inv.powi(2);
            self.y_offset = (1.0 - k) * OSD_ENTRY_Y;
            if t >= 1.0 {
                self.open_started = None;
                self.y_offset = 0.0;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OSD_CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.45 + 0.55 * t);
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
// OSD Canvas (uses Material Symbols Rounded glyphs cleanly inside keycap)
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

            frame.fill(
                &Path::rounded_rectangle(Point::new(ox, oy + 6.0), Size::new(w, h), 28.0.into()),
                self.shadow_col,
            );

            let outer = Path::rounded_rectangle(Point::new(ox, oy), Size::new(w, h), 28.0.into());
            frame.fill(&outer, Color::WHITE);
            frame.stroke(&outer, Stroke::default().with_color(self.border_col).with_width(2.8));

            let surf_rect = Path::rounded_rectangle(
                Point::new(ox + 5.0, oy + 5.0),
                Size::new(w - 10.0, h - 10.0),
                23.0.into(),
            );
            frame.fill(&surf_rect, self.surface);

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
            let icon_cp = if low.contains("bright") {
                "\u{E81A}" // sunny
            } else if low.contains("mic") {
                "\u{E029}" // mic
            } else if self.muted {
                "\u{E04F}" // volume_off
            } else {
                "\u{E050}" // volume_up
            };
            frame.fill_text(canvas::Text {
                content: icon_cp.to_string(),
                position: Point::new(kcx, kcy),
                color: self.border_col,
                size: (23.0 * scale).into(),
                font: MS_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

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
// SekaiPop Float Bar (exact Pill.qml geometry + Material Symbols Rounded!)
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
        let bar_w = 3.0;
        let gap = 2.0;
        let max_h = bounds.height - 2.0;
        for i in 0..4 {
            let h = if self.playing {
                let s = (self.phase * 5.6 + (i as f32) * 1.55).sin() * 0.5 + 0.5;
                4.0 + s * (max_h - 4.0)
            } else {
                3.5
            };
            let x = (i as f32) * (bar_w + gap);
            let y = (bounds.height - h) * 0.5;
            frame.fill(
                &Path::rounded_rectangle(Point::new(x, y), Size::new(bar_w, h), 1.5.into()),
                self.color,
            );
        }
        vec![frame.into_geometry()]
    }
}

#[derive(Clone, Copy)]
struct PillStyle {
    fill: Color,
    border: Color,
    shadow: Color,
    pad_x: u16,
    radius: f32,
    light: bool,
}

/// Exact SekaiPop Pill: 2.6px dark outline + 3.5px crisp white ring + glossy textured fill + 4px hard shadow.
fn sekai_pill<'a, M: Clone + 'a>(
    inner: Element<'a, M>,
    st: PillStyle,
    on_press: Option<M>,
) -> Element<'a, M> {
    let ring_pad = 3.5_f32;
    let height = 37.0_f32;
    let inner_r = (st.radius - ring_pad - 2.0).max(5.0);

    let (top_col, bot_col) = if st.light {
        (
            mix_col(st.fill, Color::WHITE, 0.22),
            mix_col(st.fill, st.border, 0.12),
        )
    } else {
        (
            mix_col(st.fill, Color::from_rgb8(0x2d, 0x99, 0x97), 0.24),
            mix_col(st.fill, Color::BLACK, 0.26),
        )
    };

    let bg_tex = Canvas::new(KeycapTextureCanvas {
        top_col,
        bot_col,
        radius: inner_r,
        light_mode: st.light,
        is_circle: false,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let content = container(inner)
        .width(Length::Shrink)
        .height(Length::Fill)
        .center_y(Length::Fill)
        .padding([0, st.pad_x]);

    let inner_box = iced::widget::Stack::new()
        .push(content)
        .push_under(bg_tex)
        .height(Length::Fill);

    let shadow = Shadow {
        color: st.shadow,
        offset: Vector::new(0.0, 4.0),
        blur_radius: 0.0,
    };

    let ring_grad = Background::Gradient(Gradient::Linear(
        iced::gradient::Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, Color::WHITE)
            .add_stop(1.0, Color::from_rgb8(0xea, 0xf6, 0xf5)),
    ));

    if let Some(msg) = on_press {
        button(inner_box)
            .height(height)
            .padding(ring_pad)
            .style(move |_, status| {
                let pressed = matches!(status, button::Status::Pressed);
                let hov = matches!(status, button::Status::Hovered);
                button::Style {
                    background: Some(if hov {
                        Background::Color(Color::from_rgb8(0xff, 0xf2, 0xf7))
                    } else {
                        ring_grad
                    }),
                    border: Border {
                        color: st.border,
                        width: 2.6,
                        radius: st.radius.into(),
                    },
                    shadow: if pressed {
                        Shadow {
                            color: st.shadow,
                            offset: Vector::new(0.0, 1.0),
                            blur_radius: 0.0,
                        }
                    } else {
                        shadow
                    },
                    ..Default::default()
                }
            })
            .on_press(msg)
            .into()
    } else {
        container(inner_box)
            .height(height)
            .padding(ring_pad)
            .style(move |_| container::Style {
                background: Some(ring_grad),
                border: Border {
                    color: st.border,
                    width: 2.6,
                    radius: st.radius.into(),
                },
                shadow,
                ..Default::default()
            })
            .into()
    }
}

fn util_key<'a, M: Clone + 'a>(
    cp: &'static str,
    ink: Color,
    active_bg: Option<Color>,
    hover_bg: Color,
    msg: M,
) -> Element<'a, M> {
    button(ms_icon_box(cp, 17.0, ink, 24.0, 24.0))
        .width(24)
        .height(24)
        .padding(0)
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if hov {
                Some(Background::Color(active_bg.unwrap_or(hover_bg)))
            } else {
                active_bg.map(Background::Color)
            };
            button::Style {
                background: bg,
                border: Border {
                    color: if active_bg.is_some() || hov {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.30)
                    } else {
                        Color::TRANSPARENT
                    },
                    width: if active_bg.is_some() || hov { 1.0 } else { 0.0 },
                    radius: 8.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(msg)
        .into()
}

fn mini_media_btn<'a, M: Clone + 'a>(cp: &'static str, ink: Color, msg: M) -> Element<'a, M> {
    button(ms_icon_box(cp, 15.5, ink, 18.0, 20.0))
        .width(18)
        .height(20)
        .padding(0)
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hov.then_some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.14))),
                border: Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press(msg)
        .into()
}

pub struct BarViewArgs<'a> {
    pub palette: &'a ThemePalette,
    pub laptop: &'a LaptopStatus,
    pub niri: &'a NiriSnapshot,
    pub extras: &'a DesktopExtras,
    pub active_icon: &'a ActiveAppIcon,
    pub eq_phase: f32,
    pub popup: BarPopup,
}

fn popup_card<'a, M: Clone + 'a>(
    title: &'a str,
    accent: Color,
    dark: Color,
    shadow_col: Color,
    body: Element<'a, M>,
    width: f32,
    on_close: M,
) -> Element<'a, M> {
    let header = row![
        container(text(title.to_string()).size(12.0).color(dark))
            .padding([3, 10])
            .style(move |_| container::Style {
                background: Some(Background::Color(accent)),
                border: Border {
                    color: dark,
                    width: 2.0,
                    radius: 999.0.into(),
                },
                ..Default::default()
            }),
        iced::widget::Space::new().width(Length::Fill),
        button(ms_icon_box("\u{E5CD}", 15.0, dark, 22.0, 22.0))
            .width(22)
            .height(22)
            .padding(0)
            .style(move |_, status| {
                let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov { accent } else { Color::WHITE })),
                    border: Border {
                        color: dark,
                        width: 1.8,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(on_close),
    ]
    .align_y(Alignment::Center);

    let inner = container(column![header, body].spacing(10))
        .padding([12, 14])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0xf4, 0xfa, 0xf8))),
            border: Border {
                color: dark,
                width: 2.0,
                radius: 16.0.into(),
            },
            ..Default::default()
        });

    container(inner)
        .width(width)
        .padding(4)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            border: Border {
                color: dark,
                width: 2.8,
                radius: 20.0.into(),
            },
            shadow: Shadow {
                color: shadow_col,
                offset: Vector::new(0.0, 5.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
}

fn build_bar_popup<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    dark: Color,
    shadow_col: Color,
    mint: Color,
    cyan: Color,
    rose: Color,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
    let close = map_msg(ViewAction::ToggleBarPopup(BarPopup::None));
    match args.popup {
        BarPopup::None => None,
        BarPopup::Calendar => {
            let cal = local_calendar_info();
            let (hm, dt) = local_hm_and_date();
            let mut grid = column![].spacing(3);
            let mut hdr = row![].spacing(3);
            for d in ["S", "S", "R", "K", "J", "S", "M"] {
                hdr = hdr.push(
                    container(text(d).size(10.5).color(Color::from_rgba(dark.r, dark.g, dark.b, 0.65)))
                        .width(30)
                        .center_x(30),
                );
            }
            grid = grid.push(hdr);

            let mut day = 1u32;
            let mut slot = 0u32;
            while day <= cal.days_in_month {
                let mut wk = row![].spacing(3);
                for _ in 0..7 {
                    if slot < cal.first_weekday_mon0 || day > cal.days_in_month {
                        wk = wk.push(iced::widget::Space::new().width(30).height(22));
                    } else {
                        let is_today = day == cal.today;
                        wk = wk.push(
                            container(
                                text(format!("{day}"))
                                    .size(11.0)
                                    .color(dark)
                                    .line_height(1.0)
                                    .align_x(iced::alignment::Horizontal::Center)
                                    .align_y(iced::alignment::Vertical::Center),
                            )
                            .width(30)
                            .height(22)
                            .center_x(30)
                            .center_y(22)
                            .style(move |_| container::Style {
                                background: is_today.then_some(Background::Color(rose)),
                                border: Border {
                                    color: if is_today { dark } else { Color::TRANSPARENT },
                                    width: if is_today { 1.8 } else { 0.0 },
                                    radius: 999.0.into(),
                                },
                                ..Default::default()
                            }),
                        );
                        day += 1;
                    }
                    slot += 1;
                }
                grid = grid.push(wk);
            }
            let body = column![
                row![
                    text(hm).size(22.0).color(dark),
                    iced::widget::Space::new().width(Length::Fill),
                    text(format!("{} · {dt}", cal.month_year)).size(11.5).color(dark),
                ]
                .align_y(Alignment::Center),
                grid,
            ]
            .spacing(8);
            let card = popup_card("CALENDAR", mint, dark, shadow_col, body.into(), 268.0, close);
            Some(container(card).width(Length::Fill).center_x(Length::Fill).into())
        }
        BarPopup::Weather => {
            let ex = args.extras;
            let icon_cp = match ex.weather_kind.as_str() {
                "sun" => "\u{E81A}",
                "rain" => "\u{F176}",
                _ => "\u{F15C}",
            };
            let body = column![
                row![
                    ms_icon_box(icon_cp, 38.0, dark, 44.0, 44.0),
                    column![
                        text(ex.weather_temp.clone()).size(24.0).color(dark).line_height(1.0),
                        text(ex.weather_label.clone()).size(12.0).color(Color::from_rgba(dark.r, dark.g, dark.b, 0.78)),
                    ]
                    .spacing(2),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    ms_icon_box("\u{F076}", 16.0, dark, 18.0, 18.0),
                    text(format!("Terasa {}", ex.weather_feels)).size(11.5).color(dark),
                    iced::widget::Space::new().width(8),
                    ms_icon_box("\u{E798}", 16.0, dark, 18.0, 18.0),
                    text(ex.weather_humidity.clone()).size(11.5).color(dark),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
                row![
                    ms_icon_box("\u{EFD8}", 16.0, dark, 18.0, 18.0),
                    text(format!("Angin {}  ·  Owabong Purbalingga", ex.weather_wind)).size(11.0).color(dark),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            ]
            .spacing(8);
            let card = popup_card("CUACA", cyan, dark, shadow_col, body.into(), 292.0, close);
            Some(container(card).width(Length::Fill).center_x(Length::Fill).into())
        }
        BarPopup::Resources => {
            let ex = args.extras;
            let tel = &args.laptop.telemetry;
            let stat_row = |ic: &'static str, lbl: &str, val: String| -> Element<'a, M> {
                row![
                    ms_icon_box(ic, 16.5, dark, 20.0, 20.0),
                    text(lbl.to_string()).size(11.5).color(dark).width(Length::Fill),
                    text(val).size(12.0).color(dark),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            };
            let btop_btn = button(
                container(text("Buka btop Monitor").size(11.5).color(dark))
                    .width(Length::Fill)
                    .center_x(Length::Fill),
            )
            .padding([6, 10])
            .width(Length::Fill)
            .style(move |_, status| {
                let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov { mint } else { Color::WHITE })),
                    border: Border { color: dark, width: 2.0, radius: 12.0.into() },
                    ..Default::default()
                }
            })
            .on_press(map_msg(ViewAction::RunCommand("monitor")));
            let body = column![
                stat_row("\u{E9E4}", "CPU Usage", format!("{}%", ex.cpu_pct)),
                stat_row("\u{E322}", "Memory Usage", format!("{}%", ex.ram_pct)),
                stat_row("\u{F076}", "CPU / GPU Temp", format!("{}°C / {}°C", tel.cpu_temp, tel.gpu_temp)),
                stat_row("\u{F168}", "Fan Curve", args.laptop.fan_mode.clone()),
                btop_btn,
            ]
            .spacing(7);
            let card = popup_card("RESOURCES", mint, dark, shadow_col, body.into(), 272.0, close);
            Some(container(card).width(Length::Fill).align_x(Alignment::End).padding([0, 12]).into())
        }
        BarPopup::Battery => {
            let cap = args.laptop.power_supply.battery_capacity.clamp(0, 100);
            let ac = args.laptop.power_supply.ac_online;
            let mode = args.laptop.mode.as_str();
            let mode_btn = |id: &'static str, lbl: &'static str| -> Element<'a, M> {
                let active = mode == id;
                button(
                    container(text(lbl).size(11.0).color(dark))
                        .center_x(Length::Fill),
                )
                .padding([5, 8])
                .width(Length::Fill)
                .style(move |_, status| {
                    let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(if active {
                            mint
                        } else if hov {
                            cyan
                        } else {
                            Color::WHITE
                        })),
                        border: Border { color: dark, width: 1.8, radius: 10.0.into() },
                        ..Default::default()
                    }
                })
                .on_press(map_msg(ViewAction::SetPowerMode(id.into())))
                .into()
            };
            let hub_btn = button(
                container(text("Buka Control Hub").size(11.5).color(dark))
                    .width(Length::Fill)
                    .center_x(Length::Fill),
            )
            .padding([6, 10])
            .width(Length::Fill)
            .style(move |_, status| {
                let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov { cyan } else { Color::WHITE })),
                    border: Border { color: dark, width: 2.0, radius: 12.0.into() },
                    ..Default::default()
                }
            })
            .on_press(map_msg(ViewAction::OpenHub));

            let body = column![
                row![
                    ms_icon_box(battery_icon_cp(cap as u8, ac), 28.0, dark, 32.0, 32.0),
                    column![
                        text(format!("{cap}%  ·  {}", if ac { "Charging (AC)" } else { "Discharging" }))
                            .size(13.0)
                            .color(dark),
                        text(format!(
                            "Charge Guard: {}–{}%   •   Fan: {}",
                            args.laptop.battery.charge_start,
                            args.laptop.battery.charge_end,
                            args.laptop.fan_mode
                        ))
                        .size(10.5)
                        .color(Color::from_rgba(dark.r, dark.g, dark.b, 0.78)),
                    ]
                    .spacing(1),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    mode_btn("performance", "Perf"),
                    mode_btn("balanced", "Balanced"),
                    mode_btn("battery", "Battery"),
                ]
                .spacing(6),
                hub_btn,
            ]
            .spacing(8);
            let card = popup_card("BATTERY & POWER", cyan, dark, shadow_col, body.into(), 292.0, close);
            Some(container(card).width(Length::Fill).align_x(Alignment::End).padding([0, 12]).into())
        }
    }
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

fn battery_icon_cp(percent: u8, charging: bool) -> &'static str {
    if charging {
        return "\u{F250}"; // battery_android_frame_bolt
    }
    match percent {
        96..=100 => "\u{F24F}", // battery_android_frame_full
        80..=95 => "\u{F0A1}",  // battery_6_bar
        64..=79 => "\u{F0A0}",  // battery_5_bar
        48..=63 => "\u{F09F}",  // battery_4_bar
        32..=47 => "\u{F09E}",  // battery_3_bar
        18..=31 => "\u{F09D}",  // battery_2_bar
        8..=17 => "\u{F09C}",   // battery_1_bar
        _ => "\u{EBDC}",        // battery_0_bar
    }
}

pub fn view_bar<'a, M>(args: BarViewArgs<'a>, map_msg: fn(ViewAction) -> M) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let BarViewArgs {
        palette,
        laptop,
        niri,
        extras,
        active_icon,
        eq_phase,
        popup,
    } = &args;
    let dark = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let mint = hex_color(&palette.primary);
    let cyan = hex_color(&palette.tertiary);
    let white = Color::WHITE;
    let dim_white = Color::from_rgba(1.0, 1.0, 1.0, 0.36);
    let rose = Color::from_rgb8(0xf7, 0xa6, 0xc0);
    let coral = Color::from_rgb8(0xe0, 0x57, 0x5b);
    let amber = Color::from_rgb8(0xfd, 0xe2, 0x8a);
    let lavender = Color::from_rgb8(0xcb, 0xb8, 0xf0);
    let ws_colors = [cyan, rose, amber, lavender, mint];
    let ps = |fill: Color, pad_x: u16, radius: f32| PillStyle {
        fill,
        border: dark,
        shadow: shadow_col,
        pad_x,
        radius,
        light: false,
    };
    let ps_light = |fill: Color, pad_x: u16, radius: f32| PillStyle {
        fill,
        border: dark,
        shadow: shadow_col,
        pad_x,
        radius,
        light: true,
    };

    let (clock_hm, date_str) = local_hm_and_date();

    // ---------------- LEFT: ActiveWindowKey (REAL APP ICON!) + MediaPill ----------------
    let focused_win = niri.windows.iter().find(|w| w.is_focused);
    let app_raw = focused_win.and_then(|w| w.app_id.as_deref()).unwrap_or("Desktop");
    let app_name = truncate_chars(app_raw, 14);
    let win_title = focused_win
        .and_then(|w| w.title.as_deref())
        .map(|s| truncate_chars(s, 20))
        .unwrap_or_else(|| "Wibu-Shell".into());

    let app_letter = app_raw
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_else(|| "W".into());

    let icon_tile_bg = if matches!(active_icon, ActiveAppIcon::None) {
        dark
    } else {
        Color::WHITE
    };
    let icon_content: Element<'a, M> = match active_icon {
        ActiveAppIcon::Png(h) => iced::widget::image(h.clone())
            .width(18)
            .height(18)
            .content_fit(iced::ContentFit::Contain)
            .into(),
        ActiveAppIcon::Svg(h) => iced::widget::svg(h.clone())
            .width(18)
            .height(18)
            .content_fit(iced::ContentFit::Contain)
            .into(),
        ActiveAppIcon::None => text(app_letter)
            .size(13.0)
            .color(white)
            .line_height(1.0)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .into(),
    };

    let active_pill = sekai_pill(
        row![
            container(icon_content)
                .width(22)
                .height(22)
                .center_x(22)
                .center_y(22)
                .style(move |_| container::Style {
                    background: Some(Background::Color(icon_tile_bg)),
                    border: Border {
                        color: Color::from_rgba(dark.r, dark.g, dark.b, 0.35),
                        width: 1.0,
                        radius: 7.0.into(),
                    },
                    ..Default::default()
                }),
            container(rule::vertical(2))
                .height(18)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(dark.r, dark.g, dark.b, 0.32))),
                    ..Default::default()
                }),
            column![
                text(app_name).size(11.5).color(dark).line_height(1.0),
                text(win_title)
                    .size(8.8)
                    .color(Color::from_rgba(dark.r, dark.g, dark.b, 0.78))
                    .line_height(1.0),
            ]
            .spacing(1),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        ps_light(mint, 8, 14.0),
        Some(map_msg(ViewAction::OpenLauncher)),
    );

    let mut left_zone = row![active_pill].spacing(7).align_y(Alignment::Center);

    if !extras.media_title.is_empty() {
        let track = truncate_chars(&extras.media_title, 18);
        let sub = if !extras.media_artist.is_empty() {
            truncate_chars(&extras.media_artist, 18)
        } else if extras.media_playing {
            "Playing".into()
        } else {
            "Paused".into()
        };
        let play_cp = if extras.media_playing { "\u{E034}" } else { "\u{E037}" };
        let media_pill = sekai_pill(
            row![
                button(ms_icon_box(play_cp, 16.0, white, 22.0, 22.0))
                    .width(22)
                    .height(22)
                    .padding(0)
                    .style(move |_, status| {
                        let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: Some(Background::Color(if hov {
                                mix_col(dark, mint, 0.25)
                            } else {
                                dark
                            })),
                            border: Border {
                                color: Color::from_rgba(1.0, 1.0, 1.0, 0.25),
                                width: 1.0,
                                radius: 7.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(map_msg(ViewAction::MediaToggle)),
                mini_media_btn("\u{E045}", dark, map_msg(ViewAction::MediaPrev)),
                mini_media_btn("\u{E044}", dark, map_msg(ViewAction::MediaNext)),
                container(rule::vertical(2))
                    .height(18)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(dark.r, dark.g, dark.b, 0.32))),
                        ..Default::default()
                    }),
                column![
                    text(track).size(10.8).color(dark).line_height(1.0),
                    text(sub)
                        .size(8.6)
                        .color(Color::from_rgba(dark.r, dark.g, dark.b, 0.78))
                        .line_height(1.0),
                ]
                .spacing(1),
                Canvas::new(EqBarsCanvas {
                    playing: extras.media_playing,
                    phase: *eq_phase,
                    color: dark,
                })
                .width(19)
                .height(16),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            ps_light(cyan, 7, 14.0),
            None,
        );
        left_zone = left_zone.push(media_pill);
    } else {
        let idle_media = sekai_pill(
            row![
                ms_icon("\u{E6EE}", 17.0, dark),
                text("Nothing Playing").size(11.0).color(dark),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            ps_light(mint, 10, 14.0),
            None,
        );
        left_zone = left_zone.push(idle_media);
    }

    // ---------------- CENTER: Status, Weather*, Workspaces, Clock*, Date* ----------------
    let wifi_cp = if extras.wifi_on { "\u{E63E}" } else { "\u{E648}" };
    let bt_cp = if extras.bt_on { "\u{E1A7}" } else { "\u{E1A9}" };
    let spk_cp = if extras.volume_muted || extras.volume_pct == 0 {
        "\u{E04F}"
    } else {
        "\u{E050}"
    };

    let status_pill = sekai_pill(
        row![
            ms_icon(wifi_cp, 17.0, if extras.wifi_on { white } else { dim_white }),
            ms_icon(bt_cp, 17.0, if extras.bt_on { white } else { dim_white }),
            ms_icon(spk_cp, 17.0, if extras.volume_muted { rose } else { white }),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        ps(dark, 9, 15.0),
        Some(map_msg(ViewAction::OpenHub)),
    );

    let weather_cp = match extras.weather_kind.as_str() {
        "sun" => "\u{E81A}",
        "rain" => "\u{F176}",
        _ => "\u{F15C}",
    };
    let weather_pill = sekai_pill(
        row![
            ms_icon(weather_cp, 18.0, white),
            text(extras.weather_temp.clone()).size(12.0).color(white),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
        ps(if *popup == BarPopup::Weather { mix_col(dark, cyan, 0.28) } else { dark }, 9, 15.0),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Weather))),
    );

    let mut ws_row = row![].spacing(5).align_y(Alignment::Center);
    for (i, ws) in niri.workspaces.iter().enumerate() {
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        let active = ws.is_focused || ws.is_active;
        let occupied = niri.windows.iter().any(|w| w.workspace_id == Some(ws.id));
        let sz = if active { 42.0 } else { 36.0 };
        let fill = if active {
            ws_colors[i % ws_colors.len()]
        } else if occupied {
            mint
        } else {
            Color::from_rgb8(0xde, 0xf2, 0xef)
        };
        let ws_btn = button(
            iced::widget::Stack::new()
                .push(
                    container(
                        text(label)
                            .size(if active { 14.5 } else { 12.5 })
                            .color(dark)
                            .line_height(1.0)
                            .align_x(iced::alignment::Horizontal::Center)
                            .align_y(iced::alignment::Vertical::Center),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
                )
                .push_under(
                    Canvas::new(KeycapTextureCanvas {
                        top_col: mix_col(fill, Color::WHITE, 0.30),
                        bot_col: mix_col(fill, dark, 0.14),
                        radius: sz * 0.5,
                        light_mode: true,
                        is_circle: true,
                    })
                    .width(Length::Fill)
                    .height(Length::Fill),
                ),
        )
        .width(sz)
        .height(sz)
        .padding(if active { 4.0 } else { 3.5 })
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hov {
                    Color::from_rgb8(0xff, 0xf5, 0xf8)
                } else {
                    white
                })),
                border: Border {
                    color: dark,
                    width: if active { 2.8 } else { 2.5 },
                    radius: 999.0.into(),
                },
                shadow: Shadow {
                    color: shadow_col,
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            }
        })
        .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)));
        ws_row = ws_row.push(ws_btn);
    }

    let cal_active = *popup == BarPopup::Calendar;
    let clock_pill = sekai_pill(
        text(clock_hm).size(12.5).color(white).into(),
        ps(if cal_active { mix_col(dark, rose, 0.28) } else { dark }, 10, 15.0),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Calendar))),
    );

    let date_pill = sekai_pill(
        row![
            ms_icon("\u{EBCC}", 16.0, white),
            text(date_str).size(11.5).color(white),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
        ps(if cal_active { mix_col(dark, rose, 0.28) } else { dark }, 9, 15.0),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Calendar))),
    );

    // ---------------- RIGHT: Resources*, Full SekaiPop UtilKeys, Battery* ----------------
    let res_pill = sekai_pill(
        row![
            ms_icon("\u{E9E4}", 15.0, mint),
            text(format!("{}%", extras.cpu_pct)).size(11.0).color(white),
            ms_icon("\u{E322}", 15.0, cyan),
            text(format!("{}%", extras.ram_pct)).size(11.0).color(white),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
        .into(),
        ps(if *popup == BarPopup::Resources { mix_col(dark, mint, 0.28) } else { dark }, 8, 15.0),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Resources))),
    );

    let tool_hover = Color::from_rgba(1.0, 1.0, 1.0, 0.16);
    let profile_cp = match laptop.mode.as_str() {
        "performance" => "\u{E9E4}", // speed
        "battery" => "\u{EC1A}",     // energy_savings_leaf
        _ => "\u{EAF6}",             // balance
    };
    let profile_lit = (laptop.mode == "performance").then_some(Color::from_rgba(rose.r, rose.g, rose.b, 0.30));
    let mic_cp = if extras.mic_muted { "\u{E02B}" } else { "\u{E31D}" };
    let mic_lit = extras.mic_muted.then_some(Color::from_rgba(rose.r, rose.g, rose.b, 0.35));
    let rec_cp = if extras.recording { "\u{E047}" } else { "\u{F679}" };
    let rec_lit = extras.recording.then_some(Color::from_rgba(coral.r, coral.g, coral.b, 0.45));

    let utils_pill = sekai_pill(
        row![
            util_key("\u{F7D2}", white, None, tool_hover, map_msg(ViewAction::RunCommand("screenshot"))),
            util_key("\u{E3B8}", white, None, tool_hover, map_msg(ViewAction::RunCommand("picker"))),
            util_key(mic_cp, if extras.mic_muted { rose } else { white }, mic_lit, tool_hover, map_msg(ViewAction::ToggleMic)),
            util_key(profile_cp, if laptop.mode == "performance" { rose } else { mint }, profile_lit, tool_hover, map_msg(ViewAction::CyclePowerMode)),
            util_key(rec_cp, if extras.recording { coral } else { white }, rec_lit, tool_hover, map_msg(ViewAction::RunCommand("record"))),
            util_key("\u{E1BC}", white, None, tool_hover, map_msg(ViewAction::RunCommand("wallpapers"))),
            util_key("\u{E9B0}", white, None, tool_hover, map_msg(ViewAction::RunCommand("overview"))),
            util_key("\u{E5C3}", mint, None, tool_hover, map_msg(ViewAction::OpenLauncher)),
            util_key("\u{E429}", mint, None, tool_hover, map_msg(ViewAction::OpenHub)),
            util_key("\u{F8C7}", rose, None, Color::from_rgba(rose.r, rose.g, rose.b, 0.22), map_msg(ViewAction::OpenPowerMenu)),
        ]
        .spacing(1)
        .align_y(Alignment::Center)
        .into(),
        ps(dark, 5, 15.0),
        None,
    );

    let cap = laptop.power_supply.battery_capacity.clamp(0, 100) as u8;
    let ac = laptop.power_supply.ac_online;
    let bat_col = if cap <= 15 && !ac { coral } else { white };
    let bat_pill = sekai_pill(
        row![
            ms_icon(battery_icon_cp(cap, ac), 18.0, bat_col),
            text(format!("{cap}%")).size(12.0).color(white),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
        .into(),
        ps(if *popup == BarPopup::Battery { mix_col(dark, cyan, 0.28) } else { dark }, 9, 15.0),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Battery))),
    );

    let bar_row = container(
        row![
            container(left_zone)
                .width(Length::FillPortion(3))
                .align_x(Alignment::Start),
            row![status_pill, weather_pill, ws_row, clock_pill, date_pill]
                .spacing(6)
                .align_y(Alignment::Center),
            container(
                row![res_pill, utils_pill, bat_pill]
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .width(Length::FillPortion(3))
            .align_x(Alignment::End),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .height(54)
    .padding([3, 4])
    .width(Length::Fill);

    if let Some(pop) = build_bar_popup(&args, dark, shadow_col, mint, cyan, rose, map_msg) {
        column![
            bar_row,
            container(pop).padding(iced::Padding {
                top: 6.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            }),
        ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        bar_row.into()
    }
}
