use crate::config::{ActiveAppIcon, local_calendar_info, local_hm_and_date};
use crate::desktop_info::DesktopExtras;
use crate::theme::hex_color;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{Space, button, column, container, float, row, rule, text};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Point, Radians,
    Rectangle, Shadow, Size, Vector,
};
use std::time::Instant;
use wibu_proto::{LaptopStatus, NiriSnapshot, NotificationSnapshot, ThemePalette};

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
    Media,
    Calendar,
    Weather,
    Resources,
    Battery,
    Notifications,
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
    NotifyToggleDnd,
    NotifyClear,
    NotifyDismiss(u32),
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

const BOLD_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Google Sans Flex"),
    weight: iced::font::Weight::ExtraBold,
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

fn v_grad(top: Color, bot: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        iced::gradient::Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, top)
            .add_stop(1.0, bot),
    ))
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

// ---------------------------------------------------------------------------
// Animated OSD state (persistent surface -> instant pop-in!)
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
// OSD Canvas (SekaiPop OSDIndicator.qml faithful)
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
                "\u{E81A}"
            } else if low.contains("mic") {
                "\u{E31D}"
            } else if self.muted {
                "\u{E04F}"
            } else {
                "\u{E050}"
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
                font: BOLD_FONT,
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
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

            draw_slanted_segments(
                frame,
                Rectangle::new(Point::new(px + 14.0, py + ph - 26.0), Size::new(pw - 28.0, 14.0)),
                (self.shown_value / 100.0).clamp(0.0, 1.0),
                if self.muted {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.45)
                } else {
                    Color::WHITE
                },
                self.border_col,
            );
        });
        vec![geom]
    }
}

fn draw_slanted_segments(
    frame: &mut canvas::Frame,
    rect: Rectangle,
    fill_val: f32,
    lit_col: Color,
    border_col: Color,
) {
    let segs = 10usize;
    let gap = 5.0;
    let skew = 4.5;
    let seg_w = (rect.width - gap * ((segs - 1) as f32) - skew) / (segs as f32);
    for i in 0..segs {
        let sx = rect.x + (i as f32) * (seg_w + gap);
        let seg_start = (i as f32) / (segs as f32);
        let seg_end = ((i + 1) as f32) / (segs as f32);
        let frac = ((fill_val - seg_start) / (seg_end - seg_start)).clamp(0.0, 1.0);
        let slot = slanted_poly(sx, rect.y, seg_w, rect.height, skew);
        frame.fill(&slot, Color::from_rgba(border_col.r, border_col.g, border_col.b, 0.20));
        if frac > 0.01 {
            let lit = slanted_poly(sx, rect.y, seg_w * frac, rect.height, skew);
            frame.fill(&lit, lit_col);
            frame.stroke(&lit, Stroke::default().with_color(border_col).with_width(1.6));
        }
    }
}

struct SlantedGaugeWidget {
    frac: f32,
    lit_col: Color,
    border_col: Color,
}

impl<M> canvas::Program<M> for SlantedGaugeWidget {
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
        draw_slanted_segments(
            &mut frame,
            Rectangle::new(
                Point::new(2.0, 2.0),
                Size::new((bounds.width - 4.0).max(40.0), (bounds.height - 4.0).max(10.0)),
            ),
            self.frac.clamp(0.0, 1.0),
            self.lit_col,
            self.border_col,
        );
        vec![frame.into_geometry()]
    }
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
// Authentic SekaiPop Pill (Pill.qml: clean matte fill/gradient, thick white ring,
// 3px dark teal outline, 4px straight downward hard drop shadow — ZERO noisy dots!)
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
                3.5 + s * (max_h - 3.5)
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
    bg: Background,
    border: Color,
    shadow: Color,
    inner_rim: Color,
    ring_hover: Color,
    ring: f32,
    pad_x: u16,
    radius: f32,
}

fn sekai_pill<'a, M: Clone + 'a>(
    inner: Element<'a, M>,
    st: PillStyle,
    on_press: Option<M>,
) -> Element<'a, M> {
    let height = 39.0_f32;
    let border_w = 2.8_f32;
    // In iced, border draws inside padding -> add border_w so visible white ring is genuinely `st.ring` px thick!
    let pad = border_w + st.ring;
    let inner_r = (st.radius - pad).max(4.0);
    let inner_box = container(inner)
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .padding([0, st.pad_x])
        .style(move |_| container::Style {
            background: Some(st.bg),
            border: Border {
                color: st.inner_rim,
                width: if st.inner_rim.a > 0.01 { 1.1 } else { 0.0 },
                radius: inner_r.into(),
            },
            ..Default::default()
        });

    let shadow = Shadow {
        color: st.shadow,
        offset: Vector::new(0.0, 4.0),
        blur_radius: 0.0,
    };

    if let Some(msg) = on_press {
        button(inner_box)
            .height(height)
            .padding(pad)
            .style(move |_, status| {
                let pressed = matches!(status, button::Status::Pressed);
                let hov = matches!(status, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if hov {
                        st.ring_hover
                    } else {
                        Color::WHITE
                    })),
                    border: Border {
                        color: st.border,
                        width: border_w,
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
            .padding(pad)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::WHITE)),
                border: Border {
                    color: st.border,
                    width: border_w,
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
                    radius: 7.0.into(),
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
    pub notifications: &'a NotificationSnapshot,
    pub active_icon: &'a ActiveAppIcon,
    pub album_art: Option<&'a iced::widget::image::Handle>,
    pub eq_phase: f32,
    pub popup: BarPopup,
    pub popup_y: f32,
}

// ---------------------------------------------------------------------------
// Authentic SekaiPop Popup Frame & SekaiPlate Header
// ---------------------------------------------------------------------------

fn sekai_plate<'a, M: 'a>(
    inner: Element<'a, M>,
    top_col: Color,
    bot_col: Color,
    border: Color,
    shadow: Color,
) -> Element<'a, M> {
    container(inner)
        .width(Length::Fill)
        .padding([12, 14])
        .style(move |_| container::Style {
            background: Some(v_grad(top_col, bot_col)),
            border: Border {
                color: border,
                width: 2.6,
                radius: 18.0.into(),
            },
            shadow: Shadow {
                color: shadow,
                offset: Vector::new(0.0, 4.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
}

fn stamp_badge<'a, M: 'a>(label: String, fill: Color, ink: Color, border: Color) -> Element<'a, M> {
    container(text(label).size(10.5).color(ink).line_height(1.0))
        .padding([4, 9])
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: border,
                width: 2.0,
                radius: 999.0.into(),
            },
            shadow: Shadow {
                color: border,
                offset: Vector::new(0.0, 2.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
}

fn sekai_popup_frame<'a, M: Clone + 'a>(
    body: Element<'a, M>,
    dark: Color,
    shadow_col: Color,
    surface: Color,
    width: f32,
) -> Element<'a, M> {
    let inner = container(body)
        .padding(14)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(surface)),
            border: Border {
                color: dark,
                width: 2.2,
                radius: 19.0.into(),
            },
            ..Default::default()
        });

    container(inner)
        .width(width)
        .padding(5)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            border: Border {
                color: dark,
                width: 3.0,
                radius: 24.0.into(),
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

fn load_tier(pct: u8) -> (&'static str, Color, Color) {
    if pct >= 90 {
        ("MAXED", Color::from_rgb8(0xe0, 0x57, 0x5b), Color::WHITE)
    } else if pct >= 75 {
        ("HEAVY", Color::from_rgb8(0xff, 0x9e, 0xcb), Color::from_rgb8(0x04, 0x36, 0x39))
    } else if pct >= 50 {
        ("BUSY", Color::from_rgb8(0xff, 0xe0, 0x66), Color::from_rgb8(0x04, 0x36, 0x39))
    } else if pct >= 20 {
        ("STEADY", Color::from_rgb8(0x80, 0xd5, 0xd3), Color::from_rgb8(0x04, 0x36, 0x39))
    } else {
        ("CHILL", Color::from_rgb8(0x80, 0xd5, 0xd3), Color::from_rgb8(0x04, 0x36, 0x39))
    }
}

fn bat_tier(pct: u8, plugged: bool) -> (&'static str, Color) {
    if pct >= 98 && plugged {
        ("ALL PERFECT", Color::from_rgb8(0xff, 0xe0, 0x66))
    } else if pct >= 80 {
        ("PERFECT", Color::from_rgb8(0x80, 0xd5, 0xd3))
    } else if pct >= 60 {
        ("GREAT", Color::from_rgb8(0xff, 0x9e, 0xcb))
    } else if pct >= 40 {
        ("GOOD", Color::from_rgb8(0xa5, 0xe6, 0xa5))
    } else if pct >= 20 {
        ("BAD", Color::from_rgb8(0xb3, 0x9d, 0xdb))
    } else {
        ("MISS", Color::from_rgb8(0xe0, 0x57, 0x5b))
    }
}

fn keycap_btn<'a, M: Clone + 'a>(
    label: Element<'a, M>,
    bg: Color,
    hover_bg: Color,
    dark: Color,
    pressed_look: bool,
    on_press: M,
) -> Element<'a, M> {
    button(
        container(label)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .align_y(Alignment::Center),
    )
    .padding([7, 10])
    .width(Length::Fill)
    .style(move |_, status| {
        let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hov { hover_bg } else { bg })),
            border: Border {
                color: dark,
                width: 2.2,
                radius: 12.0.into(),
            },
            shadow: Shadow {
                color: dark,
                offset: Vector::new(0.0, if pressed_look { 1.0 } else { 3.0 }),
                blur_radius: 0.0,
            },
            ..Default::default()
        }
    })
    .on_press(on_press)
    .into()
}

fn fmt_mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[derive(Clone, Copy)]
struct BarTheme {
    dark: Color,
    shadow: Color,
    mint: Color,
    cyan: Color,
    rose: Color,
    surface: Color,
}

fn build_bar_popup<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    t: BarTheme,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
    let BarTheme {
        dark,
        shadow: shadow_col,
        mint,
        cyan,
        rose,
        surface,
    } = t;
    let white = Color::WHITE;
    match args.popup {
        BarPopup::None => None,
        BarPopup::Media => {
            let ex = args.extras;
            let art_box: Element<'a, M> = if let Some(h) = args.album_art {
                iced::widget::image((*h).clone())
                    .width(86)
                    .height(86)
                    .content_fit(ContentFit::Cover)
                    .into()
            } else {
                container(ms_icon_box("\u{E6EE}", 42.0, white, 86.0, 86.0))
                    .width(86)
                    .height(86)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dark)),
                        ..Default::default()
                    })
                    .into()
            };
            let title = if ex.media_title.is_empty() {
                "Nothing Playing".into()
            } else {
                truncate_chars(&ex.media_title, 26)
            };
            let artist = if ex.media_artist.is_empty() {
                if ex.media_player.is_empty() {
                    "Tidak ada player".into()
                } else {
                    ex.media_player.clone()
                }
            } else {
                truncate_chars(&ex.media_artist, 26)
            };
            let plate = sekai_plate(
                row![
                    container(art_box)
                        .width(90)
                        .height(90)
                        .padding(2)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(white)),
                            border: Border {
                                color: dark,
                                width: 2.2,
                                radius: 14.0.into(),
                            },
                            ..Default::default()
                        }),
                    column![
                        stamp_badge(
                            if ex.media_player.is_empty() {
                                "MEDIA".into()
                            } else {
                                ex.media_player.to_ascii_uppercase()
                            },
                            white,
                            dark,
                            dark
                        ),
                        text(title).size(15.0).color(dark).line_height(1.1),
                        text(artist)
                            .size(11.5)
                            .color(Color::from_rgba(dark.r, dark.g, dark.b, 0.80)),
                    ]
                    .spacing(6)
                    .width(Length::Fill),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .into(),
                mint,
                cyan,
                dark,
                shadow_col,
            );
            let frac = if ex.media_len_secs > 0 {
                (ex.media_pos_secs as f32 / ex.media_len_secs as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let prog = column![
                row![
                    text(fmt_mmss(ex.media_pos_secs)).size(11.0).color(dark),
                    Space::new().width(Length::Fill),
                    text(if ex.media_len_secs > 0 {
                        fmt_mmss(ex.media_len_secs)
                    } else {
                        "--:--".into()
                    })
                    .size(11.0)
                    .color(dark),
                ],
                Canvas::new(SlantedGaugeWidget {
                    frac,
                    lit_col: mint,
                    border_col: dark,
                })
                .width(Length::Fill)
                .height(16),
            ]
            .spacing(4);
            let controls = row![
                keycap_btn(ms_icon_box("\u{E045}", 22.0, dark, 24.0, 22.0), white, cyan, dark, false, map_msg(ViewAction::MediaPrev)),
                keycap_btn(
                    ms_icon_box(if ex.media_playing { "\u{E034}" } else { "\u{E037}" }, 24.0, white, 26.0, 22.0),
                    dark,
                    mix_col(dark, mint, 0.25),
                    dark,
                    ex.media_playing,
                    map_msg(ViewAction::MediaToggle)
                ),
                keycap_btn(ms_icon_box("\u{E044}", 22.0, dark, 24.0, 22.0), white, cyan, dark, false, map_msg(ViewAction::MediaNext)),
            ]
            .spacing(8);

            let card = sekai_popup_frame(
                column![plate, prog, controls].spacing(12).into(),
                dark,
                shadow_col,
                surface,
                340.0,
            );
            Some(container(card).width(Length::Fill).align_x(Alignment::Start).padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: 10.0 }).into())
        }
        BarPopup::Calendar => {
            let cal = local_calendar_info();
            let (hm, dt) = local_hm_and_date();
            let plate = sekai_plate(
                row![
                    column![
                        text(hm).size(30.0).color(white).line_height(1.0),
                        text(dt).size(12.0).color(dark),
                    ]
                    .spacing(3),
                    Space::new().width(Length::Fill),
                    stamp_badge(cal.month_year.to_ascii_uppercase(), white, dark, dark),
                ]
                .align_y(Alignment::Center)
                .into(),
                mint,
                cyan,
                dark,
                shadow_col,
            );

            let mut grid = column![].spacing(4);
            let mut hdr = row![].spacing(4);
            for d in ["SEN", "SEL", "RAB", "KAM", "JUM", "SAB", "MIN"] {
                hdr = hdr.push(
                    container(text(d).size(9.5).color(Color::from_rgba(dark.r, dark.g, dark.b, 0.65)))
                        .width(36)
                        .center_x(36),
                );
            }
            grid = grid.push(hdr);

            let mut day = 1u32;
            let mut slot = 0u32;
            while day <= cal.days_in_month {
                let mut wk = row![].spacing(4);
                for _ in 0..7 {
                    if slot < cal.first_weekday_mon0 || day > cal.days_in_month {
                        wk = wk.push(Space::new().width(36).height(25));
                    } else {
                        let is_today = day == cal.today;
                        wk = wk.push(
                            container(
                                text(format!("{day}"))
                                    .size(11.5)
                                    .color(dark)
                                    .line_height(1.0)
                                    .align_x(iced::alignment::Horizontal::Center)
                                    .align_y(iced::alignment::Vertical::Center),
                            )
                            .width(36)
                            .height(25)
                            .center_x(36)
                            .center_y(25)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(if is_today {
                                    rose
                                } else {
                                    white
                                })),
                                border: Border {
                                    color: if is_today {
                                        dark
                                    } else {
                                        Color::from_rgba(dark.r, dark.g, dark.b, 0.16)
                                    },
                                    width: if is_today { 2.2 } else { 1.0 },
                                    radius: 9.0.into(),
                                },
                                shadow: if is_today {
                                    Shadow {
                                        color: dark,
                                        offset: Vector::new(0.0, 2.0),
                                        blur_radius: 0.0,
                                    }
                                } else {
                                    Shadow::default()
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
            let card = sekai_popup_frame(
                column![plate, grid].spacing(12).into(),
                dark,
                shadow_col,
                surface,
                316.0,
            );
            Some(container(card).width(Length::Fill).center_x(Length::Fill).into())
        }
        BarPopup::Weather => {
            let ex = args.extras;
            let icon_cp = match ex.weather_kind.as_str() {
                "sun" => "\u{E81A}",
                "rain" => "\u{F176}",
                _ => "\u{F15C}",
            };
            let plate = sekai_plate(
                row![
                    column![
                        text(ex.weather_temp.clone()).size(34.0).color(white).line_height(1.0),
                        text(format!("{}  ·  H:{} L:{}", ex.weather_label, ex.weather_high, ex.weather_low))
                            .size(11.5)
                            .color(dark),
                        stamp_badge("OWABONG PURBALINGGA".into(), white, dark, dark),
                    ]
                    .spacing(5)
                    .width(Length::Fill),
                    container(ms_icon_box(icon_cp, 38.0, white, 58.0, 58.0))
                        .width(58)
                        .height(58)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark)),
                            border: Border {
                                color: white,
                                width: 3.0,
                                radius: 999.0.into(),
                            },
                            shadow: Shadow {
                                color: shadow_col,
                                offset: Vector::new(0.0, 3.0),
                                blur_radius: 0.0,
                            },
                            ..Default::default()
                        }),
                ]
                .align_y(Alignment::Center)
                .into(),
                cyan,
                mint,
                dark,
                shadow_col,
            );

            let gauge_tile = |ic: &'static str, lbl: &'static str, val: String| -> Element<'a, M> {
                container(
                    column![
                        row![ms_icon_box(ic, 15.0, dark, 16.0, 16.0), text(lbl).size(9.5).color(Color::from_rgba(dark.r, dark.g, dark.b, 0.7))]
                            .spacing(3)
                            .align_y(Alignment::Center),
                        text(val).size(13.5).color(dark),
                    ]
                    .spacing(3)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 6])
                .style(move |_| container::Style {
                    background: Some(Background::Color(white)),
                    border: Border {
                        color: dark,
                        width: 2.0,
                        radius: 13.0.into(),
                    },
                    shadow: Shadow {
                        color: dark,
                        offset: Vector::new(0.0, 2.5),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                })
                .into()
            };

            let gauges = row![
                gauge_tile("\u{E798}", "HUMIDITY", format!("{}%", ex.weather_humidity)),
                gauge_tile("\u{EFD8}", "WIND", ex.weather_wind.clone()),
                gauge_tile("\u{F076}", "FEELS", ex.weather_feels.clone()),
            ]
            .spacing(8);

            let mut fc_col = column![].spacing(5);
            for d in ex.forecast.iter().take(4) {
                let dcp = match d.kind.as_str() {
                    "sun" => "\u{E81A}",
                    "rain" => "\u{F176}",
                    _ => "\u{F15C}",
                };
                fc_col = fc_col.push(
                    container(
                        row![
                            text(d.day.clone()).size(11.5).color(dark).width(54),
                            ms_icon_box(dcp, 17.0, dark, 20.0, 18.0),
                            Space::new().width(Length::Fill),
                            text(format!("{}° / {}°", d.low, d.high)).size(11.5).color(dark),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([5, 10])
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(white)),
                        border: Border {
                            color: Color::from_rgba(dark.r, dark.g, dark.b, 0.25),
                            width: 1.5,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    }),
                );
            }

            let card = sekai_popup_frame(
                column![plate, gauges, fc_col].spacing(10).into(),
                dark,
                shadow_col,
                surface,
                340.0,
            );
            Some(container(card).width(Length::Fill).center_x(Length::Fill).into())
        }
        BarPopup::Resources => {
            let ex = args.extras;
            let tel = &args.laptop.telemetry;
            let (cpu_word, cpu_col, cpu_ink) = load_tier(ex.cpu_pct);
            let (mem_word, mem_col, mem_ink) = load_tier(ex.ram_pct);

            let cpu_plate = sekai_plate(
                column![
                    row![
                        ms_icon_box("\u{E9E4}", 18.0, cpu_ink, 20.0, 18.0),
                        text("CPU").size(11.5).color(cpu_ink),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    text(format!("{}%", ex.cpu_pct)).size(28.0).color(cpu_ink).line_height(1.0),
                    stamp_badge(cpu_word.into(), white, dark, dark),
                ]
                .spacing(5)
                .into(),
                mix_col(cpu_col, white, 0.16),
                cpu_col,
                dark,
                shadow_col,
            );
            let mem_plate = sekai_plate(
                column![
                    row![
                        ms_icon_box("\u{E322}", 18.0, mem_ink, 20.0, 18.0),
                        text("RAM").size(11.5).color(mem_ink),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    text(format!("{}%", ex.ram_pct)).size(28.0).color(mem_ink).line_height(1.0),
                    stamp_badge(mem_word.into(), white, dark, dark),
                ]
                .spacing(5)
                .into(),
                mix_col(mem_col, white, 0.16),
                mem_col,
                dark,
                shadow_col,
            );

            let gauge_block = |lbl: &str, pct: u8, col: Color| -> Element<'a, M> {
                column![
                    row![
                        text(lbl.to_string()).size(10.5).color(dark),
                        Space::new().width(Length::Fill),
                        text(format!("{pct}%")).size(10.5).color(dark),
                    ],
                    Canvas::new(SlantedGaugeWidget {
                        frac: (pct as f32) / 100.0,
                        lit_col: col,
                        border_col: dark,
                    })
                    .width(Length::Fill)
                    .height(15),
                ]
                .spacing(3)
                .into()
            };

            let meta_row = row![
                stamp_badge(format!("{:.1} / {:.1} GB", ex.mem_used_gb, ex.mem_total_gb), white, dark, dark),
                Space::new().width(Length::Fill),
                stamp_badge(format!("{}°C / {}°C", tel.cpu_temp, tel.gpu_temp), white, dark, dark),
            ]
            .align_y(Alignment::Center);

            let btop_btn = keycap_btn(
                text("Buka btop Monitor").size(11.5).color(dark).into(),
                white,
                mint,
                dark,
                false,
                map_msg(ViewAction::RunCommand("monitor")),
            );

            let card = sekai_popup_frame(
                column![
                    row![cpu_plate, mem_plate].spacing(10),
                    gauge_block("CPU LOAD", ex.cpu_pct, cpu_col),
                    gauge_block("MEMORY LOAD", ex.ram_pct, mem_col),
                    meta_row,
                    btop_btn,
                ]
                .spacing(9)
                .into(),
                dark,
                shadow_col,
                surface,
                336.0,
            );
            Some(container(card).width(Length::Fill).align_x(Alignment::End).padding(iced::Padding { top: 0.0, right: 10.0, bottom: 0.0, left: 0.0 }).into())
        }
        BarPopup::Battery => {
            let cap = args.laptop.power_supply.battery_capacity.clamp(0, 100) as u8;
            let ac = args.laptop.power_supply.ac_online;
            let (word, tier_col) = bat_tier(cap, ac);
            let num_col = if cap <= 20 && !ac { Color::WHITE } else { dark };

            let plate = sekai_plate(
                row![
                    column![
                        text(format!("{cap}%")).size(34.0).color(num_col).line_height(1.0),
                        text(if ac {
                            "Charging (AC)"
                        } else {
                            "On Battery"
                        })
                        .size(11.5)
                        .color(num_col),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    column![
                        stamp_badge(word.into(), white, dark, dark),
                        ms_icon_box(battery_icon_cp(cap, ac), 28.0, num_col, 32.0, 28.0),
                    ]
                    .spacing(4)
                    .align_x(Alignment::End),
                ]
                .align_y(Alignment::Center)
                .into(),
                mix_col(tier_col, white, 0.16),
                tier_col,
                dark,
                shadow_col,
            );

            let gauge = Canvas::new(SlantedGaugeWidget {
                frac: (cap as f32) / 100.0,
                lit_col: tier_col,
                border_col: dark,
            })
            .width(Length::Fill)
            .height(17);

            let cur_mode = args.laptop.mode.as_str();
            let mode_key = |id: &'static str, lbl: &'static str| {
                let on = cur_mode == id;
                keycap_btn(
                    text(lbl).size(11.5).color(dark).into(),
                    if on { mint } else { white },
                    cyan,
                    dark,
                    on,
                    map_msg(ViewAction::SetPowerMode(id.into())),
                )
            };

            let guard = row![
                stamp_badge(
                    format!(
                        "GUARD {}–{}%",
                        args.laptop.battery.charge_start, args.laptop.battery.charge_end
                    ),
                    white,
                    dark,
                    dark
                ),
                Space::new().width(Length::Fill),
                stamp_badge(format!("FAN: {}", args.laptop.fan_mode.to_ascii_uppercase()), white, dark, dark),
            ];

            let hub_btn = keycap_btn(
                text("Buka Control Hub").size(11.5).color(dark).into(),
                white,
                cyan,
                dark,
                false,
                map_msg(ViewAction::OpenHub),
            );

            let card = sekai_popup_frame(
                column![
                    plate,
                    gauge,
                    row![
                        mode_key("battery", "Saver"),
                        mode_key("balanced", "Balanced"),
                        mode_key("performance", "Boost"),
                    ]
                    .spacing(6),
                    guard,
                    hub_btn,
                ]
                .spacing(9)
                .into(),
                dark,
                shadow_col,
                surface,
                336.0,
            );
            Some(container(card).width(Length::Fill).align_x(Alignment::End).padding(iced::Padding { top: 0.0, right: 10.0, bottom: 0.0, left: 0.0 }).into())
        }
        BarPopup::Notifications => {
            let card = crate::notify::view_notify_history(
                args.palette,
                args.notifications,
                map_msg(ViewAction::NotifyToggleDnd),
                map_msg(ViewAction::NotifyClear),
                move |id| map_msg(ViewAction::NotifyDismiss(id)),
            );
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 80.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .into(),
            )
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
        return "\u{F250}";
    }
    match percent {
        96..=100 => "\u{F24F}",
        80..=95 => "\u{F0A1}",
        64..=79 => "\u{F0A0}",
        48..=63 => "\u{F09F}",
        32..=47 => "\u{F09E}",
        18..=31 => "\u{F09D}",
        8..=17 => "\u{F09C}",
        _ => "\u{EBDC}",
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
        notifications,
        active_icon,
        album_art,
        eq_phase,
        popup,
        popup_y,
    } = &args;
    let dark = hex_color(&palette.sticker_border);
    let deep = hex_color(&palette.deep);
    let primary_cont = hex_color(&palette.primary_cont);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let surface = hex_color(&palette.light_surface);
    let surface_var = hex_color(&palette.light_surface_var);
    let mint = hex_color(&palette.primary);
    let accent_hi = hex_color(&palette.light_accent);
    let cyan = hex_color(&palette.tertiary);
    let white = Color::WHITE;
    let dim_white = Color::from_rgba(1.0, 1.0, 1.0, 0.36);
    // 100% adaptive semantic hues derived straight from live wallpaper ThemePalette!
    let rose = hex_color(&palette.red);
    let coral = mix_col(hex_color(&palette.red), Color::from_rgb8(0xdc, 0x3b, 0x45), 0.45);
    let amber = hex_color(&palette.yellow);
    let lavender = hex_color(&palette.magenta);
    let green = hex_color(&palette.green);
    let ring_hover = mix_col(accent_hi, white, 0.72);
    let inner_bevel = Color::from_rgba(accent_hi.r, accent_hi.g, accent_hi.b, 0.30);
    let ws_colors = [cyan, rose, amber, lavender, green, mint];

    // Tonal enamel dark pill (subtle top-to-bottom depth + inner luminous hairline — never flat!)
    let chip_ps = |fill: Color, pad_x: u16| PillStyle {
        bg: v_grad(mix_col(fill, primary_cont, 0.35), mix_col(fill, deep, 0.55)),
        border: dark,
        shadow: shadow_col,
        inner_rim: inner_bevel,
        ring_hover,
        ring: 2.6,
        pad_x,
        radius: 15.0,
    };
    let grad_ps = |top: Color, bot: Color, pad_x: u16, ring: f32| PillStyle {
        bg: v_grad(top, bot),
        border: dark,
        shadow: shadow_col,
        inner_rim: Color::from_rgba(1.0, 1.0, 1.0, 0.55),
        ring_hover,
        ring,
        pad_x,
        radius: 15.0,
    };

    let (clock_hm, date_str) = local_hm_and_date();

    // ---------------- LEFT: ActiveWindowKey + MediaPill (SekaiPop clean mint->cyan!) ----------------
    let focused_win = niri.windows.iter().find(|w| w.is_focused);
    let app_raw = focused_win.and_then(|w| w.app_id.as_deref()).unwrap_or("Desktop");
    let raw_title = focused_win.and_then(|w| w.title.as_deref()).unwrap_or("");
    let pretty_app = if app_raw.starts_with("chrome-") || app_raw.starts_with("chromium-") {
        if !raw_title.is_empty() {
            raw_title.split(" - ").last().unwrap_or(raw_title).trim()
        } else {
            "Web App"
        }
    } else {
        app_raw.rsplit('.').next().unwrap_or(app_raw)
    };
    let app_name = truncate_chars(pretty_app, 16);
    let win_title = if raw_title.is_empty() {
        "Wibu-Shell".into()
    } else {
        truncate_chars(raw_title, 22)
    };

    let app_letter = app_raw
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_else(|| "W".into());

    let icon_el: Element<'a, M> = match active_icon {
        ActiveAppIcon::Png(h) => iced::widget::image(h.clone())
            .width(20)
            .height(20)
            .content_fit(ContentFit::Contain)
            .into(),
        ActiveAppIcon::Svg(h) => iced::widget::svg(h.clone())
            .width(20)
            .height(20)
            .content_fit(ContentFit::Contain)
            .into(),
        ActiveAppIcon::None => container(
            text(app_letter)
                .size(13.0)
                .color(white)
                .line_height(1.0)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .width(22)
        .height(22)
        .center_x(22)
        .center_y(22)
        .style(move |_| container::Style {
            background: Some(Background::Color(dark)),
            border: Border {
                radius: 7.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into(),
    };

    let active_pill = sekai_pill(
        row![
            icon_el,
            column![
                text(app_name).font(BOLD_FONT).size(11.5).color(dark).line_height(1.0),
                text(win_title)
                    .size(8.6)
                    .color(Color::from_rgba(dark.r, dark.g, dark.b, 0.78))
                    .line_height(1.0),
            ]
            .spacing(1),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into(),
        grad_ps(mint, cyan, 9, 2.8),
        Some(map_msg(ViewAction::OpenLauncher)),
    );

    let media_active = !extras.media_title.is_empty();
    let media_pill = if media_active {
        let track = truncate_chars(&extras.media_title, 22);
        let sub = if !extras.media_artist.is_empty() {
            truncate_chars(&extras.media_artist, 22)
        } else if extras.media_playing {
            "Playing".into()
        } else {
            "Paused".into()
        };
        let art_el: Element<'a, M> = if let Some(h) = album_art {
            container(
                iced::widget::image((*h).clone())
                    .width(28)
                    .height(28)
                    .content_fit(ContentFit::Cover),
            )
            .width(28)
            .height(28)
            .clip(true)
            .style(|_| container::Style {
                border: Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
        } else {
            ms_icon_box("\u{E6EE}", 18.0, dark, 24.0, 24.0)
        };
        sekai_pill(
            row![
                art_el,
                container(rule::vertical(2))
                    .height(22)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dark)),
                        ..Default::default()
                    }),
                column![
                    text(track).font(BOLD_FONT).size(11.2).color(dark).line_height(1.0),
                    text(sub)
                        .size(8.6)
                        .color(Color::from_rgba(dark.r, dark.g, dark.b, 0.80))
                        .line_height(1.0),
                ]
                .spacing(1),
                Canvas::new(EqBarsCanvas {
                    playing: extras.media_playing,
                    phase: *eq_phase,
                    color: dark,
                })
                .width(18)
                .height(14),
            ]
            .spacing(7)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(mint, cyan, 6, 2.2),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Media))),
        )
    } else {
        sekai_pill(
            row![
                ms_icon("\u{E6EE}", 17.0, dark),
                text("Nothing Playing").font(BOLD_FONT).size(11.0).color(dark),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(mint, cyan, 10, 2.2),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Media))),
        )
    };

    let left_zone = row![active_pill, media_pill].spacing(7).align_y(Alignment::Center);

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
            ms_icon(wifi_cp, 17.5, if extras.wifi_on { white } else { dim_white }),
            ms_icon(bt_cp, 17.5, if extras.bt_on { white } else { dim_white }),
            ms_icon(spk_cp, 17.5, if extras.volume_muted { rose } else { white }),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(dark, 10),
        Some(map_msg(ViewAction::OpenHub)),
    );

    let weather_cp = match extras.weather_kind.as_str() {
        "sun" => "\u{E81A}",
        "rain" => "\u{F176}",
        _ => "\u{F15C}",
    };
    let weather_pill = sekai_pill(
        row![
            ms_icon(weather_cp, 19.0, white),
            text(extras.weather_temp.clone()).size(12.0).color(white),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if *popup == BarPopup::Weather { mix_col(dark, cyan, 0.25) } else { dark }, 10),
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
            surface_var
        };
        let ws_btn = button(
            container(
                text(label)
                    .font(BOLD_FONT)
                    .size(if active { 15.0 } else { 13.0 })
                    .color(dark)
                    .line_height(1.0)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| container::Style {
                background: Some(v_grad(mix_col(fill, white, 0.32), fill)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, if active { 0.65 } else { 0.3 }),
                    width: 1.0,
                    radius: 999.0.into(),
                },
                ..Default::default()
            }),
        )
        .width(sz)
        .height(sz)
        .padding(if active { 7.2 } else { 6.6 })
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hov {
                    ring_hover
                } else {
                    white
                })),
                border: Border {
                    color: dark,
                    width: if active { 3.0 } else { 2.6 },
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
        chip_ps(if cal_active { mix_col(dark, rose, 0.25) } else { dark }, 11),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Calendar))),
    );

    let date_pill = sekai_pill(
        row![
            ms_icon("\u{EBCC}", 16.5, white),
            text(date_str).size(11.8).color(white),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if cal_active { mix_col(dark, rose, 0.25) } else { dark }, 10),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Calendar))),
    );

    // ---------------- RIGHT: Resources*, UtilKeys, Battery* ----------------
    let res_pill = sekai_pill(
        row![
            ms_icon("\u{E9E4}", 15.5, mint),
            text(format!("{}%", extras.cpu_pct)).size(11.2).color(white),
            ms_icon("\u{E322}", 15.5, cyan),
            text(format!("{}%", extras.ram_pct)).size(11.2).color(white),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if *popup == BarPopup::Resources { mix_col(dark, mint, 0.25) } else { dark }, 9),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Resources))),
    );

    let tool_hover = Color::from_rgba(1.0, 1.0, 1.0, 0.16);
    let profile_cp = match laptop.mode.as_str() {
        "performance" => "\u{E9E4}",
        "battery" => "\u{EC1A}",
        _ => "\u{EAF6}",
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
            util_key(
                if notifications.dnd { "\u{e7f6}" } else { "\u{e7f4}" },
                if notifications.dnd {
                    rose
                } else if !notifications.items.is_empty() {
                    amber
                } else {
                    white
                },
                (*popup == BarPopup::Notifications)
                    .then_some(Color::from_rgba(mint.r, mint.g, mint.b, 0.30)),
                tool_hover,
                map_msg(ViewAction::ToggleBarPopup(BarPopup::Notifications)),
            ),
            util_key("\u{E5C3}", mint, None, tool_hover, map_msg(ViewAction::OpenLauncher)),
            util_key("\u{E429}", mint, None, tool_hover, map_msg(ViewAction::OpenHub)),
            util_key("\u{F8C7}", rose, None, Color::from_rgba(rose.r, rose.g, rose.b, 0.22), map_msg(ViewAction::OpenPowerMenu)),
        ]
        .spacing(1)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(dark, 6),
        None,
    );

    let cap = laptop.power_supply.battery_capacity.clamp(0, 100) as u8;
    let ac = laptop.power_supply.ac_online;
    let bat_col = if cap <= 15 && !ac { coral } else { white };
    let bat_pill = sekai_pill(
        row![
            ms_icon(battery_icon_cp(cap, ac), 18.5, bat_col),
            text(format!("{cap}%")).size(12.0).color(white),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if *popup == BarPopup::Battery { mix_col(dark, cyan, 0.25) } else { dark }, 10),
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
    .height(56)
    .padding([3, 4])
    .width(Length::Fill);

    let bt = BarTheme {
        dark,
        shadow: shadow_col,
        mint,
        cyan,
        rose,
        surface,
    };
    if let Some(pop) = build_bar_popup(&args, bt, map_msg) {
        let dy = *popup_y;
        let anim_pop: Element<'a, M> = if dy.abs() > 0.1 {
            float(
                container(pop).padding(iced::Padding {
                    top: 6.0,
                    right: 0.0,
                    bottom: 0.0,
                    left: 0.0,
                }),
            )
            .translate(move |_, _| Vector::new(0.0, dy))
            .into()
        } else {
            container(pop)
                .padding(iced::Padding {
                    top: 6.0,
                    right: 0.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .into()
        };
        column![bar_row, anim_pop]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        bar_row.into()
    }
}
