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
    Space, button, container, float, mouse_area, row, rule, scrollable, stack, text,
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
    SetRapl(u8, u8),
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

fn build_bar_popup<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
    let c = SekaiPalette::from_theme(args.palette);
    match args.popup_visible {
        BarPopup::None => None,
        BarPopup::Media => popups_media::popup_media(args, c, map_msg),
        BarPopup::Calendar => popups_info::popup_calendar(args, c, map_msg),
        BarPopup::Weather => popups_info::popup_weather(args, c, map_msg),
        BarPopup::Resources => popups_system::popup_resources(args, c, map_msg),
        BarPopup::Battery => popups_system::popup_battery(args, c, map_msg),
        BarPopup::Notifications => popups_info::popup_notifications(args, c, map_msg),
        BarPopup::Workspaces => popups_info::popup_workspaces(args, c, map_msg),
        BarPopup::Tray => popups_system::popup_tray(args, c, map_msg),
        BarPopup::Privacy => popups_system::popup_privacy(args, c, map_msg),
        BarPopup::Updates => popups_system::popup_updates(args, c, map_msg),
    }
}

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

mod bar;
mod osd;
mod popups_info;
mod popups_media;
mod popups_system;
pub use bar::view_bar;
pub use osd::{OsdState, view_osd};
