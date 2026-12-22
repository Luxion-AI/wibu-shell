use crate::album_accent::{AlbumAccent, media_plate_colors};
use crate::config::{ActiveAppIcon, local_calendar_info_offset, local_clock_formatted};
use crate::desktop_info::DesktopExtras;
use crate::eq_widget::{
    EqCurvePreset, PresetCategory, eq_graph_widget, interactive_seek_slider, preamp_slider,
};
use crate::lyrics_hud::active_lyric_index;
use crate::sekai::{
    MED_FONT, SekaiPalette, WsTokenArgs, mix_col, ms_icon, sekai_card, sekai_chip_pill,
    sekai_compass, sekai_diamond, sekai_glossy_tile, sekai_month_diamonds, sekai_pill_btn,
    sekai_plate as sekai_hero_plate, sekai_progress_hairline, sekai_segment_switch,
    sekai_slanted_gauge, sekai_tilted_stamp, sekai_uv_dots, sekai_ws_token, sticker_text,
};
use crate::theme::hex_color;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{
    Space, button, column, container, float, mouse_area, row, rule, scrollable, stack, text,
    text_input,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Point, Radians,
    Rectangle, Shadow, Size, Vector,
};
use std::collections::HashMap;
use std::time::Instant;
use wibu_proto::{
    AudioSnapshot, LaptopStatus, LyricsSnapshot, NiriSnapshot, NotificationSnapshot,
    PrivacySnapshot, SmartModeSnapshot, ThemePalette, TrayMenuEntry, TraySnapshot,
    UpdatesSnapshot,
};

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
    Workspaces,
    Tray,
    Privacy,
    Updates,
}

#[derive(Debug, Clone)]
pub enum ViewAction {
    Noop,
    CloseBarPopup,
    SetPowerMode(String),
    SetFanMode(String),
    SetKbdRgb(u8, u8, u8, u8),
    ToggleFnLock,
    SetCharge(u8, u8),
    FocusWorkspace(u64),
    FocusWindow(u64),
    CloseWindow(u64),
    Power(PowerAction),
    MediaToggle,
    MediaPrev,
    MediaNext,
    MediaSeek(f32),
    MediaCyclePlayer,
    MediaSelectPlayer(String),
    MediaToggleEq,
    MediaSetEqTab(u8),
    MediaToggleBypass,
    MediaLoadPreset(String),
    MediaSetBand(usize, f32, bool),
    MediaSetPreamp(f32, bool),
    MediaApplyCurve(EqCurvePreset),
    MediaPresetSearch(String),
    MediaPresetCategory(PresetCategory),
    MediaOpenEasyEffects,
    MediaToggleAutoEq,
    MediaBindAutoEqCurrent,
    MediaToggleLyrics,
    MediaLyricsRefresh,
    MediaLyricsNudge(i32),
    MediaToggleFloatingLyrics,
    MediaRecognizeSong,
    ToggleMic,
    CyclePowerMode,
    ToggleBarPopup(BarPopup),
    RunCommand(&'static str),
    OpenLauncher,
    OpenHub,
    OpenHubNet,
    OpenWallpaperStudio,
    OpenSettings,
    OpenPowerMenu,
    AdjustVolume(i8),
    ToggleSpeakerMute,
    AdjustBrightness(i8),
    StepWorkspace(i8),
    NotifyToggleDnd,
    NotifyClear,
    NotifyDismiss(u32),
    WeatherSetTab(u8),
    WeatherSetHourly(bool),
    WeatherRefresh,
    CalMonthDelta(i32),
    CalMonthReset,
    TrayActivate {
        service: String,
        path: String,
        secondary: bool,
    },
    TrayOpenMenu {
        service: String,
        menu_path: String,
        title: String,
    },
    TrayMenuClick {
        service: String,
        menu_path: String,
        id: i32,
    },
    TrayMenuBack,
    TrayTogglePin(String),
    UpdatesRefresh,
    UpdatesUpgrade,
    UpdatesSelfUpdate,
    SwitchKbLayout,
    OpenEqPad,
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
            if now.saturating_duration_since(self.last_tick) < std::time::Duration::from_millis(120) {
                return (false, false);
            }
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
    c: SekaiPalette,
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
            let c = self.c;
            let w = bounds.width - 14.0;
            let h = 118.0;
            let ox = 7.0;
            let oy = 22.0 + self.y_offset;

            // 1. Hard drop shadow
            frame.fill(
                &Path::rounded_rectangle(Point::new(ox, oy + 5.0), Size::new(w, h), 28.0.into()),
                c.line_shadow,
            );
            // 2. Outer dark rim + crisp white inner ring + dark enamel housing
            frame.fill(
                &Path::rounded_rectangle(Point::new(ox, oy), Size::new(w, h), 28.0.into()),
                c.line,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(ox + 2.4, oy + 2.4),
                    Size::new(w - 4.8, h - 4.8),
                    25.6.into(),
                ),
                c.ring_white,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(ox + 5.4, oy + 5.4),
                    Size::new(w - 10.8, h - 10.8),
                    22.6.into(),
                ),
                c.surface,
            );

            // 3. Inner SekaiPlate (gradient + halftone dots + 2 slanted light bands)
            let px = ox + 11.0;
            let py = oy + 11.0;
            let pw = w - 22.0;
            let ph = h - 25.0;
            let (plate_top, plate_bot) = if self.muted {
                (mix_col(c.lavender, Color::WHITE, 0.22), c.lavender)
            } else if self.target_value.unwrap_or(0) > 100 {
                (mix_col(c.pink, Color::WHITE, 0.20), c.pink)
            } else {
                (c.accent_mint, c.accent_cyan)
            };
            frame.fill(
                &Path::rounded_rectangle(Point::new(px, py + 4.0), Size::new(pw, ph), 18.0.into()),
                c.line_shadow,
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(px, py), Size::new(pw, ph), 18.0.into()),
                c.line,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(px + 2.0, py + 2.0),
                    Size::new(pw - 4.0, ph - 4.0),
                    16.0.into(),
                ),
                c.ring_white,
            );
            let fx = px + 4.0;
            let fy = py + 4.0;
            let fw = pw - 8.0;
            let fh = ph - 8.0;
            let plate_grad = canvas::Gradient::Linear(
                canvas::gradient::Linear::new(Point::new(fx, fy), Point::new(fx, fy + fh))
                    .add_stop(0.0, plate_top)
                    .add_stop(1.0, plate_bot),
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(fx, fy), Size::new(fw, fh), 14.0.into()),
                plate_grad,
            );

            // Hexagonal halftone dots fading from top-right
            let dot_col = Color { a: 0.16, ..c.line };
            let diag = (fw * fw + fh * fh).sqrt() * 0.95;
            let mut row_i = 0usize;
            let mut dy = fy + 6.0;
            while dy < fy + fh - 3.0 {
                let off = if row_i % 2 == 1 { 6.5 } else { 0.0 };
                row_i += 1;
                let mut dx = fx + 6.0 + off;
                while dx < fx + fw - 3.0 {
                    let t = 1.0 - ((dx - (fx + fw)).hypot(dy - fy)) / diag;
                    if t > 0.10 {
                        let r = 2.8 * t;
                        if r >= 0.65 {
                            frame.fill(&Path::circle(Point::new(dx, dy), r), dot_col);
                        }
                    }
                    dx += 13.0;
                }
                dy += 11.2;
            }
            // Two slanted stage-light glossy bands
            let band_col = Color::from_rgba(1.0, 1.0, 1.0, 0.22);
            let skew = fh * 0.22;
            for (bx_off, bw) in [(fw * 0.52, 38.0_f32), (fw * 0.52 + 46.0, 16.0_f32)] {
                let bx = fx + bx_off;
                let max_x = fx + fw - 4.0;
                let band = Path::new(|b| {
                    b.move_to(Point::new((bx + skew).min(max_x), fy));
                    b.line_to(Point::new((bx + bw + skew).min(max_x), fy));
                    b.line_to(Point::new((bx + bw).min(max_x), fy + fh));
                    b.line_to(Point::new(bx.min(max_x), fy + fh));
                    b.close();
                });
                frame.fill(&band, band_col);
            }

            // 4. Double-outlined dark icon keycap
            let scale = 1.0 + self.pulse * 0.14;
            let ksz = 40.0 * scale;
            let kcx = fx + 28.0;
            let kcy = fy + 26.0;
            let kx = kcx - ksz * 0.5;
            let ky = kcy - ksz * 0.5;
            frame.fill(
                &Path::rounded_rectangle(Point::new(kx, ky + 3.0), Size::new(ksz, ksz), 12.0.into()),
                c.line_shadow,
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(kx, ky), Size::new(ksz, ksz), 12.0.into()),
                c.line,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(kx + 2.0, ky + 2.0),
                    Size::new(ksz - 4.0, ksz - 4.0),
                    10.0.into(),
                ),
                c.ring_white,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(kx + 4.0, ky + 4.0),
                    Size::new(ksz - 8.0, ksz - 8.0),
                    8.0.into(),
                ),
                c.chip_fill,
            );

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
                color: c.ring_white,
                size: (21.0 * scale).into(),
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
                position: Point::new(fx + 56.0, fy + 26.0),
                color: c.on_accent,
                size: 14.5.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Left.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

            // 5. Chunky StickerText readout (or tilted MUTE stamp!)
            let rx = fx + fw - 14.0;
            let ry = fy + 25.0 - self.pulse * 4.0;
            if self.muted {
                frame.with_save(|f| {
                    f.translate(Vector::new(rx - 34.0, ry));
                    f.rotate((-6.0_f32).to_radians());
                    let bw = 72.0;
                    let bh = 28.0;
                    f.fill(
                        &Path::rounded_rectangle(Point::new(-bw * 0.5, -bh * 0.5 + 2.5), Size::new(bw, bh), 9.0.into()),
                        c.line_shadow,
                    );
                    f.fill(
                        &Path::rounded_rectangle(Point::new(-bw * 0.5, -bh * 0.5), Size::new(bw, bh), 9.0.into()),
                        c.line,
                    );
                    f.fill(
                        &Path::rounded_rectangle(Point::new(-bw * 0.5 + 2.0, -bh * 0.5 + 2.0), Size::new(bw - 4.0, bh - 4.0), 7.0.into()),
                        c.ring_white,
                    );
                    f.fill(
                        &Path::rounded_rectangle(Point::new(-bw * 0.5 + 4.0, -bh * 0.5 + 4.0), Size::new(bw - 8.0, bh - 8.0), 5.0.into()),
                        c.coral,
                    );
                    f.fill_text(canvas::Text {
                        content: "MUTE".into(),
                        position: Point::ORIGIN,
                        color: c.on_accent,
                        size: 13.5.into(),
                        font: BOLD_FONT,
                        align_x: iced::alignment::Horizontal::Center.into(),
                        align_y: iced::alignment::Vertical::Center,
                        ..Default::default()
                    });
                });
            } else {
                let readout = if let Some(v) = self.target_value {
                    format!("{v}%")
                } else {
                    "OK".to_string()
                };
                let sz = 29.0;
                let stamp = |f: &mut canvas::Frame, cx: f32, cy: f32, rad: f32, steps: usize, col: Color| {
                    for i in 0..steps {
                        let a = (i as f32) * std::f32::consts::TAU / (steps as f32);
                        f.fill_text(canvas::Text {
                            content: readout.clone(),
                            position: Point::new(cx + a.cos() * rad, cy + a.sin() * rad),
                            color: col,
                            size: sz.into(),
                            font: BOLD_FONT,
                            align_x: iced::alignment::Horizontal::Right.into(),
                            align_y: iced::alignment::Vertical::Center,
                            ..Default::default()
                        });
                    }
                };
                stamp(frame, rx + 1.8, ry + 2.5, 4.4, 8, c.line);
                stamp(frame, rx, ry, 4.4, 12, c.line);
                stamp(frame, rx, ry, 2.0, 10, c.ring_white);
                frame.fill_text(canvas::Text {
                    content: readout,
                    position: Point::new(rx, ry),
                    color: c.number_fill,
                    size: sz.into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Right.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }

            // 6. 10 slanted parallelogram segments
            draw_slanted_segments(
                frame,
                Rectangle::new(Point::new(fx + 10.0, fy + fh - 21.0), Size::new(fw - 20.0, 13.0)),
                (self.shown_value / 100.0).clamp(0.0, 1.0),
                if self.muted {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.40)
                } else {
                    Color::WHITE
                },
                c.line,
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
        c: SekaiPalette::from_theme(palette),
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
    ring_col: Color,
    ring_hover: Color,
    ring: f32,
    border_w: f32,
    height: f32,
    shadow_y: f32,
    pad_x: u16,
    radius: f32,
}

fn sekai_pill<'a, M: Clone + 'a>(
    inner: Element<'a, M>,
    st: PillStyle,
    on_press: Option<M>,
) -> Element<'a, M> {
    let height = st.height;
    let border_w = st.border_w;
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
        color: if st.shadow_y > 0.0 {
            st.shadow
        } else {
            Color::TRANSPARENT
        },
        offset: Vector::new(0.0, st.shadow_y),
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
                        st.ring_col
                    })),
                    border: Border {
                        color: st.border,
                        width: border_w,
                        radius: st.radius.into(),
                    },
                    shadow: if pressed && st.shadow_y > 0.0 {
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
                background: Some(Background::Color(st.ring_col)),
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
    pub album_accent: Option<AlbumAccent>,
    pub audio_env: f32,
    pub eq_phase: f32,
    /// Popup currently being rendered (remains set while gliding closed).
    pub popup_visible: BarPopup,
    /// Logically active popup for Top Bar pill highlight (clears immediately on close).
    pub popup_highlighted: BarPopup,
    pub popup_y: f32,
    /// Normalized animation progress (`0.0..=1.0`, clamped for subtle dim backdrop).
    pub popup_progress: f32,
    pub audio: &'a AudioSnapshot,
    pub spectrum_bars: &'a [f32; crate::spectrum::NUM_BARS],
    pub spectrum_peaks: &'a [f32; crate::spectrum::NUM_BARS],
    pub caffeine_on: bool,
    pub night_light_on: bool,
    pub modes: &'a SmartModeSnapshot,
    pub clock_24h: bool,
    pub clock_seconds: bool,
    pub media_eq_open: bool,
    pub media_eq_tab: u8,
    pub media_preset_query: &'a str,
    pub media_preset_cat: PresetCategory,
    pub weather_tab: u8,
    pub weather_hourly: bool,
    pub cal_month_offset: i32,
    pub tray: &'a TraySnapshot,
    pub tray_icons: &'a HashMap<String, ActiveAppIcon>,
    pub tray_menu_target: Option<(&'a str, &'a str, &'a str)>,
    pub tray_menu_entries: &'a [TrayMenuEntry],
    pub privacy: &'a PrivacySnapshot,
    pub updates: &'a UpdatesSnapshot,
    pub bar_show_updates: bool,
    pub bar_show_kb_layout: bool,
    pub bar_style: &'a str,
    pub lyrics: &'a LyricsSnapshot,
    pub media_pos_ms: i64,
    pub media_lyrics_open: bool,
    pub floating_lyrics_on: bool,
    pub shazam_busy: bool,
}

// ---------------------------------------------------------------------------
// Authentic SekaiPop Dark-Enamel Bar Popups (Halftone SekaiPlate + StickerText
// + Double-Outlined Pill Buttons + Glossy Metric Tiles + Rhythm Diamonds)
// ---------------------------------------------------------------------------

fn load_tier(pct: u8, c: SekaiPalette) -> (&'static str, Color, Color) {
    if pct >= 90 {
        ("MAXED", c.coral, c.ring_white)
    } else if pct >= 75 {
        ("HEAVY", c.pink, c.on_accent)
    } else if pct >= 50 {
        ("BUSY", c.yellow, c.on_accent)
    } else if pct >= 20 {
        ("STEADY", c.accent_mint, c.on_accent)
    } else {
        ("CHILL", c.accent_cyan, c.on_accent)
    }
}

fn bat_tier(pct: u8, plugged: bool, c: SekaiPalette) -> (&'static str, Color) {
    if pct >= 98 && plugged {
        ("ALL PERFECT", c.yellow)
    } else if pct >= 80 {
        ("PERFECT", c.accent_mint)
    } else if pct >= 60 {
        ("GREAT", c.pink)
    } else if pct >= 40 {
        ("GOOD", c.green)
    } else if pct >= 20 {
        ("BAD", c.lavender)
    } else {
        ("MISS", c.coral)
    }
}

fn weather_icon_cp(kind: &str) -> &'static str {
    match kind {
        "sun" => "\u{E81A}",
        "storm" => "\u{EBDB}",
        "rain" => "\u{F176}",
        _ => "\u{F15C}",
    }
}

fn fmt_mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn build_bar_popup<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
    let c = SekaiPalette::from_theme(args.palette);

    match args.popup_visible {
        BarPopup::None => None,
        BarPopup::Media => {
            let ex = args.extras;
            let ee = &args.audio.easyeffects;
            let player_lbl = if ex.media_player.is_empty() {
                "MEDIA".to_string()
            } else {
                ex.media_player.to_ascii_uppercase()
            };

            // Dynamic album-art dominant color plate (falls back to Spotify peach / theme mint-cyan, honors mono)
            let is_spotify = player_lbl.contains("SPOTIFY");
            let is_mono = args.palette.theme_preset.eq_ignore_ascii_case("mono");
            let (plate_top, plate_bot, hero_accent) =
                media_plate_colors(args.album_accent, is_mono, is_spotify, c);

            // Top player source strip: clickable source badge + multi-player dots + PipeWire Hi-Fi spec badge
            let source_badge = button(
                container(
                    row![
                        sekai_diamond(10.0, c.surface, c.on_accent),
                        text(player_lbl).font(BOLD_FONT).size(11.5).color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([4, 12])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.yellow)),
                    border: Border {
                        color: c.line,
                        width: 1.8,
                        radius: 10.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(map_msg(ViewAction::MediaCyclePlayer));

            let mut players_dots = row![].spacing(5).align_y(Alignment::Center);
            if ex.media_players.len() > 1 {
                for pl in ex.media_players.iter().take(4) {
                    let is_cur = pl.eq_ignore_ascii_case(&ex.media_player)
                        || pl.starts_with(&ex.media_player);
                    let pl_name = pl.clone();
                    players_dots = players_dots.push(
                        button(
                            container(sekai_diamond(
                                if is_cur { 9.0 } else { 7.0 },
                                if is_cur { c.accent_mint } else { c.ink_sub },
                                Color::TRANSPARENT,
                            ))
                            .width(26)
                            .height(24)
                            .center_x(26)
                            .center_y(24)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(if is_cur {
                                    c.chip_fill
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if is_cur {
                                        c.accent_mint
                                    } else {
                                        Color { a: 0.45, ..c.surface_divider }
                                    },
                                    width: 1.4,
                                    radius: 9.0.into(),
                                },
                                ..Default::default()
                            }),
                        )
                        .padding(0)
                        .style(|_, _| button::Style::default())
                        .on_press(map_msg(ViewAction::MediaSelectPlayer(pl_name))),
                    );
                }
            } else {
                players_dots = players_dots.push(
                    container(sekai_diamond(8.0, c.accent_mint, Color::TRANSPARENT))
                        .width(28)
                        .height(24)
                        .center_x(28)
                        .center_y(24)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.surface_hover)),
                            border: Border {
                                color: Color { a: 0.45, ..c.surface_divider },
                                width: 1.4,
                                radius: 10.0.into(),
                            },
                            ..Default::default()
                        }),
                );
            }

            let khz = (ee.sample_rate.max(44100) as f32) / 1000.0;
            let khz_str = if (khz - khz.round()).abs() < 0.05 {
                format!("{}kHz", khz.round() as u32)
            } else {
                format!("{khz:.1}kHz")
            };
            let fmt_str = match ee.sample_format.as_str() {
                "" | "32f" | "F32LE" => "32-bit",
                "16" | "S16LE" => "16-bit",
                "24" | "S24LE" => "24-bit",
                other => other,
            };
            let hifi_badge = container(
                row![
                    ms_icon_box("\u{E023}", 12.5, c.accent_mint, 13.0, 13.0),
                    text(format!("{khz_str} · {fmt_str}"))
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.ink),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([4, 9])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color { a: 0.45, ..c.surface_divider },
                    width: 1.2,
                    radius: 9.0.into(),
                },
                ..Default::default()
            });

            let shazam_busy = args.shazam_busy;
            let shazam_btn = button(
                container(
                    row![
                        ms_icon_box(
                            "\u{E428}",
                            13.0,
                            if shazam_busy { c.on_accent } else { c.accent_mint },
                            13.0,
                            13.0,
                        ),
                        text(if shazam_busy { "Listen..." } else { "Shazam" })
                            .font(BOLD_FONT)
                            .size(9.8)
                            .color(if shazam_busy { c.on_accent } else { c.ink })
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([4, 8])
                .style(move |_| container::Style {
                    background: Some(Background::Color(if shazam_busy {
                        c.accent_mint
                    } else {
                        c.surface_hover
                    })),
                    border: Border {
                        color: if shazam_busy {
                            c.ring_white
                        } else {
                            Color { a: 0.45, ..c.surface_divider }
                        },
                        width: 1.2,
                        radius: 9.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(map_msg(ViewAction::MediaRecognizeSong));

            let top_strip = row![
                source_badge,
                players_dots,
                Space::new().width(Length::Fill),
                shazam_btn,
                hifi_badge,
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            // Framed album art (double white+dark rim + shadow)
            let art_img: Element<'a, M> = if let Some(h) = args.album_art {
                iced::widget::image((*h).clone())
                    .width(74)
                    .height(74)
                    .content_fit(ContentFit::Cover)
                    .into()
            } else {
                container(ms_icon_box("\u{E6EE}", 36.0, c.ring_white, 74.0, 74.0))
                    .width(74)
                    .height(74)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        ..Default::default()
                    })
                    .into()
            };

            let art_frame = container(
                container(art_img)
                    .width(74)
                    .height(74)
                    .clip(true)
                    .style(|_| container::Style {
                        border: Border {
                            radius: 11.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            )
            .padding(3)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.ring_white)),
                border: Border {
                    color: c.line,
                    width: 2.2,
                    radius: 14.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 3.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

            let title = if ex.media_title.is_empty() {
                "Nothing Playing".into()
            } else {
                truncate_chars(&ex.media_title, 24)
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

            let status_badge = sekai_chip_pill(
                row![
                    sekai_diamond(
                        7.0,
                        if ex.media_playing { c.green } else { c.accent_mint },
                        Color::TRANSPARENT,
                    ),
                    text(if ex.media_playing { "PLAYING" } else { "PAUSED" })
                        .font(BOLD_FONT)
                        .size(11.0)
                        .color(c.ring_white),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 11],
                c,
            );

            let plate_inner = row![
                art_frame,
                column![
                    row![Space::new().width(Length::Fill), status_badge],
                    Space::new().height(4),
                    text(truncate_chars(&title, 22))
                        .font(BOLD_FONT)
                        .size(16.5)
                        .color(c.on_accent)
                        .line_height(1.1)
                        .wrapping(text::Wrapping::None),
                    text(artist)
                        .size(11.8)
                        .color(Color { a: 0.88, ..c.on_accent })
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(13)
            .padding([10, 14])
            .align_y(Alignment::Center);

            let plate = sekai_hero_plate(plate_inner.into(), 114.0, plate_top, plate_bot, 18.0, c);

            // Interactive seekable diamond progress row
            let frac = if ex.media_len_secs > 0 {
                (ex.media_pos_secs as f32 / ex.media_len_secs as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let pos_pill = sekai_chip_pill(
                text(fmt_mmss(ex.media_pos_secs))
                    .font(BOLD_FONT)
                    .size(11.5)
                    .color(c.ring_white)
                    .into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 11],
                c,
            );
            let len_pill = sekai_chip_pill(
                text(if ex.media_len_secs > 0 {
                    fmt_mmss(ex.media_len_secs)
                } else {
                    "--:--".into()
                })
                .font(BOLD_FONT)
                .size(11.5)
                .color(c.ring_white)
                .into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 11],
                c,
            );
            let prog_row = row![
                pos_pill,
                interactive_seek_slider(frac, hero_accent, c.surface_hover, c.line, move |f| {
                    map_msg(ViewAction::MediaSeek(f))
                }),
                len_pill,
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            // 5 tactile double-outlined Pill controls — left button toggles Audiophile EQ Studio!
            let eq_btn = mouse_area(
                container(sekai_pill_btn(
                    ms_icon_box(
                        "\u{E429}",
                        17.5,
                        if args.media_eq_open { c.on_accent } else { c.ring_white },
                        18.0,
                        18.0,
                    ),
                    if args.media_eq_open {
                        v_grad(c.accent_mint, c.accent_cyan)
                    } else {
                        Background::Color(c.chip_fill)
                    },
                    12.0,
                    [7, 6],
                    c,
                    map_msg(ViewAction::MediaToggleEq),
                ))
                .width(40),
            )
            .on_right_press(map_msg(ViewAction::OpenEqPad));
            let prev_btn = container(sekai_pill_btn(
                ms_icon_box("\u{E045}", 22.0, c.ring_white, 24.0, 22.0),
                Background::Color(c.chip_fill),
                14.0,
                [8, 8],
                c,
                map_msg(ViewAction::MediaPrev),
            ))
            .width(56);
            let play_btn = container(sekai_pill_btn(
                row![
                    ms_icon_box(
                        if ex.media_playing { "\u{E034}" } else { "\u{E037}" },
                        22.0,
                        c.on_accent,
                        22.0,
                        22.0,
                    ),
                    text(if ex.media_playing { "Pause" } else { "Play" })
                        .font(BOLD_FONT)
                        .size(15.0)
                        .color(c.on_accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                v_grad(plate_top, plate_bot),
                15.0,
                [8, 12],
                c,
                map_msg(ViewAction::MediaToggle),
            ))
            .width(Length::Fill);
            let next_btn = container(sekai_pill_btn(
                ms_icon_box("\u{E044}", 22.0, c.ring_white, 24.0, 22.0),
                Background::Color(c.chip_fill),
                14.0,
                [8, 8],
                c,
                map_msg(ViewAction::MediaNext),
            ))
            .width(56);
            let ee_gui_btn = container(sekai_pill_btn(
                ms_icon_box("\u{E89E}", 17.0, c.ring_white, 18.0, 18.0),
                Background::Color(c.chip_fill),
                12.0,
                [7, 6],
                c,
                map_msg(ViewAction::MediaOpenEasyEffects),
            ))
            .width(40);

            let controls = row![eq_btn, prev_btn, play_btn, next_btn, ee_gui_btn]
                .spacing(7)
                .align_y(Alignment::Center);

            // Always-visible compact EasyEffects DSP Status Strip
            let dsp_active = ee.running && !ee.bypassed;
            let bypass_pill = container(sekai_pill_btn(
                row![
                    sekai_diamond(
                        6.5,
                        if dsp_active { c.on_accent } else { c.coral },
                        Color::TRANSPARENT,
                    ),
                    text(if dsp_active { "DSP ON" } else { "BYPASS" })
                        .font(BOLD_FONT)
                        .size(10.5)
                        .color(if dsp_active { c.on_accent } else { c.ring_white }),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
                .into(),
                if dsp_active {
                    v_grad(c.accent_mint, c.accent_cyan)
                } else {
                    Background::Color(c.chip_fill)
                },
                11.0,
                [5, 8],
                c,
                map_msg(ViewAction::MediaToggleBypass),
            ))
            .width(92);

            let active_preset_lbl = if ee.active_preset.is_empty() {
                "EasyEffects Preset".to_string()
            } else {
                truncate_chars(&ee.active_preset, 22)
            };
            let preset_chip = button(
                container(
                    row![
                        ms_icon_box("\u{E01D}", 14.0, c.accent_mint, 15.0, 15.0),
                        text(active_preset_lbl)
                            .font(BOLD_FONT)
                            .size(11.0)
                            .color(c.ink),
                        Space::new().width(Length::Fill),
                        text(if args.media_eq_open { "▴" } else { "▾" })
                            .font(BOLD_FONT)
                            .size(11.0)
                            .color(c.accent_mint),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: Color { a: 0.45, ..c.surface_divider },
                        width: 1.3,
                        radius: 11.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .width(Length::Fill)
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(map_msg(ViewAction::MediaToggleEq));

            let lyrics_open = args.media_lyrics_open;
            let lyrics_btn = container(sekai_pill_btn(
                row![
                    ms_icon_box(
                        "\u{E05F}",
                        14.0,
                        if lyrics_open { c.on_accent } else { c.ring_white },
                        15.0,
                        15.0,
                    ),
                    text("Lirik")
                        .font(BOLD_FONT)
                        .size(10.5)
                        .color(if lyrics_open { c.on_accent } else { c.ring_white })
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                if lyrics_open {
                    v_grad(c.accent_mint, c.accent_cyan)
                } else {
                    Background::Color(c.chip_fill)
                },
                11.0,
                [5, 8],
                c,
                map_msg(ViewAction::MediaToggleLyrics),
            ))
            .width(74);

            let dsp_strip = row![bypass_pill, preset_chip, lyrics_btn]
                .spacing(7)
                .align_y(Alignment::Center);

            let mut main_col = column![top_strip, plate, prog_row, controls, dsp_strip].spacing(10);

            // Expandable Audiophile EQ & EasyEffects Preset Studio
            if args.media_eq_open {
                let preset_count_lbl = if ee.presets.is_empty() {
                    "no presets"
                } else {
                    "saved"
                };
                // Count rides in its own subtle chip pill; tabs keep static-str labels
                let eq_tabs = row![
                    sekai_segment_switch(
                        vec![
                            ("10-Band EQ", args.media_eq_tab == 0, map_msg(ViewAction::MediaSetEqTab(0))),
                            ("EasyEffects Presets", args.media_eq_tab == 1, map_msg(ViewAction::MediaSetEqTab(1))),
                        ],
                        c,
                    ),
                    Space::new().width(Length::Fill),
                    sekai_chip_pill(
                        text(format!(
                            "{} · {}",
                            ee.presets.len(),
                            preset_count_lbl
                        ))
                        .font(BOLD_FONT)
                        .size(9.5)
                        .color(c.ink_sub)
                        .into(),
                        Background::Color(c.chip_fill),
                        11.0,
                        [4, 8],
                        c,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                let studio_body: Element<'a, M> = if args.media_eq_tab == 0 {
                    let bands = if ee.bands.len() >= 10 {
                        ee.bands.clone()
                    } else {
                        [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]
                            .into_iter()
                            .map(|freq| wibu_proto::EqBand { freq, gain: 0.0, q: 1.414 })
                            .collect()
                    };
                    let graph = eq_graph_widget(
                        bands,
                        !dsp_active,
                        *args.spectrum_bars,
                        *args.spectrum_peaks,
                        c,
                        move |idx, gain, commit| map_msg(ViewAction::MediaSetBand(idx, gain, commit)),
                    );

                    let preamp_row = container(
                        row![
                            text("PREAMP")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.ink_sub)
                                .width(52),
                            preamp_slider(ee.input_gain, c, move |db, commit| {
                                map_msg(ViewAction::MediaSetPreamp(db, commit))
                            }),
                            text(format!("{:+.1} dB", ee.input_gain))
                                .font(BOLD_FONT)
                                .size(10.5)
                                .color(c.ink)
                                .width(54)
                                .align_x(iced::alignment::Horizontal::Right),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([5, 10])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_hover)),
                        border: Border {
                            color: Color { a: 0.30, ..c.surface_divider },
                            width: 1.0,
                            radius: 11.0.into(),
                        },
                        ..Default::default()
                    });

                    let mut curve_row = row![].spacing(5).align_y(Alignment::Center);
                    for curve in EqCurvePreset::ALL {
                        let is_act = curve.matches_bands(&ee.bands, ee.input_gain);
                        curve_row = curve_row.push(
                            button(
                                container(
                                    text(curve.label())
                                        .font(BOLD_FONT)
                                        .size(10.0)
                                        .color(if is_act { c.on_accent } else { c.ink }),
                                )
                                .width(Length::Fill)
                                .center_x(Length::Fill)
                                .padding([5, 4]),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                                button::Style {
                                    background: Some(if is_act {
                                        v_grad(c.accent_mint, c.accent_cyan)
                                    } else if hov {
                                        Background::Color(mix_col(c.surface_hover, c.accent_mint, 0.25))
                                    } else {
                                        Background::Color(c.chip_fill)
                                    }),
                                    border: Border {
                                        color: if is_act {
                                            c.ring_white
                                        } else if hov {
                                            c.accent_mint
                                        } else {
                                            Color { a: 0.45, ..c.surface_divider }
                                        },
                                        width: if is_act { 1.3 } else { 1.2 },
                                        radius: 9.0.into(),
                                    },
                                    text_color: if is_act { c.on_accent } else { c.ink },
                                    ..Default::default()
                                }
                            })
                            .on_press(map_msg(ViewAction::MediaApplyCurve(curve))),
                        );
                    }

                    // Auto-EQ per Audio Output Device strip (Headphones/IEM, Speakers, BT TWS, USB DAC)
                    let aeq = &args.audio.auto_eq;
                    let dev_label = if aeq.active_device_label.is_empty() {
                        "Output".to_string()
                    } else {
                        aeq.active_device_label.clone()
                    };
                    let bound_preset = aeq
                        .rules
                        .iter()
                        .find(|r| r.match_key == aeq.active_device_key && !r.preset.trim().is_empty())
                        .map(|r| r.preset.as_str())
                        .unwrap_or("Belum di-bind");
                    let aeq_on = aeq.enabled;
                    let auto_eq_row = container(
                        row![
                            ms_icon_box(
                                if aeq.active_device_key == "headphones" {
                                    "\u{f01f}"
                                } else if aeq.active_device_key == "bluetooth" {
                                    "\u{e1a7}"
                                } else {
                                    "\u{e32d}"
                                },
                                16.0,
                                if aeq_on { c.accent_mint } else { c.ink_sub },
                                20.0,
                                22.0,
                            ),
                            column![
                                text(format!("AUTO-EQ · {dev_label}"))
                                    .font(BOLD_FONT)
                                    .size(9.0)
                                    .color(c.ink_sub),
                                text(truncate_chars(bound_preset, 22))
                                    .font(BOLD_FONT)
                                    .size(10.0)
                                    .color(c.ink),
                            ]
                            .spacing(1)
                            .width(Length::Fill),
                            button(
                                text("Bind Here")
                                    .font(BOLD_FONT)
                                    .size(9.5)
                                    .color(c.ink),
                            )
                            .padding([4, 8])
                            .on_press(map_msg(ViewAction::MediaBindAutoEqCurrent))
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered);
                                button::Style {
                                    background: Some(Background::Color(if hov {
                                        mix_col(c.chip_fill, c.accent_cyan, 0.28)
                                    } else {
                                        c.chip_fill
                                    })),
                                    border: Border {
                                        color: if hov { c.accent_mint } else { c.surface_divider },
                                        width: 1.0,
                                        radius: 8.0.into(),
                                    },
                                    ..Default::default()
                                }
                            }),
                            button(
                                text(if aeq_on { "AUTO ON" } else { "AUTO OFF" })
                                    .font(BOLD_FONT)
                                    .size(9.5)
                                    .color(if aeq_on { c.on_accent } else { c.ink_sub }),
                            )
                            .padding([4, 8])
                            .on_press(map_msg(ViewAction::MediaToggleAutoEq))
                            .style(move |_, _| button::Style {
                                background: Some(Background::Color(if aeq_on {
                                    c.green
                                } else {
                                    c.chip_fill
                                })),
                                border: Border {
                                    color: if aeq_on { c.ring_white } else { c.surface_divider },
                                    width: 1.1,
                                    radius: 8.0.into(),
                                },
                                ..Default::default()
                            }),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([5, 9])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_hover)),
                        border: Border {
                            color: Color { a: 0.32, ..c.surface_divider },
                            width: 1.0,
                            radius: 11.0.into(),
                        },
                        ..Default::default()
                    });

                    let chain_hint = if ee.active_plugins.is_empty() {
                        "Drag/scroll band · Right-click reset · Live FFT".to_string()
                    } else {
                        let chain = ee
                            .active_plugins
                            .iter()
                            .map(|p| p.split('#').next().unwrap_or(p))
                            .collect::<Vec<_>>()
                            .join(" → ");
                        format!("Chain: {chain}")
                    };
                    let footer = text(truncate_chars(&chain_hint, 52))
                        .size(9.5)
                        .color(c.ink_sub);

                    column![graph, preamp_row, curve_row, auto_eq_row, footer]
                        .spacing(7)
                        .into()
                } else {
                    // Presets Browser Tab: Most-Used Quick Grid + Search + Category Chips + Scrollable List
                    let mut pcol = column![].spacing(7);

                    if !ee.most_used.is_empty() {
                        let mut fav_r1 = row![].spacing(6);
                        let mut fav_r2 = row![].spacing(6);
                        for (i, fav) in ee.most_used.iter().take(4).enumerate() {
                            let is_act = ee.active_preset == *fav;
                            let fav_clone = fav.clone();
                            let chip = button(
                                container(
                                    row![
                                        sekai_diamond(
                                            6.0,
                                            if is_act { c.on_accent } else { c.accent_mint },
                                            Color::TRANSPARENT,
                                        ),
                                        text(truncate_chars(fav, 19))
                                            .font(BOLD_FONT)
                                            .size(10.2)
                                            .color(if is_act { c.on_accent } else { c.ink }),
                                    ]
                                    .spacing(5)
                                    .align_y(Alignment::Center),
                                )
                                .width(Length::Fill)
                                .padding([5, 8]),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                                button::Style {
                                    background: Some(if is_act {
                                        v_grad(c.accent_mint, c.accent_cyan)
                                    } else if hov {
                                        Background::Color(mix_col(c.surface_hover, c.accent_mint, 0.22))
                                    } else {
                                        Background::Color(c.chip_fill)
                                    }),
                                    border: Border {
                                        color: if is_act { c.ring_white } else { Color { a: 0.45, ..c.surface_divider } },
                                        width: 1.3,
                                        radius: 10.0.into(),
                                    },
                                    text_color: c.ink,
                                    ..Default::default()
                                }
                            })
                            .on_press(map_msg(ViewAction::MediaLoadPreset(fav_clone)));
                            if i < 2 {
                                fav_r1 = fav_r1.push(chip);
                            } else {
                                fav_r2 = fav_r2.push(chip);
                            }
                        }
                        pcol = pcol.push(
                            text(format!("MOST USED · {preset_count_lbl}"))
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.ink_sub),
                        );
                        pcol = pcol.push(fav_r1);
                        if ee.most_used.len() > 2 {
                            pcol = pcol.push(fav_r2);
                        }
                    }

                    // Search box
                    let search = text_input("Cari preset EasyEffects...", args.media_preset_query)
                        .on_input(move |s| map_msg(ViewAction::MediaPresetSearch(s)))
                        .padding([6, 11])
                        .size(11.5)
                        .style(move |_, _| text_input::Style {
                            background: Background::Color(c.chip_fill),
                            border: Border {
                                color: Color { a: 0.55, ..c.surface_divider },
                                width: 1.4,
                                radius: 10.0.into(),
                            },
                            icon: c.accent_mint,
                            placeholder: c.ink_sub,
                            value: c.ink,
                            selection: Color { a: 0.35, ..c.accent_cyan },
                        });
                    pcol = pcol.push(search);

                    // Category filter pills
                    let mut cat_row = row![].spacing(5);
                    for cat in PresetCategory::ALL {
                        let on = args.media_preset_cat == cat;
                        cat_row = cat_row.push(
                            button(
                                container(
                                    text(cat.label())
                                        .font(BOLD_FONT)
                                        .size(10.0)
                                        .color(if on { c.on_accent } else { c.ink_sub }),
                                )
                                .width(Length::Fill)
                                .center_x(Length::Fill)
                                .padding([4, 4]),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, _| button::Style {
                                background: Some(Background::Color(if on {
                                    c.accent_mint
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if on { c.line } else { Color::TRANSPARENT },
                                    width: if on { 1.2 } else { 0.0 },
                                    radius: 8.0.into(),
                                },
                                text_color: c.ink,
                                ..Default::default()
                            })
                            .on_press(map_msg(ViewAction::MediaPresetCategory(cat))),
                        );
                    }
                    pcol = pcol.push(cat_row);

                    // Filtered scrollable preset list
                    let q_low = args.media_preset_query.trim().to_ascii_lowercase();
                    let mut list_col = column![].spacing(4);
                    let mut matched_n = 0usize;
                    for name in &ee.presets {
                        if !args.media_preset_cat.matches(name) {
                            continue;
                        }
                        if !q_low.is_empty() && !name.to_ascii_lowercase().contains(&q_low) {
                            continue;
                        }
                        matched_n += 1;
                        let is_act = ee.active_preset == *name;
                        let name_clone = name.clone();
                        list_col = list_col.push(
                            button(
                                container(
                                    row![
                                        sekai_diamond(
                                            6.5,
                                            if is_act { c.on_accent } else { c.accent_mint },
                                            Color::TRANSPARENT,
                                        ),
                                        text(truncate_chars(name, 38))
                                            .font(BOLD_FONT)
                                            .size(11.0)
                                            .color(if is_act { c.on_accent } else { c.ink }),
                                        Space::new().width(Length::Fill),
                                        text(if is_act { "ACTIVE" } else { "" })
                                            .font(BOLD_FONT)
                                            .size(9.0)
                                            .color(c.on_accent),
                                    ]
                                    .spacing(7)
                                    .align_y(Alignment::Center),
                                )
                                .width(Length::Fill)
                                .padding([6, 10]),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                                button::Style {
                                    background: Some(if is_act {
                                        v_grad(c.accent_mint, c.accent_cyan)
                                    } else if hov {
                                        Background::Color(mix_col(c.surface_hover, c.accent_mint, 0.20))
                                    } else {
                                        Background::Color(c.surface_hover)
                                    }),
                                    border: Border {
                                        color: if is_act { c.ring_white } else { Color::TRANSPARENT },
                                        width: if is_act { 1.3 } else { 0.0 },
                                        radius: 9.0.into(),
                                    },
                                    text_color: c.ink,
                                    ..Default::default()
                                }
                            })
                            .on_press(map_msg(ViewAction::MediaLoadPreset(name_clone))),
                        );
                    }
                    if matched_n == 0 {
                        list_col = list_col.push(
                            container(
                                text("Tidak ada preset yang cocok")
                                    .size(11.0)
                                    .color(c.ink_sub),
                            )
                            .width(Length::Fill)
                            .center_x(Length::Fill)
                            .padding([16, 8]),
                        );
                    }
                    pcol = pcol.push(
                        scrollable(list_col)
                            .direction(scrollable::Direction::Vertical(
                                scrollable::Scrollbar::hidden(),
                            ))
                            .height(Length::Fixed(164.0)),
                    );
                    pcol.into()
                };

                main_col = main_col.push(eq_tabs).push(studio_body);
            } else if args.media_lyrics_open {
                let lyr = args.lyrics;
                let float_on = args.floating_lyrics_on;

                let src_lbl = if lyr.state == "loading" {
                    "LOADING".to_string()
                } else if lyr.state == "instrumental" {
                    "INSTRUMENTAL".to_string()
                } else if !lyr.source.is_empty() {
                    lyr.source.to_ascii_uppercase()
                } else {
                    "LYRICS".to_string()
                };

                let mini_btn = |lbl: String, active: bool, msg: ViewAction| {
                    button(
                        text(lbl)
                            .font(BOLD_FONT)
                            .size(9.5)
                            .color(if active { c.on_accent } else { c.ink })
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([4, 7])
                    .on_press(map_msg(msg))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(Background::Color(if active {
                                c.accent_mint
                            } else if hov {
                                mix_col(c.chip_fill, c.accent_cyan, 0.24)
                            } else {
                                c.chip_fill
                            })),
                            border: Border {
                                color: if active { c.ring_white } else { c.surface_divider },
                                width: 1.1,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                };

                let lyr_toolbar = row![
                    container(
                        text(src_lbl)
                            .font(BOLD_FONT)
                            .size(9.0)
                            .color(c.on_accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([3, 7])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.accent_cyan)),
                        border: Border {
                            radius: 7.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                    Space::new().width(Length::Fill),
                    mini_btn("-0.25s".into(), false, ViewAction::MediaLyricsNudge(-250)),
                    text(format!("{:+}ms", lyr.offset_ms))
                        .font(BOLD_FONT)
                        .size(9.5)
                        .color(c.ink_sub),
                    mini_btn("+0.25s".into(), false, ViewAction::MediaLyricsNudge(250)),
                    mini_btn(
                        if float_on { "Float ON".into() } else { "Float".into() },
                        float_on,
                        ViewAction::MediaToggleFloatingLyrics,
                    ),
                    button(ms_icon_box("\u{E5D5}", 14.0, c.ink, 15.0, 15.0))
                        .padding([4, 5])
                        .on_press(map_msg(ViewAction::MediaLyricsRefresh))
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            border: Border {
                                color: c.surface_divider,
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        }),
                ]
                .spacing(5)
                .align_y(Alignment::Center);

                let lyr_body: Element<'a, M> = if ex.media_title.trim().is_empty() {
                    container(
                        text("Putar lagu terlebih dulu untuk mencari lirik sinkron")
                            .size(11.5)
                            .color(c.ink_sub),
                    )
                    .width(Length::Fill)
                    .height(168.0)
                    .center_x(Length::Fill)
                    .center_y(168.0)
                    .into()
                } else if lyr.state == "loading" {
                    container(
                        text("Mencari lirik sinkron (LRCLIB · NetEase)...")
                            .font(BOLD_FONT)
                            .size(12.0)
                            .color(c.accent_mint),
                    )
                    .width(Length::Fill)
                    .height(168.0)
                    .center_x(Length::Fill)
                    .center_y(168.0)
                    .into()
                } else if lyr.state == "instrumental" {
                    container(
                        text("♪  Trek Instrumental  ♪")
                            .font(BOLD_FONT)
                            .size(14.5)
                            .color(c.accent_mint),
                    )
                    .width(Length::Fill)
                    .height(168.0)
                    .center_x(Length::Fill)
                    .center_y(168.0)
                    .into()
                } else if lyr.synced && !lyr.lines.is_empty() {
                    let act_idx = active_lyric_index(&lyr.lines, args.media_pos_ms);
                    let center = act_idx.unwrap_or(0);
                    let start = center.saturating_sub(2);
                    let end = (start + 7).min(lyr.lines.len());
                    let mut col = column![].spacing(5).width(Length::Fill);
                    for (idx, line) in lyr.lines[start..end].iter().enumerate() {
                        let real_idx = start + idx;
                        let is_cur = act_idx == Some(real_idx);
                        let line_body: Element<'a, M> = if is_cur && !line.words.is_empty() {
                            let mut wr = row![].spacing(0).align_y(Alignment::Center);
                            let mut used = 0usize;
                            for w in &line.words {
                                if used >= 44 {
                                    break;
                                }
                                used += w.text.chars().count();
                                let col = if args.media_pos_ms >= w.start_ms as i64 {
                                    c.on_accent
                                } else {
                                    Color { a: 0.50, ..c.on_accent }
                                };
                                wr = wr.push(text(w.text.as_str()).font(BOLD_FONT).size(13.0).color(col));
                            }
                            wr.into()
                        } else {
                            text(line.text.as_str())
                                .font(BOLD_FONT)
                                .size(if is_cur { 13.0 } else { 11.2 })
                                .color(if is_cur { c.on_accent } else { c.ink_sub })
                                .into()
                        };
                        let line_el = container(line_body)
                        .width(Length::Fill)
                        .padding(if is_cur { [6, 10] } else { [2, 10] })
                        .style(move |_| container::Style {
                            background: if is_cur {
                                Some(v_grad(c.accent_mint, c.accent_cyan))
                            } else {
                                None
                            },
                            border: Border {
                                color: if is_cur { c.ring_white } else { Color::TRANSPARENT },
                                width: if is_cur { 1.3 } else { 0.0 },
                                radius: 9.0.into(),
                            },
                            ..Default::default()
                        });
                        col = col.push(line_el);
                    }
                    container(col)
                        .width(Length::Fill)
                        .height(186.0)
                        .padding([6, 4])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.surface_hover)),
                            border: Border {
                                color: Color { a: 0.35, ..c.surface_divider },
                                width: 1.1,
                                radius: 12.0.into(),
                            },
                            ..Default::default()
                        })
                        .into()
                } else if !lyr.lines.is_empty() {
                    let mut pcol = column![].spacing(4).width(Length::Fill);
                    for line in &lyr.lines {
                        pcol = pcol.push(
                            text(line.text.as_str())
                                .size(11.5)
                                .color(c.ink),
                        );
                    }
                    scrollable(container(pcol).padding([8, 10]).width(Length::Fill))
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::hidden(),
                        ))
                        .height(186.0)
                        .into()
                } else {
                    container(
                        column![
                            text("Lirik belum ditemukan untuk lagu ini")
                                .font(BOLD_FONT)
                                .size(11.5)
                                .color(c.ink_sub),
                            mini_btn("Cari Ulang".into(), true, ViewAction::MediaLyricsRefresh),
                        ]
                        .spacing(8)
                        .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(168.0)
                    .center_x(Length::Fill)
                    .center_y(168.0)
                    .into()
                };

                main_col = main_col.push(lyr_toolbar).push(lyr_body);
            }

            let card_w = if args.media_eq_open || args.media_lyrics_open {
                424.0
            } else {
                382.0
            };
            let card = mouse_area(sekai_card(main_col.into(), card_w, 14, c))
                .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::Start)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 0.0,
                        left: 18.0,
                    })
                    .into(),
            )
        }
        BarPopup::Calendar => {
            let cal = local_calendar_info_offset(args.cal_month_offset);

            // Left tilted -5° dark double-outlined Date Stamp ("SUN / 20")
            let stamp = sekai_tilted_stamp(
                cal.weekday_short.clone(),
                format!("{}", cal.today_num),
                -5.0,
                c.chip_fill,
                c.ring_white,
                c.accent_alt,
                84.0,
                92.0,
                c,
            );

            let year_pill = container(sekai_pill_btn(
                text(format!("{}", cal.year))
                    .font(BOLD_FONT)
                    .size(11.5)
                    .color(c.ring_white)
                    .into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 6],
                c,
                map_msg(ViewAction::CalMonthReset),
            ))
            .width(60);

            let sub_meta = if cal.is_current_month {
                format!("{} · Week {}", cal.weekday_full, cal.week_num)
            } else {
                format!("{} {}", cal.month_name, cal.year)
            };
            let days_left_txt = if cal.is_current_month {
                format!("{} days left in {}", cal.days_left, cal.month_name)
            } else {
                format!("{} days · click year for today", cal.days_in_month)
            };

            let plate_inner = row![
                stamp,
                column![
                    row![
                        sticker_text(
                            cal.month_name.clone(),
                            24.0,
                            132.0,
                            36.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Left,
                        ),
                        Space::new().width(Length::Fill),
                        year_pill,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(sub_meta).font(BOLD_FONT).size(12.5).color(c.on_accent),
                    text(days_left_txt)
                        .font(MED_FONT)
                        .size(11.0)
                        .color(c.on_accent),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(8)
            .padding([6, 10])
            .align_y(Alignment::Center);

            let plate = sekai_hero_plate(
                plate_inner.into(),
                108.0,
                mix_col(c.accent_alt, c.ring_white, 0.14),
                c.accent_mint,
                18.0,
                c,
            );

            // Dark Weekday Capsule Header Bar (Mo Tu We Th Fr Sa Su)
            let mut hdr_row = row![].spacing(4).align_y(Alignment::Center);
            for (i, d) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().enumerate() {
                let is_today_wd = cal.is_current_month && i as u32 == cal.today_mon0;
                let is_weekend = i >= 5;
                let txt_col = if is_today_wd {
                    c.accent_mint
                } else if is_weekend {
                    c.pink
                } else {
                    c.ink
                };
                let wd_inner = column![
                    text(*d).font(BOLD_FONT).size(11.5).color(txt_col),
                    container(Space::new().width(14.0).height(2.2)).style(move |_| {
                        container::Style {
                            background: is_today_wd.then_some(Background::Color(c.accent_mint)),
                            border: Border {
                                radius: 2.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    }),
                ]
                .spacing(1)
                .align_x(Alignment::Center);
                hdr_row = hdr_row.push(
                    container(wd_inner)
                        .width(40)
                        .height(24)
                        .center_x(40)
                        .center_y(24),
                );
            }
            let weekday_bar = container(hdr_row)
                .width(Length::Fill)
                .padding([4, 6])
                .align_x(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            // 5/6-row Dark Calendar Grid (skip redundant all-next-month 6th row)
            let today_slot = cal.first_weekday_mon0 + cal.today_num.saturating_sub(1);
            let today_week_row = if cal.is_current_month {
                Some(today_slot / 7)
            } else {
                None
            };
            let week_rows = if cal.first_weekday_mon0 + cal.days_in_month <= 35 {
                5u32
            } else {
                6u32
            };
            let mut grid = column![].spacing(4);
            for week_idx in 0..week_rows {
                let is_cur_week = today_week_row == Some(week_idx);
                let mut wk = row![].spacing(4).align_y(Alignment::Center);
                for col_idx in 0..7u32 {
                    let slot = week_idx * 7 + col_idx;
                    let is_weekend = col_idx >= 5;
                    let (num, in_month) = if slot < cal.first_weekday_mon0 {
                        (cal.prev_month_days - (cal.first_weekday_mon0 - 1 - slot), false)
                    } else {
                        let d = slot - cal.first_weekday_mon0 + 1;
                        if d <= cal.days_in_month {
                            (d, true)
                        } else {
                            (d - cal.days_in_month, false)
                        }
                    };
                    let is_today = cal.is_current_month && in_month && num == cal.today_num;
                    let num_col = if is_today {
                        c.on_accent
                    } else if !in_month {
                        Color { a: 0.34, ..c.ink }
                    } else if is_weekend {
                        c.pink
                    } else {
                        c.ink
                    };

                    let cell_bg = if is_today {
                        Some(Background::Color(c.accent_mint))
                    } else if is_weekend && !is_cur_week {
                        Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.04)))
                    } else {
                        None
                    };

                    wk = wk.push(
                        container(
                            text(format!("{num}"))
                                .font(BOLD_FONT)
                                .size(13.0)
                                .color(num_col)
                                .line_height(1.0),
                        )
                        .width(40)
                        .height(34)
                        .center_x(40)
                        .center_y(34)
                        .style(move |_| container::Style {
                            background: cell_bg,
                            border: Border {
                                color: if is_today { c.line } else { Color::TRANSPARENT },
                                width: if is_today { 2.2 } else { 0.0 },
                                radius: 11.0.into(),
                            },
                            shadow: if is_today {
                                Shadow {
                                    color: c.line_shadow,
                                    offset: Vector::new(0.0, 2.5),
                                    blur_radius: 0.0,
                                }
                            } else {
                                Shadow::default()
                            },
                            ..Default::default()
                        }),
                    );
                }

                grid = grid.push(
                    container(wk)
                        .width(Length::Fill)
                        .padding([2, 6])
                        .align_x(Alignment::Center)
                        .style(move |_| {
                            if is_cur_week {
                                container::Style {
                                    background: Some(Background::Color(Color::from_rgba(
                                        c.accent_mint.r,
                                        c.accent_mint.g,
                                        c.accent_mint.b,
                                        0.14,
                                    ))),
                                    border: Border {
                                        radius: 14.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }
                            } else {
                                container::Style::default()
                            }
                        }),
                );
            }

            // Bottom Navigation Row: < circular pill + 12-Month Diamond Strip + > circular pill
            let prev_m = container(sekai_pill_btn(
                ms_icon_box("\u{E5CB}", 18.0, c.ring_white, 18.0, 18.0),
                Background::Color(c.chip_fill),
                12.0,
                [4, 4],
                c,
                map_msg(ViewAction::CalMonthDelta(-1)),
            ))
            .width(36);
            let next_m = container(sekai_pill_btn(
                ms_icon_box("\u{E5CC}", 18.0, c.ring_white, 18.0, 18.0),
                Background::Color(c.chip_fill),
                12.0,
                [4, 4],
                c,
                map_msg(ViewAction::CalMonthDelta(1)),
            ))
            .width(36);

            let month_track = container(sekai_month_diamonds(cal.month1, c))
                .width(Length::Fill)
                .padding([2, 6])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            let nav_row = row![prev_m, month_track, next_m]
                .spacing(8)
                .align_y(Alignment::Center);

            let card = mouse_area(sekai_card(
                column![plate, weekday_bar, grid, nav_row].spacing(10).into(),
                350.0,
                14,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .into(),
            )
        }
        BarPopup::Weather => {
            let ex = args.extras;
            let top_tabs = sekai_segment_switch(
                vec![
                    ("Weather", args.weather_tab == 0, map_msg(ViewAction::WeatherSetTab(0))),
                    ("Air quality", args.weather_tab == 1, map_msg(ViewAction::WeatherSetTab(1))),
                ],
                c,
            );

            let body: Element<'a, M> = if args.weather_tab == 1 {
                // Air Quality Tab
                let (aqi_lbl, aqi_top, aqi_bot) = if ex.aqi <= 50 {
                    ("GOOD", mix_col(c.green, c.ring_white, 0.25), c.green)
                } else if ex.aqi <= 100 {
                    ("MODERATE", mix_col(c.yellow, c.ring_white, 0.20), c.yellow)
                } else {
                    ("UNHEALTHY", mix_col(c.coral, c.ring_white, 0.18), c.coral)
                };

                let aqi_plate = sekai_hero_plate(
                    row![
                        column![
                            text("US AIR QUALITY INDEX")
                                .font(BOLD_FONT)
                                .size(10.5)
                                .color(c.on_accent),
                            sticker_text(
                                format!("{}", ex.aqi),
                                46.0,
                                130.0,
                                56.0,
                                c.number_fill,
                                c.ring_white,
                                c.line,
                                iced::alignment::Horizontal::Left,
                            ),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        sekai_tilted_stamp("", aqi_lbl, -5.0, c.chip_fill, c.ring_white, aqi_top, 108.0, 52.0, c),
                    ]
                    .padding([10, 14])
                    .align_y(Alignment::Center)
                    .into(),
                    108.0,
                    aqi_top,
                    aqi_bot,
                    18.0,
                    c,
                );

                let aqi_tile = |lbl: &'static str, val: String, unit: &'static str| -> Element<'a, M> {
                    sekai_glossy_tile(
                        column![
                            text(lbl).font(BOLD_FONT).size(9.5).color(c.ink_sub),
                            text(val).font(BOLD_FONT).size(20.0).color(c.ink),
                            text(unit).size(10.0).color(c.ink_sub),
                        ]
                        .spacing(2)
                        .into(),
                        [10, 10],
                        c,
                    )
                };

                let tiles = row![
                    aqi_tile("PM2.5", format!("{:.1}", ex.pm25), "µg/m³"),
                    aqi_tile("PM10", format!("{:.1}", ex.pm10), "µg/m³"),
                    aqi_tile("OZONE", format!("{:.0}", ex.ozone), "µg/m³"),
                ]
                .spacing(8);

                let loc = container(
                    row![
                        ms_icon_box("\u{E0C8}", 14.0, c.accent_mint, 16.0, 16.0),
                        text("Owabong, Purbalingga")
                            .font(BOLD_FONT)
                            .size(12.0)
                            .color(c.ink),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });

                column![aqi_plate, loc, tiles].spacing(10).into()
            } else {
                // Main Weather Tab matching Images 2 & 3!
                let icon_cp = weather_icon_cp(&ex.weather_kind);
                let icon_medallion = container(
                    container(ms_icon_box(icon_cp, 34.0, c.accent_alt, 58.0, 58.0))
                        .width(58)
                        .height(58)
                        .center_x(58)
                        .center_y(58)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            border: Border {
                                color: c.ring_white,
                                width: 2.2,
                                radius: 999.0.into(),
                            },
                            ..Default::default()
                        }),
                )
                .padding(2.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.line)),
                    border: Border {
                        color: c.line,
                        width: 1.5,
                        radius: 999.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 3.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });

                let plate_inner = row![
                    column![
                        text(ex.weather_label.to_ascii_uppercase())
                            .font(BOLD_FONT)
                            .size(11.0)
                            .color(c.on_accent),
                        row![
                            sticker_text(
                                ex.weather_temp.clone(),
                                42.0,
                                126.0,
                                56.0,
                                c.number_fill,
                                c.ring_white,
                                c.line,
                                iced::alignment::Horizontal::Left,
                            ),
                            column![
                                text(format!("↑ {}", ex.weather_high))
                                    .font(BOLD_FONT)
                                    .size(12.5)
                                    .color(c.on_accent),
                                text(format!("↓ {}", ex.weather_low))
                                    .font(BOLD_FONT)
                                    .size(12.5)
                                    .color(Color { a: 0.78, ..c.on_accent }),
                            ]
                            .spacing(3),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    icon_medallion,
                ]
                .padding([10, 14])
                .align_y(Alignment::Center);

                let plate = sekai_hero_plate(
                    plate_inner.into(),
                    104.0,
                    mix_col(c.accent_alt, c.ring_white, 0.16),
                    c.accent_mint,
                    18.0,
                    c,
                );

                // Location dark pill + circular double-outlined Refresh button
                let loc_pill = container(
                    row![
                        ms_icon_box("\u{E0C8}", 14.5, c.accent_mint, 16.0, 16.0),
                        text("Owabong, Purbalingga")
                            .font(BOLD_FONT)
                            .size(12.5)
                            .color(c.ink),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 13])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: c.line,
                        width: 1.6,
                        radius: 12.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });

                let refresh_btn = container(sekai_pill_btn(
                    ms_icon_box("\u{E5D5}", 16.0, c.ring_white, 16.0, 16.0),
                    Background::Color(c.chip_fill),
                    12.0,
                    [4, 4],
                    c,
                    map_msg(ViewAction::WeatherRefresh),
                ))
                .width(34);

                let loc_row = row![loc_pill, Space::new().width(Length::Fill), refresh_btn]
                    .align_y(Alignment::Center);

                // 3 Glossy Metric Tiles (HUMIDITY | WIND · dir + compass | UV INDEX + 5 diamonds)
                let hum_tile = sekai_glossy_tile(
                    column![
                        text("HUMIDITY").font(BOLD_FONT).size(9.5).color(c.ink_sub),
                        text(format!("{}%", ex.weather_humidity))
                            .font(BOLD_FONT)
                            .size(21.0)
                            .color(c.ink),
                    ]
                    .spacing(4)
                    .into(),
                    [8, 10],
                    c,
                );

                let wind_num = ex
                    .weather_wind
                    .split_whitespace()
                    .next()
                    .unwrap_or("0")
                    .to_string();
                let wind_tile = sekai_glossy_tile(
                    row![
                        column![
                            text(format!("WIND · {}", ex.weather_wind_dir))
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.ink_sub),
                            row![
                                text(wind_num).font(BOLD_FONT).size(21.0).color(c.ink),
                                text("km/h").size(10.0).color(c.ink_sub),
                            ]
                            .spacing(3)
                            .align_y(Alignment::End),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                        sekai_compass(ex.weather_wind_dir_deg, c),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                    [8, 10],
                    c,
                );

                let uv_tile = sekai_glossy_tile(
                    column![
                        text("UV INDEX").font(BOLD_FONT).size(9.5).color(c.ink_sub),
                        text(format!("{:.0}", ex.weather_uv))
                            .font(BOLD_FONT)
                            .size(21.0)
                            .color(c.ink),
                        sekai_uv_dots(ex.weather_uv, c),
                    ]
                    .spacing(3)
                    .into(),
                    [8, 10],
                    c,
                );

                let metrics_row = row![
                    container(hum_tile).width(Length::FillPortion(26)),
                    container(wind_tile).width(Length::FillPortion(46)),
                    container(uv_tile).width(Length::FillPortion(28)),
                ]
                .spacing(7);

                // Secondary Telemetry Strip (FEELS LIKE | PRESSURE | VISIBILITY)
                let mini_stat = |ic: &'static str, lbl: &'static str, val: String| -> Element<'a, M> {
                    row![
                        ms_icon_box(ic, 14.0, c.accent_mint, 16.0, 16.0),
                        column![
                            text(lbl).font(BOLD_FONT).size(8.5).color(c.ink_sub),
                            text(val).font(BOLD_FONT).size(11.5).color(c.ink),
                        ]
                        .spacing(1),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .width(Length::Fill)
                    .into()
                };

                let sec_strip = container(
                    row![
                        mini_stat("\u{F076}", "FEELS LIKE", ex.weather_feels.clone()),
                        mini_stat("\u{E9E4}", "PRESSURE", format!("{} hPa", ex.weather_pressure_hpa)),
                        mini_stat("\u{E8F4}", "VISIBILITY", format!("{:.1} km", ex.weather_visibility_km)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: Color { a: 0.25, ..c.surface_divider },
                        width: 1.0,
                        radius: 13.0.into(),
                    },
                    ..Default::default()
                });

                // Forecast Header + Hourly / Days switch
                let fc_hdr = row![
                    container(
                        row![
                            sekai_diamond(7.0, c.accent_mint, Color::TRANSPARENT),
                            text("FORECAST").font(BOLD_FONT).size(10.5).color(c.ink),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([5, 11])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_hover)),
                        border: Border {
                            radius: 10.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                    Space::new().width(Length::Fill),
                    container(sekai_segment_switch(
                        vec![
                            ("Hourly", args.weather_hourly, map_msg(ViewAction::WeatherSetHourly(true))),
                            ("Days", !args.weather_hourly, map_msg(ViewAction::WeatherSetHourly(false))),
                        ],
                        c,
                    ))
                    .width(136),
                ]
                .align_y(Alignment::Center);

                // Dark Forecast Capsule Rows (with temperature range pill bar + raindrop %!)
                let mut fc_col = column![].spacing(6);
                if args.weather_hourly && !ex.hourly.is_empty() {
                    for (idx, h) in ex.hourly.iter().take(3).enumerate() {
                        let first = idx == 0;
                        let badge = container(
                            text(h.hour.clone())
                                .font(BOLD_FONT)
                                .size(11.5)
                                .color(if first { c.on_accent } else { c.ink }),
                        )
                        .width(62)
                        .padding([4, 8])
                        .center_x(62)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(if first {
                                c.accent_mint
                            } else {
                                c.chip_fill
                            })),
                            border: Border {
                                radius: 8.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });
                        fc_col = fc_col.push(
                            container(
                                row![
                                    badge,
                                    ms_icon_box(weather_icon_cp(&h.kind), 18.0, c.accent_alt, 22.0, 20.0),
                                    text(format!("{}°C", h.temp)).font(BOLD_FONT).size(13.0).color(c.ink),
                                    Space::new().width(Length::Fill),
                                    ms_icon_box("\u{E798}", 13.0, c.accent_mint, 14.0, 14.0),
                                    text(format!("{}%", h.precip_pct)).font(BOLD_FONT).size(11.5).color(c.ink),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.surface_hover)),
                                border: Border {
                                    color: Color { a: 0.25, ..c.surface_divider },
                                    width: 1.0,
                                    radius: 13.0.into(),
                                },
                                ..Default::default()
                            }),
                        );
                    }
                } else {
                    let min_lo = ex.forecast.iter().map(|d| d.low).min().unwrap_or(20);
                    let max_hi = ex.forecast.iter().map(|d| d.high).max().unwrap_or(35).max(min_lo + 1);
                    for (idx, d) in ex.forecast.iter().take(3).enumerate() {
                        let first = idx == 0;
                        let badge = container(
                            text(d.day.clone())
                                .font(BOLD_FONT)
                                .size(11.5)
                                .color(if first { c.on_accent } else { c.ink }),
                        )
                        .width(62)
                        .padding([4, 8])
                        .center_x(62)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(if first {
                                c.accent_mint
                            } else {
                                c.chip_fill
                            })),
                            border: Border {
                                radius: 8.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });

                        // True offset pill: low..high spans the week's [min_lo, max_hi] range
                        let span = (max_hi - min_lo).max(1) as f32;
                        let left_p = (((d.low - min_lo) as f32 / span).clamp(0.0, 0.85) * 100.0)
                            .round() as u16;
                        let right_p = (((max_hi - d.high) as f32 / span).clamp(0.0, 0.85) * 100.0)
                            .round() as u16;
                        let mid_p = 100u16.saturating_sub(left_p).saturating_sub(right_p).max(12);
                        let mut range_row = row![].spacing(0).width(Length::Fill);
                        if left_p > 0 {
                            range_row = range_row.push(Space::new().width(Length::FillPortion(left_p)));
                        }
                        range_row = range_row.push(
                            container(Space::new().height(5.0))
                                .width(Length::FillPortion(mid_p))
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(c.accent_mint)),
                                    border: Border {
                                        radius: 3.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                        );
                        if right_p > 0 {
                            range_row = range_row.push(Space::new().width(Length::FillPortion(right_p)));
                        }
                        let range_bar = container(range_row)
                        .width(58)
                        .height(6)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            border: Border {
                                radius: 3.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });

                        fc_col = fc_col.push(
                            container(
                                row![
                                    badge,
                                    ms_icon_box(weather_icon_cp(&d.kind), 18.0, c.accent_alt, 22.0, 20.0),
                                    text(format!("{}°", d.high)).font(BOLD_FONT).size(13.5).color(c.ink),
                                    text(format!("{}°", d.low)).size(11.5).color(c.ink_sub),
                                    Space::new().width(Length::Fill),
                                    range_bar,
                                    ms_icon_box("\u{E798}", 12.5, c.accent_mint, 14.0, 14.0),
                                    text(format!("{}%", d.precip_pct))
                                        .font(BOLD_FONT)
                                        .size(11.5)
                                        .color(c.ink)
                                        .width(34),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.surface_hover)),
                                border: Border {
                                    color: Color { a: 0.25, ..c.surface_divider },
                                    width: 1.0,
                                    radius: 13.0.into(),
                                },
                                ..Default::default()
                            }),
                        );
                    }
                }

                let updated_lbl = if ex.weather_updated.is_empty() {
                    "Owabong Purbalingga".to_string()
                } else {
                    format!("Updated {}", ex.weather_updated)
                };
                let footer = container(text(updated_lbl).size(10.5).color(c.ink_sub))
                    .width(Length::Fill)
                    .center_x(Length::Fill);

                column![plate, loc_row, metrics_row, sec_strip, fc_hdr, fc_col, footer]
                    .spacing(8)
                    .into()
            };

            let card = mouse_area(sekai_card(column![top_tabs, body].spacing(10).into(), 356.0, 13, c))
                .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .into(),
            )
        }
        BarPopup::Resources => {
            let ex = args.extras;
            let tel = &args.laptop.telemetry;
            let (cpu_word, cpu_col, _) = load_tier(ex.cpu_pct, c);
            let (mem_word, mem_col, _) = load_tier(ex.ram_pct, c);

            let cpu_plate = sekai_hero_plate(
                column![
                    row![
                        ms_icon_box("\u{E9E4}", 16.0, c.on_accent, 18.0, 18.0),
                        text("CPU LOAD").font(BOLD_FONT).size(10.5).color(c.on_accent),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    sticker_text(
                        format!("{}%", ex.cpu_pct),
                        32.0,
                        116.0,
                        42.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                    sekai_chip_pill(
                        text(cpu_word).font(BOLD_FONT).size(9.5).color(c.ring_white).into(),
                        Background::Color(c.chip_fill),
                        9.0,
                        [2, 8],
                        c,
                    ),
                ]
                .spacing(3)
                .padding([8, 12])
                .into(),
                116.0,
                mix_col(cpu_col, Color::WHITE, 0.22),
                cpu_col,
                16.0,
                c,
            );

            let mem_plate = sekai_hero_plate(
                column![
                    row![
                        ms_icon_box("\u{E322}", 16.0, c.on_accent, 18.0, 18.0),
                        text("RAM LOAD").font(BOLD_FONT).size(10.5).color(c.on_accent),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    sticker_text(
                        format!("{}%", ex.ram_pct),
                        32.0,
                        116.0,
                        42.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                    sekai_chip_pill(
                        text(mem_word).font(BOLD_FONT).size(9.5).color(c.ring_white).into(),
                        Background::Color(c.chip_fill),
                        9.0,
                        [2, 8],
                        c,
                    ),
                ]
                .spacing(3)
                .padding([8, 12])
                .into(),
                116.0,
                mix_col(mem_col, Color::WHITE, 0.22),
                mem_col,
                16.0,
                c,
            );

            let gauge_block = |lbl: &'static str, pct: u8, col: Color| -> Element<'a, M> {
                column![
                    row![
                        sekai_diamond(7.0, col, Color::TRANSPARENT),
                        text(lbl).font(BOLD_FONT).size(10.5).color(c.ink_sub),
                        Space::new().width(Length::Fill),
                        text(format!("{pct}%")).font(BOLD_FONT).size(11.5).color(c.ink),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sekai_slanted_gauge(
                        pct as f32,
                        mix_col(col, Color::WHITE, 0.25),
                        col,
                        c.surface_hover,
                        c.line,
                        16.0,
                    ),
                ]
                .spacing(4)
                .into()
            };

            let meta_row = row![
                sekai_glossy_tile(
                    column![
                        text("MEMORY").font(BOLD_FONT).size(9.0).color(c.ink_sub),
                        text(format!("{:.1} / {:.1} GB", ex.mem_used_gb, ex.mem_total_gb))
                            .font(BOLD_FONT)
                            .size(12.5)
                            .color(c.ink),
                    ]
                    .spacing(2)
                    .into(),
                    [7, 10],
                    c,
                ),
                sekai_glossy_tile(
                    column![
                        text("THERMALS").font(BOLD_FONT).size(9.0).color(c.ink_sub),
                        text(format!("CPU {}°C · GPU {}°C", tel.cpu_temp, tel.gpu_temp))
                            .font(BOLD_FONT)
                            .size(12.5)
                            .color(c.ink),
                    ]
                    .spacing(2)
                    .into(),
                    [7, 10],
                    c,
                ),
            ]
            .spacing(8);

            let btop_btn = sekai_pill_btn(
                row![
                    ms_icon_box("\u{E868}", 16.0, c.on_accent, 18.0, 18.0),
                    text("Open System Monitor")
                        .font(BOLD_FONT)
                        .size(12.5)
                        .color(c.on_accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                v_grad(c.accent_mint, c.accent_cyan),
                14.0,
                [8, 12],
                c,
                map_msg(ViewAction::RunCommand("monitor")),
            );

            let card = mouse_area(sekai_card(
                column![
                    row![cpu_plate, mem_plate].spacing(10),
                    gauge_block("CPU UTILIZATION", ex.cpu_pct, cpu_col),
                    gauge_block("RAM UTILIZATION", ex.ram_pct, mem_col),
                    meta_row,
                    btop_btn,
                ]
                .spacing(10)
                .into(),
                352.0,
                14,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 18.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .into(),
            )
        }
        BarPopup::Battery => {
            let cap = args.laptop.power_supply.battery_capacity.clamp(0, 100) as u8;
            let ac = args.laptop.power_supply.ac_online;
            let (word, tier_col) = bat_tier(cap, ac, c);

            // SekaiPlate Hero Header (BatteryPopup.qml life-gauge look!)
            let beat_diamonds = row![
                sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                sekai_diamond(7.0, Color { a: 0.65, ..c.on_accent }, Color::TRANSPARENT),
                sekai_diamond(7.0, Color { a: 0.35, ..c.on_accent }, Color::TRANSPARENT),
            ]
            .spacing(4);

            let plate_inner = row![
                column![
                    sticker_text(
                        format!("{cap}%"),
                        44.0,
                        136.0,
                        54.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                    row![
                        ms_icon_box(battery_icon_cp(cap, ac), 16.0, c.on_accent, 18.0, 16.0),
                        text(if ac { "Charging · AC" } else { "On Battery" })
                            .font(BOLD_FONT)
                            .size(12.0)
                            .color(c.on_accent),
                        Space::new().width(4),
                        beat_diamonds,
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                ]
                .spacing(2)
                .width(Length::Fill),
                sekai_tilted_stamp(
                    "",
                    word,
                    -6.0,
                    c.chip_fill,
                    c.ring_white,
                    tier_col,
                    110.0,
                    50.0,
                    c,
                ),
            ]
            .padding([10, 14])
            .align_y(Alignment::Center);

            let plate = sekai_hero_plate(
                plate_inner.into(),
                108.0,
                mix_col(tier_col, Color::WHITE, 0.24),
                tier_col,
                18.0,
                c,
            );

            // 10-Segment Slanted Life Gauge inside recessed track
            let gauge_box = container(
                column![
                    row![
                        sekai_diamond(7.0, tier_col, Color::TRANSPARENT),
                        text("LIFE GAUGE").font(BOLD_FONT).size(10.0).color(c.ink_sub),
                        Space::new().width(Length::Fill),
                        text(format!("{cap} / 100")).font(BOLD_FONT).size(10.5).color(c.ink),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sekai_slanted_gauge(
                        cap as f32,
                        mix_col(tier_col, Color::WHITE, 0.25),
                        tier_col,
                        c.chip_fill,
                        c.line,
                        18.0,
                    ),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding([9, 11])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color { a: 0.25, ..c.surface_divider },
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

            // 3 Double-Outlined Power Profile Keycaps (Saver / Balanced / Boost)
            let cur_mode = args.laptop.mode.as_str();
            let mode_key = |id: &'static str, lbl: &'static str| -> Element<'a, M> {
                let on = cur_mode == id;
                sekai_pill_btn(
                    text(lbl)
                        .font(BOLD_FONT)
                        .size(12.0)
                        .color(if on { c.on_accent } else { c.ink })
                        .into(),
                    if on {
                        v_grad(c.accent_mint, c.accent_cyan)
                    } else {
                        Background::Color(c.chip_fill)
                    },
                    13.0,
                    [7, 6],
                    c,
                    map_msg(ViewAction::SetPowerMode(id.into())),
                )
            };

            let guard = row![
                sekai_glossy_tile(
                    column![
                        text("CHARGE GUARD").font(BOLD_FONT).size(9.0).color(c.ink_sub),
                        text(format!(
                            "{}–{}%",
                            args.laptop.battery.charge_start, args.laptop.battery.charge_end
                        ))
                        .font(BOLD_FONT)
                        .size(13.5)
                        .color(c.ink),
                    ]
                    .spacing(2)
                    .into(),
                    [7, 10],
                    c,
                ),
                sekai_glossy_tile(
                    column![
                        text("FAN PROFILE").font(BOLD_FONT).size(9.0).color(c.ink_sub),
                        text(args.laptop.fan_mode.to_ascii_uppercase())
                            .font(BOLD_FONT)
                            .size(13.5)
                            .color(c.accent_mint),
                    ]
                    .spacing(2)
                    .into(),
                    [7, 10],
                    c,
                ),
            ]
            .spacing(8);

            let hub_btn = sekai_pill_btn(
                row![
                    ms_icon_box("\u{E429}", 17.0, c.on_accent, 18.0, 18.0),
                    text("Buka Control Hub")
                        .font(BOLD_FONT)
                        .size(13.0)
                        .color(c.on_accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                v_grad(c.accent_mint, c.accent_cyan),
                14.0,
                [8, 12],
                c,
                map_msg(ViewAction::OpenHub),
            );

            let card = mouse_area(sekai_card(
                column![
                    plate,
                    gauge_box,
                    row![
                        mode_key("battery", "Saver"),
                        mode_key("balanced", "Balanced"),
                        mode_key("performance", "Boost"),
                    ]
                    .spacing(7),
                    guard,
                    hub_btn,
                ]
                .spacing(10)
                .into(),
                350.0,
                14,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 18.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .into(),
            )
        }
        BarPopup::Notifications => {
            let card = mouse_area(crate::notify::view_notify_history(
                args.palette,
                args.notifications,
                map_msg(ViewAction::NotifyToggleDnd),
                map_msg(ViewAction::NotifyClear),
                move |id| map_msg(ViewAction::NotifyDismiss(id)),
            ))
            .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 88.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .into(),
            )
        }
        BarPopup::Workspaces => {
            let header = sekai_hero_plate(
                row![
                    column![
                        row![
                            sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                            text("WORKSPACE OVERVIEW")
                                .font(BOLD_FONT)
                                .size(10.0)
                                .color(c.on_accent),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                        sticker_text(
                            format!("{} windows", args.niri.windows.len()),
                            21.0,
                            170.0,
                            30.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Left,
                        ),
                    ]
                    .spacing(1),
                    Space::new().width(Length::Fill),
                    sekai_pill_btn(
                        text("\u{e5cd}").font(MS_FONT).size(15.0).color(c.ring_white).into(),
                        Background::Color(c.chip_fill),
                        10.0,
                        [4, 8],
                        c,
                        map_msg(ViewAction::CloseBarPopup),
                    ),
                ]
                .spacing(8)
                .padding([8, 12])
                .align_y(Alignment::Center)
                .into(),
                66.0,
                c.accent_mint,
                c.accent_cyan,
                16.0,
                c,
            );

            let mut ws_col = column![].spacing(8);
            for ws in &args.niri.workspaces {
                let ws_wins: Vec<_> = args
                    .niri
                    .windows
                    .iter()
                    .filter(|w| w.workspace_id == Some(ws.id))
                    .collect();
                let ws_active = ws.is_focused || ws.is_active;
                let ws_lbl = ws
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("Workspace {}", ws.idx));
                let ws_urgent = ws_wins.iter().any(|w| w.is_urgent);
                let win_count = ws_wins.len();
                let coin_fill = if ws_active {
                    c.accent_mint
                } else if ws_urgent {
                    c.coral
                } else if win_count > 0 {
                    c.accent_cyan
                } else {
                    c.surface
                };
                // Left color rail: mint when active, quiet divider otherwise
                let rail_col = if ws_active {
                    c.accent_mint
                } else {
                    c.surface_divider
                };
                let ws_hdr = button(
                    row![
                        container(Space::new().width(3.0).height(24.0)).style(move |_| {
                            container::Style {
                                background: Some(Background::Color(rail_col)),
                                border: Border {
                                    radius: 2.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }
                        }),
                        sekai_ws_token(WsTokenArgs {
                            label: ws.idx.to_string(),
                            active: ws_active,
                            occupied: win_count > 0,
                            urgent: ws_urgent,
                            other_display: false,
                            window_count: win_count,
                            fill: coin_fill,
                            size: 28.0,
                            c,
                        }),
                        text(ws_lbl)
                            .font(BOLD_FONT)
                            .size(11.5)
                            .color(if ws_active { c.accent_mint } else { c.ink }),
                        Space::new().width(Length::Fill),
                        sekai_chip_pill(
                            text(format!("{} win", win_count))
                                .font(BOLD_FONT)
                                .size(9.0)
                                .color(c.ink_sub)
                                .into(),
                            Background::Color(c.chip_fill),
                            10.0,
                            [3, 7],
                            c,
                        ),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([4, 8])
                .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: if ws_active { c.accent_mint } else { c.surface_divider },
                        width: 1.0,
                        radius: 9.0.into(),
                    },
                    ..Default::default()
                });

                let mut group = column![ws_hdr].spacing(4);
                if ws_wins.is_empty() {
                    let empty_slot = row![
                        sekai_diamond(5.0, c.surface_divider, Color::TRANSPARENT),
                        text("Empty workspace")
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.ink_sub),
                        Space::new().width(Length::Fill),
                        text("0 wins")
                            .font(BOLD_FONT)
                            .size(9.0)
                            .color(c.ink_sub),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center);
                    group = group.push(
                        container(empty_slot)
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(Color {
                                    a: 0.45,
                                    ..c.surface_divider
                                })),
                                border: Border {
                                    color: c.surface_divider,
                                    width: 1.0,
                                    radius: 9.0.into(),
                                },
                                ..Default::default()
                            }),
                    );
                } else {
                    for win in ws_wins {
                        let app_raw = win.app_id.as_deref().unwrap_or("App");
                        let title = win.title.as_deref().unwrap_or("");
                        // Browser-PWA app IDs (chrome-<hash>, brave-*, vivaldi-*, chromium-*)
                        // collapse to a clean "Web App" label — the window title carries identity.
                        let app = window_app_label(app_raw, title);
                        let is_foc = win.is_focused;
                        let is_urg = win.is_urgent;
                        let is_fs = win.is_fullscreen;
                        let wid = win.id;

                        let state_tag = if is_foc {
                            ("LIVE", c.accent_mint)
                        } else if is_urg {
                            ("URG", c.coral)
                        } else if is_fs {
                            ("FS", c.yellow)
                        } else {
                            ("", c.ink_sub)
                        };
                        let has_stamp = !state_tag.0.is_empty();

                        let mut tag_row = row![
                            text(truncate_chars(&app, 18))
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(if is_urg { c.coral } else { c.accent_mint }),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center);
                        if is_fs {
                            tag_row = tag_row.push(
                                text("FULLSCREEN")
                                    .font(BOLD_FONT)
                                    .size(8.5)
                                    .color(c.yellow),
                            );
                        }

                        let focus_btn = button(
                            row![
                                column![
                                    tag_row,
                                    text(truncate_chars(title, 38))
                                        .size(11.5)
                                        .color(c.ink),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                Space::new().width(Length::Fill),
                                if has_stamp {
                                    // Double-bordered arcade status stamp (outer ring + inner face)
                                    Element::from(
                                        container(
                                            text(state_tag.0)
                                                .font(BOLD_FONT)
                                                .size(8.5)
                                                .color(c.on_accent),
                                        )
                                        .width(38.0)
                                        .height(22.0)
                                        .center_x(38.0)
                                        .center_y(22.0)
                                        .style(move |_| container::Style {
                                            background: Some(Background::Color(state_tag.1)),
                                            border: Border {
                                                color: c.ring_white,
                                                width: 1.6,
                                                radius: 7.0.into(),
                                            },
                                            ..Default::default()
                                        }),
                                    )
                                } else {
                                    Element::from(Space::new().width(0).height(0))
                                },
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([6, 9])
                        .on_press(map_msg(ViewAction::FocusWindow(wid)))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if is_foc || hov {
                                    mix_col(c.surface_hover, c.accent_cyan, 0.24)
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if is_urg {
                                        c.coral
                                    } else if is_foc {
                                        c.accent_mint
                                    } else {
                                        c.surface_divider
                                    },
                                    width: if is_foc || is_urg { 1.4 } else { 1.0 },
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            }
                        });

                        let close_w = button(
                            container(
                                text("\u{e5cd}")
                                    .font(MS_FONT)
                                    .size(14.0)
                                    .color(c.coral),
                            )
                            .width(26.0)
                            .height(28.0)
                            .center_x(26.0)
                            .center_y(28.0),
                        )
                        .padding(0)
                        .on_press(map_msg(ViewAction::CloseWindow(wid)))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    Color { a: 0.25, ..c.coral }
                                } else {
                                    c.chip_fill
                                })),
                                border: Border {
                                    color: c.surface_divider,
                                    width: 1.0,
                                    radius: 8.0.into(),
                                },
                                ..Default::default()
                            }
                        });

                        // Crisp left accent rail: mint when focused, coral when urgent
                        let rail_col = if is_foc {
                            c.accent_mint
                        } else if is_urg {
                            c.coral
                        } else {
                            c.surface_divider
                        };
                        group = group.push(
                            row![
                                container(Space::new().width(3.0)).style(move |_| {
                                    container::Style {
                                        background: Some(Background::Color(rail_col)),
                                        border: Border {
                                            radius: 2.0.into(),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    }
                                })
                                .height(Length::Fill),
                                focus_btn,
                                close_w,
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        );
                    }
                }
                ws_col = ws_col.push(group);
            }

            let list = scrollable(ws_col)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(Length::Fixed(310.0))
                .width(Length::Fill);

            let card = mouse_area(sekai_card(
                column![header, list].spacing(9).into(),
                404.0,
                12,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));

            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::Center)
                    .into(),
            )
        }
        BarPopup::Tray => {
            let mut body_col = column![].spacing(6);
            if let Some((svc, mpath, title)) = args.tray_menu_target {
                let back_btn = sekai_pill_btn(
                    row![
                        ms_icon_box("\u{e5c4}", 15.0, c.ring_white, 16.0, 16.0),
                        text("Kembali").font(BOLD_FONT).size(11.0).color(c.ring_white),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                    Background::Color(c.chip_fill),
                    11.0,
                    [4, 10],
                    c,
                    map_msg(ViewAction::TrayMenuBack),
                );
                let header = sekai_hero_plate(
                    row![
                        back_btn,
                        column![
                            text("TRAY MENU")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.on_accent),
                            text(truncate_chars(title, 24))
                                .font(BOLD_FONT)
                                .size(15.5)
                                .color(c.on_accent),
                        ]
                        .spacing(1),
                    ]
                    .spacing(10)
                    .padding([8, 12])
                    .align_y(Alignment::Center)
                    .into(),
                    60.0,
                    c.accent_mint,
                    c.accent_cyan,
                    15.0,
                    c,
                );
                body_col = body_col.push(header);

                fn push_menu_entries<'b, M: Clone + 'b>(
                    mut col: iced::widget::Column<'b, M>,
                    entries: &'b [TrayMenuEntry],
                    svc: &str,
                    mpath: &str,
                    depth: u16,
                    c: SekaiPalette,
                    map_msg: fn(ViewAction) -> M,
                ) -> iced::widget::Column<'b, M> {
                    for ent in entries {
                        if ent.is_separator {
                            col = col.push(
                                container(Space::new().width(Length::Fill).height(1.0))
                                    .padding([2, 8])
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(Color {
                                            a: 0.35,
                                            ..c.surface_divider
                                        })),
                                        ..Default::default()
                                    }),
                            );
                            continue;
                        }
                        if ent.label.trim().is_empty() && ent.children.is_empty() {
                            continue;
                        }
                        let toggle_glyph = match (ent.toggle_type.as_str(), ent.toggle_state) {
                            ("checkmark", 1) => Some("\u{e834}"),
                            ("checkmark", _) => Some("\u{e835}"),
                            ("radio", 1) => Some("\u{e837}"),
                            ("radio", _) => Some("\u{e836}"),
                            _ => None,
                        };
                        let mut label_row = row![].spacing(6).align_y(Alignment::Center);
                        if depth > 0 {
                            label_row = label_row.push(Space::new().width((depth * 12) as f32));
                            label_row = label_row.push(sekai_diamond(
                                5.0,
                                c.accent_cyan,
                                Color::TRANSPARENT,
                            ));
                        }
                        if let Some(tg) = toggle_glyph {
                            label_row = label_row.push(ms_icon_box(
                                tg,
                                15.0,
                                if ent.toggle_state == 1 {
                                    c.accent_mint
                                } else {
                                    c.ink_sub
                                },
                                16.0,
                                16.0,
                            ));
                        }
                        label_row = label_row.push(
                            text(truncate_chars(&ent.label, 34))
                                .size(12.0)
                                .font(BOLD_FONT)
                                .color(if ent.enabled { c.ink } else { c.ink_sub }),
                        );
                        let row_btn = button(label_row)
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(move |_, st| {
                                let hov = ent.enabled && matches!(st, button::Status::Hovered);
                                button::Style {
                                    background: Some(Background::Color(if hov {
                                        mix_col(c.surface_hover, c.accent_cyan, 0.28)
                                    } else {
                                        c.surface_hover
                                    })),
                                    border: Border {
                                        color: if hov {
                                            c.accent_mint
                                        } else {
                                            Color {
                                                a: 0.25,
                                                ..c.surface_divider
                                            }
                                        },
                                        width: 1.0,
                                        radius: 9.0.into(),
                                    },
                                    ..Default::default()
                                }
                            });
                        let row_el: Element<'b, M> = if ent.enabled && ent.children.is_empty() {
                            row_btn
                                .on_press(map_msg(ViewAction::TrayMenuClick {
                                    service: svc.to_string(),
                                    menu_path: mpath.to_string(),
                                    id: ent.id,
                                }))
                                .into()
                        } else {
                            row_btn.into()
                        };
                        col = col.push(row_el);
                        if !ent.children.is_empty() {
                            col = push_menu_entries(
                                col,
                                &ent.children,
                                svc,
                                mpath,
                                depth + 1,
                                c,
                                map_msg,
                            );
                        }
                    }
                    col
                }

                let menu_col = if args.tray_menu_entries.is_empty() {
                    column![
                        container(
                            text("Memuat menu atau tidak ada item...")
                                .size(12.0)
                                .color(c.ink_sub),
                        )
                        .width(Length::Fill)
                        .padding([20, 8])
                        .align_x(Alignment::Center)
                    ]
                } else {
                    push_menu_entries(
                        column![].spacing(4),
                        args.tray_menu_entries,
                        svc,
                        mpath,
                        0,
                        c,
                        map_msg,
                    )
                };
                body_col = body_col.push(
                    scrollable(menu_col)
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::hidden(),
                        ))
                        .height(Length::Fixed(270.0))
                        .width(Length::Fill),
                );
            } else {
                let header = sekai_hero_plate(
                    row![
                        column![
                            row![
                                sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                                text("SYSTEM TRAY")
                                    .font(BOLD_FONT)
                                    .size(9.5)
                                    .color(c.on_accent),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                            sticker_text(
                                format!("{} apps", args.tray.items.len()),
                                20.0,
                                150.0,
                                28.0,
                                c.number_fill,
                                c.ring_white,
                                c.line,
                                iced::alignment::Horizontal::Left,
                            ),
                        ]
                        .spacing(0),
                        Space::new().width(Length::Fill),
                        sekai_chip_pill(
                            text("SNI · DBusMenu")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.ring_white)
                                .into(),
                            Background::Color(c.chip_fill),
                            10.0,
                            [3, 8],
                            c,
                        ),
                    ]
                    .spacing(8)
                    .padding([8, 12])
                    .align_y(Alignment::Center)
                    .into(),
                    62.0,
                    c.accent_mint,
                    c.accent_cyan,
                    15.0,
                    c,
                );
                body_col = body_col.push(header);

                let mut items_col = column![].spacing(5);
                if args.tray.items.is_empty() {
                    items_col = items_col.push(
                        container(
                            text("Belum ada aplikasi tray aktif (Vesktop, Steam, OBS, dll.)")
                                .size(12.0)
                                .color(c.ink_sub),
                        )
                        .width(Length::Fill)
                        .padding([22, 8])
                        .align_x(Alignment::Center),
                    );
                } else {
                    for it in &args.tray.items {
                        let icon_el: Element<'a, M> = match it
                            .icon_path
                            .as_deref()
                            .and_then(|p| args.tray_icons.get(p))
                        {
                            Some(ActiveAppIcon::Png(h)) => iced::widget::image(h.clone())
                                .width(22)
                                .height(22)
                                .content_fit(ContentFit::Contain)
                                .into(),
                            Some(ActiveAppIcon::Svg(h)) => iced::widget::svg(h.clone())
                                .width(22)
                                .height(22)
                                .content_fit(ContentFit::Contain)
                                .into(),
                            _ => container(
                                text(
                                    it.title
                                        .chars()
                                        .next()
                                        .unwrap_or('T')
                                        .to_ascii_uppercase()
                                        .to_string(),
                                )
                                .font(BOLD_FONT)
                                .size(12.0)
                                .color(c.on_accent),
                            )
                            .width(22)
                            .height(22)
                            .center_x(22)
                            .center_y(22)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.accent_mint)),
                                border: Border {
                                    radius: 6.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .into(),
                        };
                        let attn = it.status.eq_ignore_ascii_case("NeedsAttention");
                        let click_msg = if it.item_is_menu
                            && let Some(mp) = &it.menu_path
                        {
                            ViewAction::TrayOpenMenu {
                                service: it.service.clone(),
                                menu_path: mp.clone(),
                                title: it.title.clone(),
                            }
                        } else {
                            ViewAction::TrayActivate {
                                service: it.service.clone(),
                                path: it.path.clone(),
                                secondary: false,
                            }
                        };
                        let main_btn = button(
                            row![
                                icon_el,
                                column![
                                    text(truncate_chars(&it.title, 24))
                                        .font(BOLD_FONT)
                                        .size(12.0)
                                        .color(c.ink),
                                    text(if attn {
                                        "Perlu perhatian"
                                    } else if it.pinned {
                                        "Disematkan di Top Bar"
                                    } else {
                                        "Tray aktif"
                                    })
                                    .size(9.5)
                                    .color(if attn { c.coral } else { c.ink_sub }),
                                ]
                                .spacing(1)
                                .width(Length::Fill),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([6, 9])
                        .on_press(map_msg(click_msg))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    mix_col(c.surface_hover, c.accent_cyan, 0.24)
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if attn {
                                        c.coral
                                    } else if hov {
                                        c.accent_mint
                                    } else {
                                        c.surface_divider
                                    },
                                    width: 1.1,
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            }
                        });

                        let pin_btn = button(ms_icon_box(
                            if it.pinned { "\u{f10d}" } else { "\u{f026}" },
                            15.0,
                            if it.pinned { c.accent_mint } else { c.ink_sub },
                            26.0,
                            28.0,
                        ))
                        .padding(0)
                        .on_press(map_msg(ViewAction::TrayTogglePin(it.id.clone())))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    c.surface_hover
                                } else {
                                    c.chip_fill
                                })),
                                border: Border {
                                    color: c.surface_divider,
                                    width: 1.0,
                                    radius: 8.0.into(),
                                },
                                ..Default::default()
                            }
                        });

                        let mut r = row![main_btn, pin_btn]
                            .spacing(5)
                            .align_y(Alignment::Center);
                        if let Some(mp) = &it.menu_path {
                            let menu_btn = button(ms_icon_box(
                                "\u{e5cc}",
                                16.0,
                                c.ring_white,
                                26.0,
                                28.0,
                            ))
                            .padding(0)
                            .on_press(map_msg(ViewAction::TrayOpenMenu {
                                service: it.service.clone(),
                                menu_path: mp.clone(),
                                title: it.title.clone(),
                            }))
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered);
                                button::Style {
                                    background: Some(Background::Color(if hov {
                                        mix_col(c.chip_fill, c.accent_cyan, 0.30)
                                    } else {
                                        c.chip_fill
                                    })),
                                    border: Border {
                                        color: c.surface_divider,
                                        width: 1.0,
                                        radius: 8.0.into(),
                                    },
                                    ..Default::default()
                                }
                            });
                            r = r.push(menu_btn);
                        }
                        items_col = items_col.push(r);
                    }
                }
                if args.tray.items.is_empty() {
                    body_col = body_col.push(
                        container(
                            text("Belum ada aplikasi tray aktif (Vesktop, Steam, OBS, dll.)")
                                .size(11.5)
                                .color(c.ink_sub),
                        )
                        .width(Length::Fill)
                        .padding([16, 8])
                        .align_x(Alignment::Center),
                    );
                } else {
                    body_col = body_col.push(
                        scrollable(items_col)
                            .direction(scrollable::Direction::Vertical(
                                scrollable::Scrollbar::hidden(),
                            ))
                            .height(Length::Fixed(240.0))
                            .width(Length::Fill),
                    );
                }
            }

            let card = mouse_area(sekai_card(body_col.into(), 348.0, 12, c))
                .on_press(map_msg(ViewAction::Noop));

            Some(
                container(card)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 112.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .align_x(Alignment::End)
                    .into(),
            )
        }
        BarPopup::Privacy => {
            let p = args.privacy;
            let count = p.mic_apps.len() + p.audio_apps.len() + p.screen_apps.len();
            let header = sekai_hero_plate(
                row![
                    column![
                        row![
                            sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                            text("PRIVACY GUARD")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.on_accent),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                        sticker_text(
                            if count == 0 {
                                "Aman".into()
                            } else {
                                format!("{count} aktif")
                            },
                            20.0,
                            116.0,
                            28.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Left,
                        ),
                    ]
                    .spacing(0),
                    Space::new().width(Length::Fill),
                    container(sekai_pill_btn(
                        row![
                            ms_icon_box(
                                if p.mic_muted { "\u{e02b}" } else { "\u{e029}" },
                                15.0,
                                c.ring_white,
                                16.0,
                                16.0,
                            ),
                            text(if p.mic_muted { "Unmute" } else { "Mute Mic" })
                                .font(BOLD_FONT)
                                .size(10.5)
                                .color(c.ring_white)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center)
                        .into(),
                        Background::Color(c.chip_fill),
                        11.0,
                        [5, 10],
                        c,
                        map_msg(ViewAction::ToggleMic),
                    ))
                    .width(108.0),
                ]
                .spacing(8)
                .padding([8, 12])
                .align_y(Alignment::Center)
                .into(),
                64.0,
                if p.any_live() {
                    mix_col(c.coral, Color::WHITE, 0.20)
                } else {
                    c.accent_mint
                },
                if p.any_live() { c.coral } else { c.accent_cyan },
                15.0,
                c,
            );

            let section = |cp: &'static str, title: &'static str, apps: &[String], col: Color| -> Element<'a, M> {
                let has_apps = !apps.is_empty();
                let body = if !has_apps {
                    "Tidak ada aplikasi aktif".to_string()
                } else {
                    apps.join(" · ")
                };
                container(
                    row![
                        ms_icon_box(cp, 18.0, if !has_apps { c.ink_sub } else { col }, 24.0, 24.0),
                        column![
                            text(title).font(BOLD_FONT).size(11.5).color(c.ink),
                            text(body)
                                .size(10.5)
                                .color(if !has_apps { c.ink_sub } else { col }),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: if !has_apps { c.surface_divider } else { col },
                        width: 1.1,
                        radius: 11.0.into(),
                    },
                    ..Default::default()
                })
                .into()
            };

            let card = mouse_area(sekai_card(
                column![
                    header,
                    section("\u{e029}", "Mikrofon", &p.mic_apps, c.coral),
                    section("\u{e1b8}", "Audio Sistem (Capture)", &p.audio_apps, c.yellow),
                    section("\u{e0e2}", "Screen Share / Portal", &p.screen_apps, c.pink),
                ]
                .spacing(7)
                .into(),
                344.0,
                12,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));

            Some(
                container(card)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 0.0,
                        left: 16.0,
                    })
                    .align_x(Alignment::Start)
                    .into(),
            )
        }
        BarPopup::Updates => {
            let u = args.updates;
            let subtitle = match u.check_state.as_str() {
                "checking" => "Memeriksa...".to_string(),
                "nocmd" => "checkupdates missing".to_string(),
                "error" => "Gagal cek".to_string(),
                _ if u.total == 0 => "Terkini".to_string(),
                _ if u.aur_count > 0 => format!("{} repo · {} AUR", u.repo_count, u.aur_count),
                _ => format!("{} repo", u.repo_count),
            };
            let nudging = u.total >= 25;
            let header = sekai_hero_plate(
                row![
                    column![
                        row![
                            sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                            text("SYSTEM UPDATES")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.on_accent),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                        sticker_text(
                            if u.total > 0 {
                                format!("{} paket", u.total)
                            } else {
                                "Up to Date".into()
                            },
                            20.0,
                            152.0,
                            28.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Left,
                        ),
                    ]
                    .spacing(0),
                    Space::new().width(Length::Fill),
                    sekai_chip_pill(
                        text(subtitle)
                            .font(BOLD_FONT)
                            .size(9.8)
                            .color(c.ring_white)
                            .wrapping(text::Wrapping::None)
                            .into(),
                        Background::Color(c.chip_fill),
                        10.0,
                        [3, 9],
                        c,
                    ),
                ]
                .spacing(8)
                .padding([8, 12])
                .align_y(Alignment::Center)
                .into(),
                64.0,
                if nudging {
                    mix_col(c.yellow, Color::WHITE, 0.22)
                } else {
                    c.accent_mint
                },
                if nudging { c.yellow } else { c.accent_cyan },
                15.0,
                c,
            );

            let wibu_strip: Element<'a, M> = {
                let behind = u.wibu_behind;
                let status_str = if behind > 0 {
                    format!("{behind} commit baru di Luxion-AI/wibu-shell ({})", u.wibu_latest_sha)
                } else if !u.wibu_latest_sha.is_empty() {
                    format!("Wibu-Shell terkini · origin/main @ {}", u.wibu_latest_sha)
                } else {
                    "Wibu-Shell · Luxion-AI/wibu-shell".into()
                };
                container(
                    row![
                        ms_icon_box(
                            if behind > 0 { "\u{e923}" } else { "\u{e86c}" },
                            15.5,
                            if behind > 0 { c.yellow } else { c.green },
                            18.0,
                            18.0,
                        ),
                        text(status_str)
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.ink)
                            .width(Length::Fill),
                        button(
                            text(if behind > 0 { "Update Wibu" } else { "Sync" })
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(if behind > 0 { c.on_accent } else { c.ink })
                                .wrapping(text::Wrapping::None),
                        )
                        .padding([4, 9])
                        .on_press(map_msg(ViewAction::UpdatesSelfUpdate))
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(if behind > 0 {
                                c.accent_mint
                            } else {
                                c.surface_tile
                            })),
                            border: Border {
                                color: if behind > 0 { c.line } else { c.surface_divider },
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: if behind > 0 { c.yellow } else { c.surface_divider },
                        width: 1.1,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                })
                .into()
            };

            let pkg_body: Element<'a, M> = if u.packages.is_empty() {
                container(
                    text(if u.check_state == "checking" {
                        "Sedang memindai repositori Arch & AUR..."
                    } else {
                        "Tidak ada paket yang menunggu diperbarui."
                    })
                    .size(12.0)
                    .color(c.ink_sub),
                )
                .width(Length::Fill)
                .padding([16, 8])
                .align_x(Alignment::Center)
                .into()
            } else {
                let mut list_col = column![].spacing(4);
                for pkg in &u.packages {
                    let mut top_line = row![
                        text(truncate_chars(&pkg.name, 22))
                            .font(BOLD_FONT)
                            .size(11.5)
                            .color(c.ink),
                        Space::new().width(Length::Fill),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center);
                    if pkg.is_aur {
                        top_line = top_line.push(
                            container(text("AUR").font(BOLD_FONT).size(8.5).color(c.on_accent))
                                .padding([1, 5])
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(c.yellow)),
                                    border: Border {
                                        radius: 6.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                        );
                    }
                    list_col = list_col.push(
                        container(
                            column![
                                top_line,
                                text(format!(
                                    "{} → {}",
                                    truncate_chars(&pkg.old_ver, 16),
                                    truncate_chars(&pkg.new_ver, 16)
                                ))
                                .size(9.8)
                                .color(c.accent_mint),
                            ]
                            .spacing(1),
                        )
                        .width(Length::Fill)
                        .padding([5, 9])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.surface_hover)),
                            border: Border {
                                color: Color {
                                    a: 0.30,
                                    ..c.surface_divider
                                },
                                width: 1.0,
                                radius: 9.0.into(),
                            },
                            ..Default::default()
                        }),
                    );
                }
                scrollable(list_col)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .height(Length::Fixed(220.0))
                    .width(Length::Fill)
                    .into()
            };

            let actions = row![
                container(sekai_pill_btn(
                    row![
                        ms_icon_box("\u{e8d7}", 15.0, c.on_accent, 16.0, 16.0),
                        text("Upgrade Terminal")
                            .font(BOLD_FONT)
                            .size(11.5)
                            .color(c.on_accent)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .into(),
                    v_grad(c.accent_mint, c.accent_cyan),
                    12.0,
                    [6, 12],
                    c,
                    map_msg(ViewAction::UpdatesUpgrade),
                ))
                .width(Length::FillPortion(3)),
                container(sekai_pill_btn(
                    row![
                        ms_icon_box("\u{e5d5}", 15.0, c.ring_white, 16.0, 16.0),
                        text("Refresh")
                            .font(BOLD_FONT)
                            .size(11.0)
                            .color(c.ring_white)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                    Background::Color(c.chip_fill),
                    12.0,
                    [6, 10],
                    c,
                    map_msg(ViewAction::UpdatesRefresh),
                ))
                .width(Length::FillPortion(2)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let card = mouse_area(sekai_card(
                column![header, wibu_strip, pkg_body, actions].spacing(9).into(),
                366.0,
                12,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));

            Some(
                container(card)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 92.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .align_x(Alignment::End)
                    .into(),
            )
        }
    }
}

/// Case-insensitive prefix match against ugly raw browser PWA app-id namespaces.
fn is_pwa_app_id(app: &str) -> bool {
    let lower = app.to_ascii_lowercase();
    ["chrome-", "brave-", "vivaldi-", "chromium-"].iter().any(|p| lower.starts_with(p))
}

/// Display label for a window row: browser-PWA app IDs (raw hash namespaces)
/// collapse to a clean "Web App" chip — the window title carries identity.
fn window_app_label(app: &str, _title: &str) -> String {
    if is_pwa_app_id(app) {
        "Web App".to_string()
    } else {
        app.to_string()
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
        album_accent,
        audio_env,
        eq_phase,
        popup_highlighted: popup,
        popup_y,
        popup_progress,
        caffeine_on,
        night_light_on,
        modes,
        clock_24h,
        clock_seconds,
        tray,
        tray_icons,
        privacy,
        updates,
        bar_show_updates,
        bar_show_kb_layout,
        bar_style,
        ..
    } = &args;
    let is_capsule = *bar_style == "capsule";
    let is_straight = *bar_style == "straight";
    let is_transparent = *bar_style == "transparent";
    let bar_surface = mix_col(hex_color(&palette.deep), hex_color(&palette.surface), 0.35);
    let dark = hex_color(&palette.sticker_border);
    let deep = hex_color(&palette.deep);
    let primary_cont = hex_color(&palette.primary_cont);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let surface_var = hex_color(&palette.light_surface_var);
    let mint = hex_color(&palette.primary);
    let accent_hi = hex_color(&palette.light_accent);
    let cyan = hex_color(&palette.tertiary);
    let white = Color::WHITE;
    let dim_white = Color::from_rgba(1.0, 1.0, 1.0, 0.36);
    // 100% adaptive semantic hues derived straight from live wallpaper ThemePalette!
    let rose = hex_color(&palette.red);
    let coral = SekaiPalette::from_theme(palette).coral;
    let amber = hex_color(&palette.yellow);
    let lavender = hex_color(&palette.magenta);
    let green = hex_color(&palette.green);
    let ring_hover = mix_col(accent_hi, white, 0.72);
    let inner_bevel = Color::from_rgba(accent_hi.r, accent_hi.g, accent_hi.b, 0.30);
    let ws_colors = [cyan, rose, amber, lavender, green, mint];

    // Style-aware pill metrics (Float = full sticker double ring; Capsule/Straight = slim flat enamel; Transparent = borderless glassy tint)
    let pill_h = if is_capsule {
        31.0
    } else if is_straight {
        32.0
    } else if is_transparent {
        34.0
    } else {
        39.0
    };
    let pill_ring = if is_capsule || is_straight || is_transparent {
        0.0
    } else {
        2.6
    };
    let pill_bw = if is_capsule {
        1.4
    } else if is_straight || is_transparent {
        1.5
    } else {
        2.8
    };
    let pill_sh_y = if is_capsule {
        0.0
    } else if is_straight {
        1.5
    } else if is_transparent {
        2.0
    } else {
        4.0
    };
    let pill_rad = if is_capsule {
        13.0
    } else if is_straight {
        11.0
    } else if is_transparent {
        13.5
    } else {
        15.0
    };

    // Tonal enamel dark pill (subtle top-to-bottom depth + inner luminous hairline — never flat!)
    let chip_ps = |fill: Color, pad_x: u16| PillStyle {
        bg: if is_transparent {
            Background::Color(Color { a: 0.78, ..mix_col(fill, deep, 0.45) })
        } else {
            v_grad(mix_col(fill, primary_cont, 0.35), mix_col(fill, deep, 0.55))
        },
        border: if is_transparent {
            Color::from_rgba(accent_hi.r, accent_hi.g, accent_hi.b, 0.58)
        } else if is_capsule || is_straight {
            Color::from_rgba(1.0, 1.0, 1.0, 0.28)
        } else {
            dark
        },
        shadow: shadow_col,
        inner_rim: if is_capsule || is_straight {
            Color::TRANSPARENT
        } else {
            inner_bevel
        },
        ring_col: if is_capsule || is_straight || is_transparent {
            Color::TRANSPARENT
        } else {
            white
        },
        ring_hover: if is_capsule || is_straight || is_transparent {
            Color::from_rgba(mint.r, mint.g, mint.b, 0.22)
        } else {
            ring_hover
        },
        ring: pill_ring,
        border_w: pill_bw,
        height: pill_h,
        shadow_y: pill_sh_y,
        pad_x,
        radius: pill_rad,
    };
    let grad_ps = |top: Color, bot: Color, pad_x: u16, ring: f32| PillStyle {
        bg: v_grad(top, bot),
        border: if is_transparent {
            Color::from_rgba(1.0, 1.0, 1.0, 0.72)
        } else if is_capsule || is_straight {
            Color::from_rgba(1.0, 1.0, 1.0, 0.65)
        } else {
            dark
        },
        shadow: shadow_col,
        inner_rim: Color::from_rgba(1.0, 1.0, 1.0, 0.55),
        ring_col: if is_capsule || is_straight || is_transparent {
            Color::TRANSPARENT
        } else {
            white
        },
        ring_hover: if is_capsule || is_straight || is_transparent {
            Color::from_rgba(1.0, 1.0, 1.0, 0.25)
        } else {
            ring_hover
        },
        ring: if is_capsule || is_straight || is_transparent {
            0.0
        } else {
            ring
        },
        border_w: pill_bw,
        height: pill_h,
        shadow_y: pill_sh_y,
        pad_x,
        radius: pill_rad,
    };

    let (clock_hm, date_str) = local_clock_formatted(*clock_24h, *clock_seconds);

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
    let is_mono_bar = palette.theme_preset.eq_ignore_ascii_case("mono");
    let c_bar = SekaiPalette::from_theme(palette);
    let media_pill = if media_active {
        let track = truncate_chars(&extras.media_title, 18);
        let sub = if !extras.media_artist.is_empty() {
            truncate_chars(&extras.media_artist, 20)
        } else if extras.media_playing {
            "Playing".into()
        } else {
            "Paused".into()
        };
        let is_spot = extras.media_player.to_ascii_uppercase().contains("SPOTIFY");
        let (m_top, m_bot, m_glow) =
            media_plate_colors(*album_accent, is_mono_bar, is_spot, c_bar);
        let m_ink = if (0.2126 * m_bot.r + 0.7152 * m_bot.g + 0.0722 * m_bot.b) > 0.42 {
            dark
        } else {
            white
        };
        let art_el: Element<'a, M> = if let Some(h) = album_art {
            container(
                iced::widget::image((*h).clone())
                    .width(26)
                    .height(26)
                    .content_fit(ContentFit::Cover),
            )
            .width(26)
            .height(26)
            .clip(true)
            .style(move |_| container::Style {
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.55),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            ms_icon_box("\u{E6EE}", 18.0, m_ink, 24.0, 24.0)
        };
        let prog = if extras.media_len_secs > 0 {
            (extras.media_pos_secs as f32 / extras.media_len_secs as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let text_col_block = column![
            text(track)
                .font(BOLD_FONT)
                .size(10.0)
                .color(m_ink)
                .line_height(1.0)
                .wrapping(text::Wrapping::None),
            text(sub)
                .size(7.8)
                .color(Color { a: 0.78, ..m_ink })
                .line_height(1.0)
                .wrapping(text::Wrapping::None),
            sekai_progress_hairline(
                prog,
                *audio_env,
                Color::from_rgba(0.0, 0.0, 0.0, 0.22),
                mix_col(m_glow, white, 0.45),
                2.0,
            ),
        ]
        .spacing(1.5)
        .width(136);
        let text_col_clipped = container(text_col_block).width(136).clip(true);
        sekai_pill(
            row![
                art_el,
                container(rule::vertical(2))
                    .height(22)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color { a: 0.45, ..m_ink })),
                        ..Default::default()
                    }),
                text_col_clipped,
                Canvas::new(EqBarsCanvas {
                    playing: extras.media_playing,
                    phase: *eq_phase,
                    color: m_ink,
                })
                .width(18)
                .height(14),
            ]
            .spacing(7)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(m_top, m_bot, 7, 2.2),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Media))),
        )
    } else {
        // Calm dark-enamel resting pill when idle (blooms alive when music plays).
        sekai_pill(
            row![
                ms_icon("\u{E019}", 15.5, mint),
                text("Idle")
                    .font(MED_FONT)
                    .size(10.8)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into(),
            chip_ps(if *popup == BarPopup::Media { mix_col(dark, cyan, 0.25) } else { dark }, 10),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Media))),
        )
    };

    let media_pill = mouse_area(media_pill)
        .on_middle_press(map_msg(ViewAction::MediaToggle))
        .on_scroll(move |delta| {
            let y = match delta {
                mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
            };
            if y > 0.0 {
                map_msg(ViewAction::AdjustVolume(5))
            } else if y < 0.0 {
                map_msg(ViewAction::AdjustVolume(-5))
            } else {
                map_msg(ViewAction::Noop)
            }
        });

    let mut left_zone = row![active_pill, media_pill].spacing(7).align_y(Alignment::Center);
    if extras.recording {
        let pulse_bright = (extras.recording_secs % 2) == 0;
        let rec_dot = container(Space::new().width(8).height(8)).style(move |_| container::Style {
            background: Some(Background::Color(if pulse_bright {
                white
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.35)
            })),
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        let rec_pill = sekai_pill(
            row![
                rec_dot,
                text(format!("REC {}", fmt_mmss(extras.recording_secs)))
                    .font(BOLD_FONT)
                    .size(11.2)
                    .color(white),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(
                mix_col(coral, white, 0.14),
                coral,
                10,
                2.4,
            ),
            Some(map_msg(ViewAction::RunCommand("record"))),
        );
        left_zone = left_zone.push(rec_pill);
    }
    if privacy.any_live() {
        let mut priv_icons = row![].spacing(4).align_y(Alignment::Center);
        if !privacy.mic_apps.is_empty() {
            priv_icons = priv_icons.push(ms_icon("\u{e029}", 15.5, dark));
        }
        if !privacy.audio_apps.is_empty() {
            priv_icons = priv_icons.push(ms_icon("\u{e1b8}", 15.5, dark));
        }
        if !privacy.screen_apps.is_empty() {
            priv_icons = priv_icons.push(ms_icon("\u{e0e2}", 15.5, dark));
        }
        let priv_pill = sekai_pill(
            priv_icons.into(),
            grad_ps(mix_col(coral, white, 0.28), coral, 9, 2.2),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Privacy))),
        );
        left_zone = left_zone.push(priv_pill);
    }

    // ---------------- CENTER: Status, Weather*, Workspaces, Clock*, Date* ----------------
    let wifi_cp = if extras.wifi_on { "\u{E63E}" } else { "\u{E648}" };
    let bt_cp = if extras.bt_on { "\u{E1A7}" } else { "\u{E1A9}" };
    let spk_cp = if extras.volume_muted || extras.volume_pct == 0 {
        "\u{E04F}"
    } else {
        "\u{E050}"
    };

    let mut status_icons = row![
        ms_icon(wifi_cp, 17.5, if extras.wifi_on { white } else { dim_white }),
        ms_icon(bt_cp, 17.5, if extras.bt_on { white } else { dim_white }),
        ms_icon(spk_cp, 17.5, if extras.volume_muted { rose } else { white }),
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    if *night_light_on {
        status_icons = status_icons.push(ms_icon("\u{EF44}", 16.0, amber));
    }
    if *caffeine_on {
        status_icons = status_icons.push(ms_icon("\u{E541}", 16.0, mint));
    }
    if modes.game_active {
        status_icons = status_icons.push(ms_icon("\u{EA0B}", 16.0, coral));
    } else if modes.cinema_active {
        status_icons = status_icons.push(ms_icon("\u{E02C}", 16.0, amber));
    }

    let status_pill = mouse_area(sekai_pill(
        status_icons.into(),
        chip_ps(dark, 10),
        Some(map_msg(ViewAction::OpenHub)),
    ))
    .on_right_press(map_msg(ViewAction::OpenHubNet))
    .on_middle_press(map_msg(ViewAction::ToggleSpeakerMute))
    .on_scroll(move |delta| {
        let y = match delta {
            mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
        };
        if y > 0.0 {
            map_msg(ViewAction::AdjustVolume(5))
        } else if y < 0.0 {
            map_msg(ViewAction::AdjustVolume(-5))
        } else {
            map_msg(ViewAction::Noop)
        }
    });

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

    let any_ws_focused = niri.workspaces.iter().any(|w| w.is_focused);
    let mut ws_row = row![].spacing(5).align_y(Alignment::Center);
    for (i, ws) in niri.workspaces.iter().enumerate() {
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        let active = if any_ws_focused {
            ws.is_focused
        } else {
            ws.is_active
        };
        let other_display_active = any_ws_focused && ws.is_active && !ws.is_focused;
        let win_count = niri
            .windows
            .iter()
            .filter(|w| w.workspace_id == Some(ws.id))
            .count();
        let occupied = win_count > 0;
        let urgent = !active
            && niri
                .windows
                .iter()
                .any(|w| w.workspace_id == Some(ws.id) && w.is_urgent);
        let fill = if urgent {
            coral
        } else if active {
            ws_colors[i % ws_colors.len()]
        } else if other_display_active {
            mix_col(ws_colors[i % ws_colors.len()], surface_var, 0.45)
        } else if occupied {
            mint
        } else {
            surface_var
        };
        let ws_btn: Element<'a, M> = if !is_capsule && !is_straight && !is_transparent {
            let coin_sz = if active || urgent { 42.0 } else { 36.0 };
            button(sekai_ws_token(WsTokenArgs {
                label,
                active,
                occupied,
                urgent,
                other_display: other_display_active,
                window_count: win_count,
                fill,
                size: coin_sz,
                c: c_bar,
            }))
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)))
            .into()
        } else {
            let (ws_w, ws_h) = if is_capsule {
                (if active { 42.0 } else { 26.0 }, 26.0)
            } else {
                (if active { 34.0 } else { 28.0 }, 28.0)
            };
            button(
                container(
                    text(label)
                        .font(BOLD_FONT)
                        .size(if is_capsule { 12.0 } else { 13.0 })
                        .color(if urgent {
                            if crate::sekai::bright_fill_needs_dark_numeral(fill) {
                                c_bar.number_fill
                            } else {
                                c_bar.ring_white
                            }
                        } else {
                            dark
                        })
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
                        color: Color::from_rgba(1.0, 1.0, 1.0, if active || urgent { 0.72 } else { 0.3 }),
                        width: 1.0,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .width(ws_w)
            .height(ws_h)
            .padding(2.2)
            .style(move |_, status| {
                let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov {
                        ring_hover
                    } else {
                        Color::TRANSPARENT
                    })),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, if active { 0.80 } else { 0.35 }),
                        width: 1.4,
                        radius: 999.0.into(),
                    },
                    shadow: Shadow {
                        color: if pill_sh_y > 0.0 {
                            shadow_col
                        } else {
                            Color::TRANSPARENT
                        },
                        offset: Vector::new(0.0, pill_sh_y),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }
            })
            .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)))
            .into()
        };
        let ws_wrapped = mouse_area(ws_btn)
            .on_right_press(map_msg(ViewAction::ToggleBarPopup(BarPopup::Workspaces)));
        ws_row = ws_row.push(ws_wrapped);
    }
    let ws_strip = mouse_area(ws_row).on_scroll(move |delta| {
        let y = match delta {
            mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
        };
        if y > 0.0 {
            map_msg(ViewAction::StepWorkspace(-1))
        } else if y < 0.0 {
            map_msg(ViewAction::StepWorkspace(1))
        } else {
            map_msg(ViewAction::Noop)
        }
    });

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

    let unread_n = notifications.items.iter().filter(|n| !n.read).count();
    let notif_active = *popup == BarPopup::Notifications;
    let notif_btn: Element<'a, M> = if unread_n > 0 && !notifications.dnd {
        button(
            row![
                ms_icon_box("\u{e7f4}", 16.5, amber, 18.0, 22.0),
                text(format!("{}", unread_n.min(99)))
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(amber),
            ]
            .spacing(1)
            .align_y(Alignment::Center),
        )
        .height(24)
        .padding([0, 4])
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if notif_active {
                Some(Background::Color(Color::from_rgba(mint.r, mint.g, mint.b, 0.30)))
            } else if hov {
                Some(Background::Color(tool_hover))
            } else {
                None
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
        .on_press(map_msg(ViewAction::ToggleBarPopup(BarPopup::Notifications)))
        .into()
    } else {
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
        )
    };

    let wall_btn = mouse_area(util_key(
        "\u{E1BC}",
        white,
        None,
        tool_hover,
        map_msg(ViewAction::OpenWallpaperStudio),
    ))
    .on_right_press(map_msg(ViewAction::RunCommand("wallpapers")));

    let hub_btn = mouse_area(util_key(
        "\u{E429}",
        mint,
        None,
        tool_hover,
        map_msg(ViewAction::OpenHub),
    ))
    .on_right_press(map_msg(ViewAction::OpenSettings));

    let utils_pill = sekai_pill(
        row![
            util_key("\u{F7D2}", white, None, tool_hover, map_msg(ViewAction::RunCommand("screenshot"))),
            util_key("\u{E3B8}", white, None, tool_hover, map_msg(ViewAction::RunCommand("picker"))),
            util_key(mic_cp, if extras.mic_muted { rose } else { white }, mic_lit, tool_hover, map_msg(ViewAction::ToggleMic)),
            util_key(profile_cp, if laptop.mode == "performance" { rose } else { mint }, profile_lit, tool_hover, map_msg(ViewAction::CyclePowerMode)),
            util_key(rec_cp, if extras.recording { coral } else { white }, rec_lit, tool_hover, map_msg(ViewAction::RunCommand("record"))),
            wall_btn,
            util_key("\u{E9B0}", white, None, tool_hover, map_msg(ViewAction::RunCommand("overview"))),
            notif_btn,
            util_key("\u{E5C3}", mint, None, tool_hover, map_msg(ViewAction::OpenLauncher)),
            hub_btn,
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
    let bat_pill = mouse_area(sekai_pill(
        row![
            ms_icon(battery_icon_cp(cap, ac), 18.5, bat_col),
            text(format!("{cap}%")).size(12.0).color(white),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if *popup == BarPopup::Battery { mix_col(dark, cyan, 0.25) } else { dark }, 10),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Battery))),
    ))
    .on_scroll(move |delta| {
        let y = match delta {
            mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
        };
        if y > 0.0 {
            map_msg(ViewAction::AdjustBrightness(5))
        } else if y < 0.0 {
            map_msg(ViewAction::AdjustBrightness(-5))
        } else {
            map_msg(ViewAction::Noop)
        }
    });

    let mut right_zone = row![].spacing(6).align_y(Alignment::Center);

    if privacy.discord_voice {
        let vc_muted = privacy.mic_muted;
        let vc_app = if privacy.discord_app.is_empty() {
            "Voice".to_string()
        } else {
            truncate_chars(&privacy.discord_app, 10)
        };
        let vc_pill = sekai_pill(
            row![
                ms_icon(
                    if vc_muted { "\u{e02b}" } else { "\u{e029}" },
                    15.5,
                    if vc_muted { white } else { dark },
                ),
                text(if vc_muted {
                    format!("Muted · {vc_app}")
                } else {
                    format!("Voice · {vc_app}")
                })
                .font(BOLD_FONT)
                .size(10.5)
                .color(if vc_muted { white } else { dark }),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            if vc_muted {
                grad_ps(mix_col(coral, white, 0.12), coral, 9, 2.2)
            } else {
                grad_ps(mix_col(mint, white, 0.25), mint, 9, 2.2)
            },
            Some(map_msg(ViewAction::ToggleMic)),
        );
        right_zone = right_zone.push(vc_pill);
    }

    if *bar_show_updates
        && (updates.total > 0 || updates.wibu_behind > 0 || updates.check_state == "checking")
    {
        let nudging = updates.total >= 25 || updates.wibu_behind > 0;
        let total_shown = updates.total + updates.wibu_behind;
        let upd_inner: Element<'a, M> = if total_shown > 0 {
            row![
                ms_icon("\u{e8d7}", 15.5, dark),
                text(format!("{total_shown}"))
                    .font(BOLD_FONT)
                    .size(11.0)
                    .color(dark),
            ]
            .spacing(3)
            .align_y(Alignment::Center)
            .into()
        } else {
            ms_icon("\u{e627}", 15.5, mint)
        };
        let upd_style = if total_shown > 0 {
            if nudging {
                grad_ps(mix_col(amber, white, 0.25), amber, 8, 2.2)
            } else {
                grad_ps(mint, cyan, 8, 2.2)
            }
        } else {
            chip_ps(dark, 8)
        };
        let upd_pill = mouse_area(sekai_pill(
            upd_inner,
            upd_style,
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Updates))),
        ))
        .on_right_press(map_msg(ViewAction::UpdatesRefresh));
        right_zone = right_zone.push(upd_pill);
    }

    if niri.keyboard_layouts.len() > 1 || (*bar_show_kb_layout && !niri.keyboard_layouts.is_empty()) {
        let cur_name = niri
            .keyboard_layouts
            .get(niri.current_layout_idx)
            .or_else(|| niri.keyboard_layouts.first())
            .map(String::as_str)
            .unwrap_or("US");
        let code = short_kb_layout_code(cur_name);
        let kb_pill = sekai_pill(
            row![
                ms_icon("\u{e312}", 14.5, mint),
                text(code).font(BOLD_FONT).size(10.5).color(white),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            chip_ps(dark, 8),
            Some(map_msg(ViewAction::SwitchKbLayout)),
        );
        right_zone = right_zone.push(kb_pill);
    }

    if !tray.items.is_empty() {
        let mut tray_row = row![].spacing(3).align_y(Alignment::Center);
        let mut unpinned_count = 0usize;
        let mut unpinned_attn = false;
        for it in &tray.items {
            if it.pinned {
                let ic: Element<'a, M> = match it
                    .icon_path
                    .as_deref()
                    .and_then(|p| tray_icons.get(p))
                {
                    Some(ActiveAppIcon::Png(h)) => iced::widget::image(h.clone())
                        .width(17)
                        .height(17)
                        .content_fit(ContentFit::Contain)
                        .into(),
                    Some(ActiveAppIcon::Svg(h)) => iced::widget::svg(h.clone())
                        .width(17)
                        .height(17)
                        .content_fit(ContentFit::Contain)
                        .into(),
                    _ => text(
                        it.title
                            .chars()
                            .next()
                            .unwrap_or('T')
                            .to_ascii_uppercase()
                            .to_string(),
                    )
                    .font(BOLD_FONT)
                    .size(11.0)
                    .color(mint)
                    .into(),
                };
                let left_msg = if it.item_is_menu
                    && let Some(mp) = &it.menu_path
                {
                    ViewAction::TrayOpenMenu {
                        service: it.service.clone(),
                        menu_path: mp.clone(),
                        title: it.title.clone(),
                    }
                } else {
                    ViewAction::TrayActivate {
                        service: it.service.clone(),
                        path: it.path.clone(),
                        secondary: false,
                    }
                };
                let btn = button(container(ic).width(22).height(22).center_x(22).center_y(22))
                    .padding(0)
                    .on_press(map_msg(left_msg))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: if hov {
                                Some(Background::Color(tool_hover))
                            } else {
                                None
                            },
                            border: Border {
                                radius: 6.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    });
                let wrapped: Element<'a, M> = if let Some(mp) = &it.menu_path {
                    mouse_area(btn)
                        .on_right_press(map_msg(ViewAction::TrayOpenMenu {
                            service: it.service.clone(),
                            menu_path: mp.clone(),
                            title: it.title.clone(),
                        }))
                        .into()
                } else {
                    btn.into()
                };
                tray_row = tray_row.push(wrapped);
            } else {
                unpinned_count += 1;
                if it.status.eq_ignore_ascii_case("NeedsAttention") {
                    unpinned_attn = true;
                }
            }
        }
        let drop_btn = button(
            row![
                ms_icon(
                    "\u{e5cf}",
                    16.0,
                    if unpinned_attn { coral } else { white },
                ),
                text(format!(
                    "{}",
                    if unpinned_count > 0 {
                        unpinned_count
                    } else {
                        tray.items.len()
                    }
                ))
                .font(BOLD_FONT)
                .size(10.0)
                .color(if unpinned_attn { coral } else { mint }),
            ]
            .spacing(1)
            .align_y(Alignment::Center),
        )
        .height(22)
        .padding([0, 4])
        .on_press(map_msg(ViewAction::ToggleBarPopup(BarPopup::Tray)))
        .style(move |_, st| {
            let hov = matches!(st, button::Status::Hovered);
            button::Style {
                background: if hov {
                    Some(Background::Color(tool_hover))
                } else {
                    None
                },
                border: Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
        tray_row = tray_row.push(drop_btn);
        let tray_pill = sekai_pill(
            tray_row.into(),
            chip_ps(
                if *popup == BarPopup::Tray {
                    mix_col(dark, cyan, 0.25)
                } else {
                    dark
                },
                6,
            ),
            None,
        );
        right_zone = right_zone.push(tray_pill);
    }

    right_zone = right_zone
        .push(res_pill)
        .push(utils_pill)
        .push(bat_pill);

    let bar_content = row![
        container(left_zone)
            .width(Length::FillPortion(3))
            .align_x(Alignment::Start),
        row![status_pill, weather_pill, ws_strip, clock_pill, date_pill]
            .spacing(6)
            .align_y(Alignment::Center),
        container(right_zone)
            .width(Length::FillPortion(3))
            .align_x(Alignment::End),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let bar_row: Element<'a, M> = if is_capsule {
        let cap_inner = container(bar_content)
            .width(Length::Fill)
            .height(42)
            .padding([0, 10])
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(bar_surface)),
                border: Border {
                    color: white,
                    width: 2.0,
                    radius: 21.0.into(),
                },
                ..Default::default()
            });
        let cap_outer = container(cap_inner)
            .width(Length::Fill)
            .padding(2.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(dark)),
                border: Border {
                    color: dark,
                    width: 1.8,
                    radius: 23.0.into(),
                },
                shadow: Shadow {
                    color: shadow_col,
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });
        container(cap_outer)
            .height(56)
            .padding(iced::Padding {
                top: 4.0,
                right: 16.0,
                bottom: 4.0,
                left: 16.0,
            })
            .width(Length::Fill)
            .into()
    } else if is_straight {
        container(
            container(bar_content)
                .width(Length::Fill)
                .height(46)
                .padding([0, 16])
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(bar_surface)),
                    border: Border {
                        color: Color::from_rgba(accent_hi.r, accent_hi.g, accent_hi.b, 0.55),
                        width: 1.4,
                        radius: 0.0.into(),
                    },
                    shadow: Shadow {
                        color: shadow_col,
                        offset: Vector::new(0.0, 3.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }),
        )
        .height(56)
        .width(Length::Fill)
        .into()
    } else {
        container(bar_content)
            .height(56)
            .padding([3, 16])
            .width(Length::Fill)
            .into()
    };

    if let Some(pop) = build_bar_popup(&args, map_msg) {
        let dy = *popup_y;
        let dim_a = 0.12 * popup_progress.clamp(0.0, 1.0);
        let dismiss_bg = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                    ..Default::default()
                }
            }),
        )
        .on_press(map_msg(ViewAction::CloseBarPopup))
        .on_right_press(map_msg(ViewAction::CloseBarPopup));

        let anim_pop: Element<'a, M> = float(
            container(pop).padding(iced::Padding {
                top: 6.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            }),
        )
        .translate(move |_, _| Vector::new(0.0, dy))
        .into();

        // Clip popup layer cleanly beneath bar_row so sliding in/out tucks smoothly behind the Top Bar.
        let popup_stage = container(stack![dismiss_bg, anim_pop])
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true);

        column![bar_row, popup_stage]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        bar_row
    }
}

/// Renders ONLY the animated Top Bar popup + click-outside scrim on its own dedicated
/// on-demand `Layer::Overlay` surface so `bar_id` NEVER resizes or rebuilds its swapchain.
pub fn view_bar_popup<'a, M>(args: BarViewArgs<'a>, map_msg: fn(ViewAction) -> M) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let Some(pop) = build_bar_popup(&args, map_msg) else {
        return Space::new().into();
    };
    let dy = args.popup_y;
    let dim_a = 0.12 * args.popup_progress.clamp(0.0, 1.0);
    let dismiss_bg = mouse_area(
        container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
            container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                ..Default::default()
            }
        }),
    )
    .on_press(map_msg(ViewAction::CloseBarPopup))
    .on_right_press(map_msg(ViewAction::CloseBarPopup));

    let anim_pop: Element<'a, M> = float(
        container(pop).padding(iced::Padding {
            top: 6.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        }),
    )
    .translate(move |_, _| Vector::new(0.0, dy))
    .into();

    container(stack![dismiss_bg, anim_pop])
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into()
}

fn short_kb_layout_code(name: &str) -> String {
    let low = name.to_ascii_lowercase();
    if low.contains("(us)") || low == "us" || low.starts_with("english (us") {
        return "US".into();
    }
    if low.contains("(uk)") || low.contains("british") {
        return "UK".into();
    }
    if low.contains("japan") || low == "jp" {
        return "JP".into();
    }
    if low.contains("indones") || low == "id" {
        return "ID".into();
    }
    if low.contains("german") || low == "de" {
        return "DE".into();
    }
    if low.contains("french") || low == "fr" {
        return "FR".into();
    }
    if low.contains("korean") || low == "kr" {
        return "KR".into();
    }
    if low.contains("russian") || low == "ru" {
        return "RU".into();
    }
    let letters: String = name
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .take(2)
        .collect();
    if letters.is_empty() {
        "KB".into()
    } else {
        letters.to_ascii_uppercase()
    }
}
