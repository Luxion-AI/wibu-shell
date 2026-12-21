//! Wibu Pad — Sculpted ASUS ROG Ally Handheld Audiophile EQ Console (`wibu-ctl ui eqpad` / `Mod+Alt+Q`).
//!
//! Authentic industrial handheld hardware chassis inspired by ASUS ROG Ally / ROG Ally X:
//! - Sculpted curved palm grips, protruding curved LB/RB shoulder bumpers, top exhaust vents
//! - Adaptive hardware colorway: ROG Ally X Obsidian Matte (Dark/Darker) & ROG Ally Moonlight White (Light)
//! - Asymmetric Xbox/Ally ergonomics:
//!   - Left wing: Upper RGB-ringed interactive Left Analog Thumbstick, slanted View (Auto-EQ) & Command Center (Shazam)
//!     bezel keys, lower floating 8-way circular concave D-Pad, diagonal speaker grille
//!   - Center: Jet-black 7" 16:9 tempered-glass display bezel + Armoury Crate SE OLED deck (Live 2048-pt PipeWire FFT
//!     + 10-band draggable EQ curve, OR switchable Preset Cartridge Library + Auto-EQ device binding)
//!   - Right wing: Upper glossy 3D domed circular ABXY curve cluster, slanted Menu (EasyEffects) & Armoury Crate SE
//!     (Screen Tab) bezel keys, lower RGB-ringed interactive Right Analog Thumbstick, diagonal speaker grille

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::eq_widget::{EqCurvePreset, eq_graph_widget_sized, preamp_slider};
use crate::sekai::{BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col};
use crate::spectrum::NUM_BARS;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::widget::{Space, button, column, container, float, mouse_area, row, scrollable, stack, text};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Length, Padding, Point, Rectangle, Size,
    Vector,
};
use std::f32::consts::PI;
use std::time::Instant;
use wibu_proto::{AudioSnapshot, EqBand, ThemePalette};

const OPEN_SECS: f32 = 0.28;
const CLOSE_SECS: f32 = 0.20;

/// Exact ROG Ally hardware canvas dimensions (~2.5:1 sculpted handheld silhouette).
pub const ALLY_W: f32 = 1088.0;
pub const ALLY_H: f32 = 468.0;

// Center 7" 16:9 Tempered-Glass Bezel & Active OLED Viewport
const BEZEL_X: f32 = 242.0;
const BEZEL_Y: f32 = 58.0;
const BEZEL_W: f32 = 604.0;
const BEZEL_H: f32 = 348.0;

const SCREEN_X: f32 = 256.0;
const SCREEN_Y: f32 = 70.0;
const SCREEN_W: f32 = 576.0;
const SCREEN_H: f32 = 304.0;

// Symmetric Wing Control Centers (CX = 544.0)
const L_STICK_C: Point = Point::new(116.0, 156.0);
const R_STICK_C: Point = Point::new(926.0, 294.0);
const DPAD_C: Point = Point::new(162.0, 294.0);
const ABXY_C: Point = Point::new(972.0, 156.0);

const STICK_WELL_R: f32 = 46.0;
const STICK_RGB_R: f32 = 41.0;
const STICK_CAP_R: f32 = 26.5;
const DPAD_WELL_R: f32 = 47.0;
const DPAD_DISC_R: f32 = 42.0;
const ABXY_ARM: f32 = 37.0;
const ABXY_BTN_R: f32 = 18.5;

// Protruding Shoulder Bumpers & Flank Bezel Keys
const LB_RECT: Rectangle = Rectangle {
    x: 56.0,
    y: 18.0,
    width: 152.0,
    height: 36.0,
};
const RB_RECT: Rectangle = Rectangle {
    x: 880.0,
    y: 18.0,
    width: 152.0,
    height: 36.0,
};
const VIEW_BTN_RECT: Rectangle = Rectangle {
    x: 200.0,
    y: 118.0,
    width: 28.0,
    height: 32.0,
};
const CMD_BTN_RECT: Rectangle = Rectangle {
    x: 200.0,
    y: 166.0,
    width: 28.0,
    height: 32.0,
};
const MENU_BTN_RECT: Rectangle = Rectangle {
    x: 860.0,
    y: 118.0,
    width: 28.0,
    height: 32.0,
};
const ARMOURY_BTN_RECT: Rectangle = Rectangle {
    x: 860.0,
    y: 166.0,
    width: 28.0,
    height: 32.0,
};

pub const BAND_LABELS: [&str; 10] = [
    "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenTab {
    EqDeck,
    PresetLibrary,
}

#[derive(Debug, Clone)]
pub enum EqPadMsg {
    Noop,
    Close,
    SelectBand(usize),
    StepBand(i8),
    NudgeSelectedGain(f32),
    ResetSelectedBand,
    SetBand(usize, f32, bool),
    SetPreamp(f32, bool),
    NudgePreamp(f32),
    ToggleBypass,
    ApplyCurve(EqCurvePreset),
    CyclePreset(i8),
    LoadPreset(String),
    ToggleAutoEq,
    BindAutoEq,
    ToggleScreenTab,
    SetScreenTab(ScreenTab),
    RecognizeSong,
    OpenEasyEffects,
}

pub struct EqPadState {
    pub selected_band: usize,
    pub screen_tab: ScreenTab,
    pub gamepad_connected: bool,
    /// Animated normalized stick tilt impulses (decays smoothly to 0 at 144Hz).
    pub left_stick_tilt: (f32, f32),
    pub right_stick_tilt: (f32, f32),
    last_step: Option<Instant>,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for EqPadState {
    fn default() -> Self {
        Self::new()
    }
}

impl EqPadState {
    pub fn new() -> Self {
        Self {
            selected_band: 2,
            screen_tab: ScreenTab::EqDeck,
            gamepad_connected: false,
            left_stick_tilt: (0.0, 0.0),
            right_stick_tilt: (0.0, 0.0),
            last_step: None,
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn start_open(&mut self) {
        self.close_started = None;
        self.open_started = Some(Instant::now());
        self.last_step = None;
        self.progress = 0.0;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.open_started.is_some() && self.close_started.is_none() {
            self.open_started = Some(now);
            self.progress = 0.0;
        }
    }

    pub fn start_close(&mut self) -> bool {
        if self.close_started.is_some() {
            return false;
        }
        self.open_started = None;
        self.close_started = Some(Instant::now());
        true
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn kick_left_stick(&mut self, dx: f32, dy: f32) {
        self.left_stick_tilt = (dx.clamp(-1.0, 1.0), dy.clamp(-1.0, 1.0));
        self.last_step = Some(Instant::now());
    }

    pub fn kick_right_stick(&mut self, dx: f32, dy: f32) {
        self.right_stick_tilt = (dx.clamp(-1.0, 1.0), dy.clamp(-1.0, 1.0));
        self.last_step = Some(Instant::now());
    }

    pub fn toggle_screen_tab(&mut self) {
        self.screen_tab = match self.screen_tab {
            ScreenTab::EqDeck => ScreenTab::PresetLibrary,
            ScreenTab::PresetLibrary => ScreenTab::EqDeck,
        };
    }

    fn has_stick_motion(&self) -> bool {
        self.left_stick_tilt.0.abs() > 0.015
            || self.left_stick_tilt.1.abs() > 0.015
            || self.right_stick_tilt.0.abs() > 0.015
            || self.right_stick_tilt.1.abs() > 0.015
    }

    pub fn has_active_anim(&self) -> bool {
        self.open_started.is_some() || self.close_started.is_some() || self.has_stick_motion()
    }

    pub fn step_anim(&mut self, now: Instant) -> bool {
        let dt = self
            .last_step
            .map(|p| now.saturating_duration_since(p).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(1.0 / 144.0);
        self.last_step = Some(now);

        // Exponential spring return for analog stick impulses
        let decay = (-13.0 * dt).exp();
        self.left_stick_tilt.0 *= decay;
        self.left_stick_tilt.1 *= decay;
        self.right_stick_tilt.0 *= decay;
        self.right_stick_tilt.1 *= decay;
        if self.left_stick_tilt.0.abs() < 0.012 {
            self.left_stick_tilt.0 = 0.0;
        }
        if self.left_stick_tilt.1.abs() < 0.012 {
            self.left_stick_tilt.1 = 0.0;
        }
        if self.right_stick_tilt.0.abs() < 0.012 {
            self.right_stick_tilt.0 = 0.0;
        }
        if self.right_stick_tilt.1.abs() < 0.012 {
            self.right_stick_tilt.1 = 0.0;
        }

        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            self.progress = ease_out_back(t, 0.72).clamp(0.0, 1.05);
            if t >= 1.0 {
                self.open_started = None;
                self.progress = 1.0;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            self.progress = (1.0 - ease_in_cubic(t)).clamp(0.0, 1.0);
            if t >= 1.0 {
                self.close_started = None;
                self.progress = 0.0;
                return true;
            }
        }
        false
    }

    pub fn step_band(&mut self, delta: i8) {
        let next = (self.selected_band as i16 + i16::from(delta)).rem_euclid(10) as usize;
        self.selected_band = next;
        self.kick_left_stick(if delta > 0 { 0.85 } else { -0.85 }, 0.0);
    }

    pub fn view<'a>(
        &'a self,
        palette: &ThemePalette,
        audio: &'a AudioSnapshot,
        bars: &'a [f32; NUM_BARS],
        peaks: &'a [f32; NUM_BARS],
        shazam_busy: bool,
    ) -> Element<'a, EqPadMsg> {
        let c = SekaiPalette::from_theme(palette);
        let oled_c = oled_dark_palette(palette);
        let ee = &audio.easyeffects;
        let dsp_active = ee.running && !ee.bypassed;
        let prog = self.progress.clamp(0.0, 1.05);
        let dim_a = 0.22 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 52.0;

        let bands: Vec<EqBand> = if ee.bands.len() >= 10 {
            ee.bands.clone()
        } else {
            [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]
                .into_iter()
                .map(|freq| EqBand {
                    freq,
                    gain: 0.0,
                    q: 1.414,
                })
                .collect()
        };
        let sel_idx = self.selected_band.min(bands.len().saturating_sub(1));
        let sel_gain = bands[sel_idx].gain;

        let active_curve = [
            EqCurvePreset::Flat,
            EqCurvePreset::BassBoost,
            EqCurvePreset::Vocal,
            EqCurvePreset::VShape,
        ]
        .into_iter()
        .find(|crv| crv.matches_bands(&ee.bands, ee.input_gain));

        // Layer 0: Sculpted ASUS ROG Ally Hardware Chassis + Interactive Physical Controls
        let hardware_canvas: Element<'a, EqPadMsg> = Canvas::new(RogAllyHardwareProgram {
            is_dark_shell: palette.is_dark,
            c,
            oled_c,
            dsp_active,
            auto_eq_on: audio.auto_eq.enabled,
            shazam_busy,
            gamepad_connected: self.gamepad_connected,
            screen_tab: self.screen_tab,
            active_curve,
            left_stick_tilt: self.left_stick_tilt,
            right_stick_tilt: self.right_stick_tilt,
        })
        .width(Length::Fixed(ALLY_W))
        .height(Length::Fixed(ALLY_H))
        .into();

        // Layer 1: Center 7" 16:9 Armoury Crate SE OLED Screen Overlay (exact viewport rect)
        let oled_content = build_oled_screen(
            oled_c,
            audio,
            &bands,
            sel_idx,
            sel_gain,
            dsp_active,
            self.screen_tab,
            bars,
            peaks,
        );

        let oled_layer = container(
            mouse_area(
                container(oled_content)
                    .width(Length::Fixed(SCREEN_W))
                    .height(Length::Fixed(SCREEN_H))
                    .padding([8, 10])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::from_rgb8(9, 13, 18))),
                        border: Border {
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.09),
                            width: 1.0,
                            radius: 6.0.into(),
                        },
                        ..Default::default()
                    }),
            )
            .on_press(EqPadMsg::Noop),
        )
        .width(Length::Fixed(ALLY_W))
        .height(Length::Fixed(ALLY_H))
        .padding(Padding {
            top: SCREEN_Y,
            left: SCREEN_X,
            right: 0.0,
            bottom: 0.0,
        });

        let handheld_stack = stack![hardware_canvas, oled_layer]
            .width(Length::Fixed(ALLY_W))
            .height(Length::Fixed(ALLY_H));

        let dismiss_bg = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                    ..Default::default()
                }
            }),
        )
        .on_press(EqPadMsg::Close)
        .on_right_press(EqPadMsg::Close);

        let fg = float(
            container(handheld_stack)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding(Padding::from(12)),
        )
        .translate(move |_, _| Vector::new(0.0, y_off));

        stack![dismiss_bg, fg]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// Builds a guaranteed dark high-contrast OLED palette derived from the user's wallpaper/unit theme
/// so the 7" gaming screen always looks crisp even on the Moonlight White (Light mode) ROG Ally body.
fn oled_dark_palette(palette: &ThemePalette) -> SekaiPalette {
    if palette.is_dark {
        SekaiPalette::from_theme(palette)
    } else {
        let mut dark = palette.clone();
        dark.is_dark = true;
        dark.theme_mode = "dark".to_string();
        dark.fg = "#eef4f8".to_string();
        dark.muted = "#9eb2c2".to_string();
        dark.muted_hi = "#c8d6e2".to_string();
        let mut oc = SekaiPalette::from_theme(&dark);
        oc.ink = Color::from_rgb8(236, 244, 250);
        oc.ink_sub = Color::from_rgb8(172, 188, 204);
        oc
    }
}

// ---------------------------------------------------------------------------
// Center 7" OLED Screen (Armoury Crate SE Audio Edition)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn build_oled_screen<'a>(
    oc: SekaiPalette,
    audio: &'a AudioSnapshot,
    bands: &[EqBand],
    sel_idx: usize,
    sel_gain: f32,
    dsp_active: bool,
    screen_tab: ScreenTab,
    bars: &'a [f32; NUM_BARS],
    peaks: &'a [f32; NUM_BARS],
) -> Element<'a, EqPadMsg> {
    let ee = &audio.easyeffects;
    let preset_name = if ee.active_preset.is_empty() {
        "Wibu Live EQ"
    } else {
        ee.active_preset.as_str()
    };
    let khz = (ee.sample_rate.max(44100) as f32) / 1000.0;
    let fmt = match ee.sample_format.as_str() {
        "" | "32f" | "F32LE" => "32-bit",
        "16" | "S16LE" => "16-bit",
        "24" | "S24LE" => "24-bit",
        other => other,
    };

    // OLED Top Status Bar
    let status_dot = container(Space::new().width(7.0).height(7.0)).style(move |_| {
        container::Style {
            background: Some(Background::Color(if dsp_active { oc.green } else { oc.coral })),
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    });

    let preset_pill = button(
        row![
            status_dot,
            text(truncate_s(preset_name, 22))
                .font(BOLD_FONT)
                .size(10.5)
                .color(Color::from_rgb8(240, 246, 250)),
            text(if dsp_active { "DSP" } else { "BYPASS" })
                .font(BOLD_FONT)
                .size(8.6)
                .color(if dsp_active { oc.green } else { oc.coral }),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([3, 8])
    .on_press(EqPadMsg::ToggleBypass)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if hov {
                Color::from_rgb8(26, 36, 46)
            } else {
                Color::from_rgb8(17, 24, 32)
            })),
            border: Border {
                color: Color {
                    a: if hov { 0.55 } else { 0.24 },
                    ..oc.accent_mint
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    });

    let tab_btn = |lbl: &'static str, tab: ScreenTab| {
        let active = screen_tab == tab;
        button(
            text(lbl)
                .font(BOLD_FONT)
                .size(9.0)
                .color(if active {
                    oc.on_accent
                } else {
                    Color::from_rgb8(178, 194, 206)
                }),
        )
        .padding([3, 9])
        .on_press(EqPadMsg::SetScreenTab(tab))
        .style(move |_, st| {
            let hov = matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if active {
                    oc.accent_mint
                } else if hov {
                    Color::from_rgb8(28, 38, 48)
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    radius: 5.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
    };

    let tab_switch = container(
        row![
            tab_btn("EQ", ScreenTab::EqDeck),
            tab_btn("PRESETS", ScreenTab::PresetLibrary),
        ]
        .spacing(2),
    )
    .padding(2)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color::from_rgb8(16, 22, 30))),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    });

    let rate_lbl = text(format!("{khz:.1}kHz · {fmt}"))
        .font(MED_FONT)
        .size(9.5)
        .color(Color::from_rgb8(152, 174, 188));

    let close_x = button(
        container(
            text("\u{e5cd}")
                .font(MS_FONT)
                .size(14.0)
                .color(Color::from_rgb8(205, 218, 228)),
        )
        .width(22.0)
        .height(22.0)
        .center_x(22.0)
        .center_y(22.0),
    )
    .padding(0)
    .on_press(EqPadMsg::Close)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if hov {
                Color::from_rgba(0.95, 0.35, 0.45, 0.32)
            } else {
                Color::from_rgb8(20, 27, 36)
            })),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    });

    let top_hud = row![
        preset_pill,
        Space::new().width(Length::Fill),
        rate_lbl,
        tab_switch,
        close_x,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let body: Element<'a, EqPadMsg> = match screen_tab {
        ScreenTab::EqDeck => {
            // Hero 2048-pt PipeWire FFT + Draggable 10-Band EQ Curve
            let graph = eq_graph_widget_sized(
                bands.to_vec(),
                !dsp_active,
                *bars,
                *peaks,
                oc,
                168.0,
                EqPadMsg::SetBand,
            );

            // 10-Band Tactile Selector Strip
            let mut band_strip = row![].spacing(3).width(Length::Fill);
            for (i, lbl) in BAND_LABELS.iter().enumerate() {
                let active = i == sel_idx;
                let g = bands.get(i).map(|b| b.gain).unwrap_or(0.0);
                band_strip = band_strip.push(
                    button(
                        container(
                            text(*lbl)
                                .font(BOLD_FONT)
                                .size(8.8)
                                .color(if active {
                                    oc.on_accent
                                } else if g.abs() >= 0.4 {
                                    oc.accent_mint
                                } else {
                                    Color::from_rgb8(178, 194, 206)
                                }),
                        )
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([4, 2])
                    .on_press(EqPadMsg::SelectBand(i))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(Background::Color(if active {
                                oc.accent_mint
                            } else if hov {
                                Color::from_rgb8(28, 38, 48)
                            } else {
                                Color::from_rgb8(16, 23, 31)
                            })),
                            border: Border {
                                color: if active {
                                    Color::from_rgba(1.0, 1.0, 1.0, 0.72)
                                } else {
                                    Color::from_rgba(1.0, 1.0, 1.0, 0.08)
                                },
                                width: 1.0,
                                radius: 5.0.into(),
                            },
                            ..Default::default()
                        }
                    }),
                );
            }

            // Bottom Selected Band Telemetry + Smooth Preamp Fader
            let sel_badge = button(
                row![
                    text(format!("{}Hz", BAND_LABELS[sel_idx]))
                        .font(BOLD_FONT)
                        .size(9.4)
                        .color(Color::from_rgb8(174, 194, 208)),
                    text(format!("{sel_gain:+.1}dB"))
                        .font(BOLD_FONT)
                        .size(10.4)
                        .color(if sel_gain > 0.05 {
                            oc.accent_mint
                        } else if sel_gain < -0.05 {
                            oc.pink
                        } else {
                            Color::from_rgb8(232, 240, 246)
                        }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([4, 8])
            .on_press(EqPadMsg::ResetSelectedBand)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if hov {
                        Color::from_rgb8(26, 36, 46)
                    } else {
                        Color::from_rgb8(16, 23, 31)
                    })),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }
            });

            let preamp_bar = row![
                sel_badge,
                text("PREAMP")
                    .font(BOLD_FONT)
                    .size(8.8)
                    .color(Color::from_rgb8(142, 162, 176)),
                preamp_slider(ee.input_gain, oc, EqPadMsg::SetPreamp),
                text(format!("{:+.1} dB", ee.input_gain))
                    .font(BOLD_FONT)
                    .size(9.8)
                    .color(Color::from_rgb8(232, 242, 248))
                    .width(48.0)
                    .align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            column![graph, band_strip, preamp_bar].spacing(7).into()
        }
        ScreenTab::PresetLibrary => {
            let sink_lbl = audio
                .sinks
                .iter()
                .find(|s| s.is_default)
                .map(|s| {
                    if s.description.is_empty() {
                        s.name.as_str()
                    } else {
                        s.description.as_str()
                    }
                })
                .unwrap_or("Default Output");
            let aeq_on = audio.auto_eq.enabled;

            let aeq_toggle = button(
                text(if aeq_on { "Auto-EQ ON" } else { "Auto-EQ OFF" })
                    .font(BOLD_FONT)
                    .size(9.2)
                    .color(if aeq_on {
                        oc.on_accent
                    } else {
                        Color::from_rgb8(194, 210, 222)
                    }),
            )
            .padding([4, 9])
            .on_press(EqPadMsg::ToggleAutoEq)
            .style(move |_, _| button::Style {
                background: Some(Background::Color(if aeq_on {
                    oc.green
                } else {
                    Color::from_rgb8(22, 30, 40)
                })),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            });

            let bind_btn = button(
                text("Bind Device")
                    .font(BOLD_FONT)
                    .size(9.2)
                    .color(Color::from_rgb8(226, 238, 246)),
            )
            .padding([4, 9])
            .on_press(EqPadMsg::BindAutoEq)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if hov {
                        mix_col(Color::from_rgb8(22, 30, 40), oc.accent_mint, 0.25)
                    } else {
                        Color::from_rgb8(22, 30, 40)
                    })),
                    border: Border {
                        color: Color {
                            a: 0.35,
                            ..oc.accent_mint
                        },
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }
            });

            let device_bar = container(
                row![
                    text("\u{e310}")
                        .font(MS_FONT)
                        .size(14.0)
                        .color(oc.accent_mint),
                    text(truncate_s(sink_lbl, 28))
                        .font(MED_FONT)
                        .size(10.0)
                        .color(Color::from_rgb8(218, 230, 238)),
                    Space::new().width(Length::Fill),
                    aeq_toggle,
                    bind_btn,
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 8])
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(15, 22, 30))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
                    width: 1.0,
                    radius: 7.0.into(),
                },
                ..Default::default()
            });

            // 2-Column Scrollable EasyEffects Preset Cartridge Grid
            let mut grid_col = column![].spacing(6).width(Length::Fill);
            if ee.presets.is_empty() {
                grid_col = grid_col.push(
                    container(
                        text("No EasyEffects presets found. Use ABXY (Flat / Bass+ / Vocal / V-Pop) or open EasyEffects via the Menu button.")
                            .font(MED_FONT)
                            .size(10.5)
                            .color(Color::from_rgb8(162, 180, 194)),
                    )
                    .padding([24, 16])
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                );
            } else {
                for pair in ee.presets.chunks(2) {
                    let mut r = row![].spacing(6).width(Length::Fill);
                    for name in pair {
                        let is_act = name == &ee.active_preset;
                        let target = name.clone();
                        r = r.push(
                            button(
                                row![
                                    text(if is_act { "\u{e86c}" } else { "\u{e405}" })
                                        .font(MS_FONT)
                                        .size(14.0)
                                        .color(if is_act {
                                            oc.on_accent
                                        } else {
                                            oc.accent_mint
                                        }),
                                    text(truncate_s(name, 26))
                                        .font(if is_act { BOLD_FONT } else { MED_FONT })
                                        .size(10.2)
                                        .color(if is_act {
                                            oc.on_accent
                                        } else {
                                            Color::from_rgb8(226, 236, 244)
                                        }),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([8, 10])
                            .on_press(EqPadMsg::LoadPreset(target))
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered);
                                button::Style {
                                    background: Some(Background::Color(if is_act {
                                        oc.accent_mint
                                    } else if hov {
                                        Color::from_rgb8(26, 36, 48)
                                    } else {
                                        Color::from_rgb8(16, 23, 31)
                                    })),
                                    border: Border {
                                        color: if is_act {
                                            Color::from_rgba(1.0, 1.0, 1.0, 0.72)
                                        } else if hov {
                                            Color {
                                                a: 0.48,
                                                ..oc.accent_mint
                                            }
                                        } else {
                                            Color::from_rgba(1.0, 1.0, 1.0, 0.09)
                                        },
                                        width: 1.0,
                                        radius: 7.0.into(),
                                    },
                                    ..Default::default()
                                }
                            }),
                        );
                    }
                    if pair.len() == 1 {
                        r = r.push(Space::new().width(Length::Fill));
                    }
                    grid_col = grid_col.push(r);
                }
            }

            let list_scroll = scrollable(grid_col).height(Length::Fixed(198.0));

            column![device_bar, list_scroll].spacing(8).into()
        }
    };

    column![top_hud, body].spacing(7).into()
}

// ---------------------------------------------------------------------------
// ASUS ROG Ally Hardware Chassis & Interactive Physical Controls Canvas
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HardwareControl {
    Lb,
    Rb,
    LeftStick,
    RightStick,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    DpadCenter,
    BtnY,
    BtnX,
    BtnB,
    BtnA,
    ViewBtn,
    CommandCenter,
    MenuBtn,
    ArmouryCrate,
}

impl HardwareControl {
    fn hint_label(self) -> &'static str {
        match self {
            Self::Lb => "LB  ·  Toggle DSP Bypass",
            Self::Rb => "RB  ·  Next Preset  (Right-Click: Prev)",
            Self::LeftStick => "L-STICK  ·  Drag ←/→ Band · ↑/↓ Gain  (Right-Click: 0dB)",
            Self::RightStick => "R-STICK  ·  Drag ↑/↓ Preamp · ←/→ Preset  (Right-Click: 0dB)",
            Self::DpadUp => "D-PAD ↑  ·  Selected Band +1.0 dB",
            Self::DpadDown => "D-PAD ↓  ·  Selected Band -1.0 dB",
            Self::DpadLeft => "D-PAD ←  ·  Previous EQ Band",
            Self::DpadRight => "D-PAD →  ·  Next EQ Band",
            Self::DpadCenter => "D-PAD ●  ·  Reset Selected Band to 0.0 dB",
            Self::BtnY => "Y  ·  Flat Reference Curve",
            Self::BtnX => "X  ·  Bass Boost Curve",
            Self::BtnB => "B  ·  Vocal Clarity Curve",
            Self::BtnA => "A  ·  V-Shape Pop Curve",
            Self::ViewBtn => "VIEW  ·  Toggle Device Auto-EQ",
            Self::CommandCenter => "COMMAND CENTER  ·  Shazam Recognize Song",
            Self::MenuBtn => "MENU  ·  Open EasyEffects Studio",
            Self::ArmouryCrate => "ARMOURY CRATE  ·  Switch EQ Deck / Preset Library",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragStick {
    Left,
    Right,
}

#[derive(Default)]
struct RogAllyCanvasState {
    hovered: Option<HardwareControl>,
    pressed: Option<HardwareControl>,
    dragging_stick: Option<DragStick>,
    stick_drag_vec: (f32, f32),
    last_step_bucket: (i32, i32),
}

struct RogAllyHardwareProgram {
    is_dark_shell: bool,
    c: SekaiPalette,
    oled_c: SekaiPalette,
    dsp_active: bool,
    auto_eq_on: bool,
    shazam_busy: bool,
    gamepad_connected: bool,
    screen_tab: ScreenTab,
    active_curve: Option<EqCurvePreset>,
    left_stick_tilt: (f32, f32),
    right_stick_tilt: (f32, f32),
}

impl RogAllyHardwareProgram {
    fn hit_test(p: Point) -> Option<HardwareControl> {
        // Protruding LB / RB shoulder bumpers
        if LB_RECT.contains(p) {
            return Some(HardwareControl::Lb);
        }
        if RB_RECT.contains(p) {
            return Some(HardwareControl::Rb);
        }
        // Left & Right Analog Thumbsticks
        if dist(p, L_STICK_C) <= STICK_WELL_R {
            return Some(HardwareControl::LeftStick);
        }
        if dist(p, R_STICK_C) <= STICK_WELL_R {
            return Some(HardwareControl::RightStick);
        }
        // Floating 8-Way Circular Disc D-Pad
        let dd = dist(p, DPAD_C);
        if dd <= DPAD_WELL_R {
            if dd <= 14.5 {
                return Some(HardwareControl::DpadCenter);
            }
            let dx = p.x - DPAD_C.x;
            let dy = p.y - DPAD_C.y;
            if dx.abs() > dy.abs() {
                return Some(if dx < 0.0 {
                    HardwareControl::DpadLeft
                } else {
                    HardwareControl::DpadRight
                });
            }
            return Some(if dy < 0.0 {
                HardwareControl::DpadUp
            } else {
                HardwareControl::DpadDown
            });
        }
        // Glossy Circular ABXY Diamond Cluster
        if dist(p, Point::new(ABXY_C.x, ABXY_C.y - ABXY_ARM)) <= ABXY_BTN_R + 3.0 {
            return Some(HardwareControl::BtnY);
        }
        if dist(p, Point::new(ABXY_C.x - ABXY_ARM, ABXY_C.y)) <= ABXY_BTN_R + 3.0 {
            return Some(HardwareControl::BtnX);
        }
        if dist(p, Point::new(ABXY_C.x + ABXY_ARM, ABXY_C.y)) <= ABXY_BTN_R + 3.0 {
            return Some(HardwareControl::BtnB);
        }
        if dist(p, Point::new(ABXY_C.x, ABXY_C.y + ABXY_ARM)) <= ABXY_BTN_R + 3.0 {
            return Some(HardwareControl::BtnA);
        }
        // Slanted Bezel Hardware Keys
        if VIEW_BTN_RECT.contains(p) {
            return Some(HardwareControl::ViewBtn);
        }
        if CMD_BTN_RECT.contains(p) {
            return Some(HardwareControl::CommandCenter);
        }
        if MENU_BTN_RECT.contains(p) {
            return Some(HardwareControl::MenuBtn);
        }
        if ARMOURY_BTN_RECT.contains(p) {
            return Some(HardwareControl::ArmouryCrate);
        }
        None
    }

    fn is_inside_chassis(p: Point) -> bool {
        if LB_RECT.contains(p) || RB_RECT.contains(p) {
            return true;
        }
        if p.x < 16.0 || p.x > ALLY_W - 16.0 || p.y < 40.0 || p.y > 448.0 {
            return false;
        }
        // Center waist tapers up slightly to y=418
        if p.x > 224.0 && p.x < ALLY_W - 224.0 && p.y > 420.0 {
            return false;
        }
        true
    }
}

impl canvas::Program<EqPadMsg> for RogAllyHardwareProgram {
    type State = RogAllyCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<EqPadMsg>> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(stick) = state.dragging_stick
                    && let Some(p) = cursor.position_in(bounds)
                {
                    let center = match stick {
                        DragStick::Left => L_STICK_C,
                        DragStick::Right => R_STICK_C,
                    };
                    let raw_x = p.x - center.x;
                    let raw_y = p.y - center.y;
                    let len = (raw_x * raw_x + raw_y * raw_y).sqrt();
                    let max_r = 28.0;
                    let scale = if len > max_r { max_r / len } else { 1.0 };
                    let nx = (raw_x * scale) / max_r;
                    let ny = (raw_y * scale) / max_r;
                    state.stick_drag_vec = (nx, ny);

                    // Discrete detent steps while dragging thumbstick
                    let bx = (raw_x / 20.0).trunc() as i32;
                    let by = (raw_y / 18.0).trunc() as i32;
                    if bx != state.last_step_bucket.0 {
                        let step = if bx > state.last_step_bucket.0 { 1 } else { -1 };
                        state.last_step_bucket.0 = bx;
                        let msg = match stick {
                            DragStick::Left => EqPadMsg::StepBand(step),
                            DragStick::Right => EqPadMsg::CyclePreset(step),
                        };
                        return Some(canvas::Action::publish(msg).and_capture());
                    }
                    if by != state.last_step_bucket.1 {
                        let up = by < state.last_step_bucket.1;
                        state.last_step_bucket.1 = by;
                        let msg = match stick {
                            DragStick::Left => {
                                EqPadMsg::NudgeSelectedGain(if up { 1.0 } else { -1.0 })
                            }
                            DragStick::Right => {
                                EqPadMsg::NudgePreamp(if up { 0.5 } else { -0.5 })
                            }
                        };
                        return Some(canvas::Action::publish(msg).and_capture());
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let next_hov = cursor.position_in(bounds).and_then(Self::hit_test);
                if next_hov != state.hovered {
                    state.hovered = next_hov;
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds)?;
                if let Some(ctrl) = Self::hit_test(p) {
                    state.pressed = Some(ctrl);
                    match ctrl {
                        HardwareControl::LeftStick => {
                            state.dragging_stick = Some(DragStick::Left);
                            let dx = p.x - L_STICK_C.x;
                            let dy = p.y - L_STICK_C.y;
                            state.last_step_bucket =
                                ((dx / 20.0).trunc() as i32, (dy / 18.0).trunc() as i32);
                            if dx.abs() > 11.0 || dy.abs() > 11.0 {
                                state.stick_drag_vec =
                                    ((dx / 26.0).clamp(-1.0, 1.0), (dy / 26.0).clamp(-1.0, 1.0));
                                let msg = if dx.abs() > dy.abs() {
                                    EqPadMsg::StepBand(if dx > 0.0 { 1 } else { -1 })
                                } else {
                                    EqPadMsg::NudgeSelectedGain(if dy < 0.0 { 1.0 } else { -1.0 })
                                };
                                return Some(canvas::Action::publish(msg).and_capture());
                            }
                            return Some(canvas::Action::request_redraw().and_capture());
                        }
                        HardwareControl::RightStick => {
                            state.dragging_stick = Some(DragStick::Right);
                            let dx = p.x - R_STICK_C.x;
                            let dy = p.y - R_STICK_C.y;
                            state.last_step_bucket =
                                ((dx / 20.0).trunc() as i32, (dy / 18.0).trunc() as i32);
                            if dx.abs() > 11.0 || dy.abs() > 11.0 {
                                state.stick_drag_vec =
                                    ((dx / 26.0).clamp(-1.0, 1.0), (dy / 26.0).clamp(-1.0, 1.0));
                                let msg = if dx.abs() > dy.abs() {
                                    EqPadMsg::CyclePreset(if dx > 0.0 { 1 } else { -1 })
                                } else {
                                    EqPadMsg::NudgePreamp(if dy < 0.0 { 0.5 } else { -0.5 })
                                };
                                return Some(canvas::Action::publish(msg).and_capture());
                            }
                            return Some(canvas::Action::request_redraw().and_capture());
                        }
                        HardwareControl::Lb => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::ToggleBypass).and_capture(),
                            );
                        }
                        HardwareControl::Rb => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::CyclePreset(1)).and_capture(),
                            );
                        }
                        HardwareControl::DpadUp => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::NudgeSelectedGain(1.0))
                                    .and_capture(),
                            );
                        }
                        HardwareControl::DpadDown => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::NudgeSelectedGain(-1.0))
                                    .and_capture(),
                            );
                        }
                        HardwareControl::DpadLeft => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::StepBand(-1)).and_capture(),
                            );
                        }
                        HardwareControl::DpadRight => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::StepBand(1)).and_capture(),
                            );
                        }
                        HardwareControl::DpadCenter => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::ResetSelectedBand).and_capture(),
                            );
                        }
                        HardwareControl::BtnY => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::ApplyCurve(EqCurvePreset::Flat))
                                    .and_capture(),
                            );
                        }
                        HardwareControl::BtnX => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::ApplyCurve(
                                    EqCurvePreset::BassBoost,
                                ))
                                .and_capture(),
                            );
                        }
                        HardwareControl::BtnB => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::ApplyCurve(EqCurvePreset::Vocal))
                                    .and_capture(),
                            );
                        }
                        HardwareControl::BtnA => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::ApplyCurve(
                                    EqCurvePreset::VShape,
                                ))
                                .and_capture(),
                            );
                        }
                        HardwareControl::ViewBtn => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::ToggleAutoEq).and_capture(),
                            );
                        }
                        HardwareControl::CommandCenter => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::RecognizeSong).and_capture(),
                            );
                        }
                        HardwareControl::MenuBtn => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::OpenEasyEffects).and_capture(),
                            );
                        }
                        HardwareControl::ArmouryCrate => {
                            return Some(
                                canvas::Action::publish(EqPadMsg::ToggleScreenTab).and_capture(),
                            );
                        }
                    }
                } else if Self::is_inside_chassis(p) {
                    return Some(canvas::Action::publish(EqPadMsg::Noop).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let p = cursor.position_in(bounds)?;
                match Self::hit_test(p) {
                    Some(HardwareControl::Rb) => Some(
                        canvas::Action::publish(EqPadMsg::CyclePreset(-1)).and_capture(),
                    ),
                    Some(HardwareControl::LeftStick) => Some(
                        canvas::Action::publish(EqPadMsg::ResetSelectedBand).and_capture(),
                    ),
                    Some(HardwareControl::RightStick) => Some(
                        canvas::Action::publish(EqPadMsg::SetPreamp(0.0, true)).and_capture(),
                    ),
                    _ if Self::is_inside_chassis(p) => {
                        Some(canvas::Action::publish(EqPadMsg::Noop).and_capture())
                    }
                    _ => None,
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging_stick.is_some() || state.pressed.is_some() {
                    state.dragging_stick = None;
                    state.stick_drag_vec = (0.0, 0.0);
                    state.pressed = None;
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let dark = self.is_dark_shell;
        let c = self.c;
        let oc = self.oled_c;

        // Hardware colorway tokens:
        // Dark/Darker -> ASUS ROG Ally X Obsidian Matte
        // Light       -> ASUS ROG Ally Original Moonlight White
        let shell_top = if dark {
            mix_col(Color::from_rgb8(36, 40, 48), c.surface, 0.22)
        } else {
            mix_col(Color::from_rgb8(248, 250, 253), c.surface, 0.12)
        };
        let shell_mid = if dark {
            mix_col(Color::from_rgb8(24, 27, 34), c.surface, 0.24)
        } else {
            mix_col(Color::from_rgb8(236, 240, 246), c.surface, 0.10)
        };
        let shell_bot = if dark {
            mix_col(Color::from_rgb8(17, 20, 26), c.surface, 0.20)
        } else {
            mix_col(Color::from_rgb8(218, 223, 232), c.surface, 0.10)
        };
        let shell_rim = if dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.13)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.92)
        };
        let shell_outline = if dark {
            Color::from_rgb8(8, 10, 14)
        } else {
            Color::from_rgb8(136, 145, 160)
        };
        let facet_shade = if dark {
            Color::from_rgba(0.0, 0.0, 0.0, 0.28)
        } else {
            Color::from_rgba(0.10, 0.14, 0.22, 0.08)
        };
        let slash_col = if dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
        } else {
            Color::from_rgba(0.12, 0.16, 0.24, 0.11)
        };
        let bumper_top = if dark {
            Color::from_rgb8(54, 60, 70)
        } else {
            Color::from_rgb8(64, 70, 82)
        };
        let bumper_bot = if dark {
            Color::from_rgb8(28, 32, 39)
        } else {
            Color::from_rgb8(38, 43, 52)
        };

        // 1. Soft multi-pass ambient drop shadow under the sculpted silhouette
        for (dy, alpha) in [(16.0_f32, 0.18_f32), (10.0, 0.26), (4.0, 0.34)] {
            let shadow_path = ally_body_path(0.0, dy);
            frame.fill(&shadow_path, Color::from_rgba(0.0, 0.0, 0.0, alpha));
        }

        // 2. Protruding Sculpted LB & RB Shoulder Bumper Paddles (drawn behind top rail!)
        draw_shoulder_bumper(
            &mut frame,
            true,
            bumper_top,
            bumper_bot,
            if self.dsp_active { oc.green } else { oc.coral },
            state.hovered == Some(HardwareControl::Lb),
            state.pressed == Some(HardwareControl::Lb),
            "LB",
        );
        draw_shoulder_bumper(
            &mut frame,
            false,
            bumper_top,
            bumper_bot,
            oc.accent_mint,
            state.hovered == Some(HardwareControl::Rb),
            state.pressed == Some(HardwareControl::Rb),
            "RB",
        );

        // 3. Top Hardware Edge Accents (Dual Exhaust Louvers + Vol Rocker + Power Button)
        // Left & Right top heatsink exhaust shrouds
        for &(x0, w) in &[(286.0_f32, 108.0_f32), (694.0_f32, 108.0_f32)] {
            frame.fill(
                &Path::rounded_rectangle(Point::new(x0, 35.0), Size::new(w, 10.0), 4.0.into()),
                Color::from_rgb8(24, 28, 35),
            );
            for i in 0..7 {
                let vx = x0 + 9.0 + i as f32 * 14.0;
                frame.stroke(
                    &Path::line(Point::new(vx, 36.5), Point::new(vx + 5.0, 42.5)),
                    Stroke::default()
                        .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))
                        .with_width(1.4),
                );
            }
        }
        // Volume rocker & Power button top hardware ridges
        frame.fill(
            &Path::rounded_rectangle(Point::new(428.0, 36.0), Size::new(56.0, 8.0), 3.0.into()),
            bumper_top,
        );
        frame.fill(
            &Path::rounded_rectangle(Point::new(614.0, 36.0), Size::new(38.0, 8.0), 3.0.into()),
            bumper_top,
        );

        // 4. Main Sculpted ROG Ally Polycarbonate Chassis Silhouette
        let body = ally_body_path(0.0, 0.0);
        let body_grad = canvas::gradient::Linear::new(
            Point::new(ALLY_W * 0.5, 42.0),
            Point::new(ALLY_W * 0.5, 446.0),
        )
        .add_stop(0.0, shell_top)
        .add_stop(0.55, shell_mid)
        .add_stop(1.0, shell_bot);
        frame.fill(&body, body_grad);

        // Sculpted 3D ergonomic palm wing ridges (iconic ROG Ally chamfered grip planes!)
        draw_ergonomic_grip_facets(&mut frame, facet_shade, slash_col, dark);

        // Outer crisp chassis outline + inner top specular bevel rim
        frame.stroke(
            &body,
            Stroke::default().with_color(shell_outline).with_width(2.0),
        );
        frame.stroke(
            &Path::line(Point::new(212.0, 43.8), Point::new(876.0, 43.8)),
            Stroke::default().with_color(shell_rim).with_width(1.6),
        );

        // Dual top pinpoint LEDs (Power emerald + Audio DSP accent) above center display bezel
        frame.fill(&Path::circle(Point::new(534.0, 50.0), 2.3), oc.green);
        frame.fill(
            &Path::circle(Point::new(554.0, 50.0), 2.3),
            if self.dsp_active { oc.accent_mint } else { oc.coral },
        );

        // 5. Center 7" 16:9 Jet-Black Tempered-Glass Display Bezel
        // Recessed mounting groove around glass
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(BEZEL_X - 2.5, BEZEL_Y - 2.5),
                Size::new(BEZEL_W + 5.0, BEZEL_H + 5.0),
                17.5.into(),
            ),
            Color::from_rgba(0.0, 0.0, 0.0, if dark { 0.55 } else { 0.22 }),
        );
        // Glossy tempered glass body
        let glass_grad = canvas::gradient::Linear::new(
            Point::new(BEZEL_X, BEZEL_Y),
            Point::new(BEZEL_X + BEZEL_W, BEZEL_Y + BEZEL_H),
        )
        .add_stop(0.0, Color::from_rgb8(13, 16, 22))
        .add_stop(0.5, Color::from_rgb8(8, 10, 14))
        .add_stop(1.0, Color::from_rgb8(14, 18, 25));
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(BEZEL_X, BEZEL_Y),
                Size::new(BEZEL_W, BEZEL_H),
                15.0.into(),
            ),
            glass_grad,
        );
        // Subtle diagonal glass reflection sheen on upper-right bezel corner
        let sheen = Path::new(|b| {
            b.move_to(Point::new(BEZEL_X + BEZEL_W - 110.0, BEZEL_Y + 1.0));
            b.line_to(Point::new(BEZEL_X + BEZEL_W - 38.0, BEZEL_Y + 1.0));
            b.line_to(Point::new(BEZEL_X + BEZEL_W - 1.0, BEZEL_Y + 52.0));
            b.line_to(Point::new(BEZEL_X + BEZEL_W - 1.0, BEZEL_Y + 104.0));
            b.close();
        });
        frame.fill(&sheen, Color::from_rgba(1.0, 1.0, 1.0, 0.045));

        frame.stroke(
            &Path::rounded_rectangle(
                Point::new(BEZEL_X + 0.5, BEZEL_Y + 0.5),
                Size::new(BEZEL_W - 1.0, BEZEL_H - 1.0),
                15.0.into(),
            ),
            Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))
                .with_width(1.2),
        );

        // Glass Bottom Chin: Dynamic Hardware Control Hint OR Signature "ROG · WIBU AUDIO" Mark
        let chin_y = SCREEN_Y + SCREEN_H + 16.0;
        if let Some(hov) = state.hovered {
            let hint = hov.hint_label();
            let pill_w = (hint.chars().count() as f32 * 6.9 + 46.0).clamp(240.0, 560.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(ALLY_W * 0.5 - pill_w * 0.5, chin_y - 10.5),
                    Size::new(pill_w, 21.0),
                    10.5.into(),
                ),
                Color {
                    a: 0.16,
                    ..oc.accent_mint
                },
            );
            frame.stroke(
                &Path::rounded_rectangle(
                    Point::new(ALLY_W * 0.5 - pill_w * 0.5, chin_y - 10.5),
                    Size::new(pill_w, 21.0),
                    10.5.into(),
                ),
                Stroke::default()
                    .with_color(Color {
                        a: 0.45,
                        ..oc.accent_mint
                    })
                    .with_width(1.0),
            );
            frame.fill_text(canvas::Text {
                content: hint.to_string(),
                position: Point::new(ALLY_W * 0.5, chin_y),
                color: Color::from_rgb8(236, 246, 252),
                size: 9.8.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        } else {
            // Sleek ROG-style chin emblem + subtle flanking ticks
            frame.stroke(
                &Path::line(
                    Point::new(ALLY_W * 0.5 - 124.0, chin_y),
                    Point::new(ALLY_W * 0.5 - 86.0, chin_y),
                ),
                Stroke::default()
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))
                    .with_width(1.0),
            );
            frame.stroke(
                &Path::line(
                    Point::new(ALLY_W * 0.5 + 86.0, chin_y),
                    Point::new(ALLY_W * 0.5 + 124.0, chin_y),
                ),
                Stroke::default()
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))
                    .with_width(1.0),
            );
            frame.fill_text(canvas::Text {
                content: if self.gamepad_connected {
                    "ROG  ·  WIBU AUDIO  ·  GAMEPAD LIVE".to_string()
                } else {
                    "ROG  ·  WIBU AUDIO".to_string()
                },
                position: Point::new(ALLY_W * 0.5, chin_y),
                color: if self.gamepad_connected {
                    oc.accent_mint
                } else {
                    Color::from_rgba(0.86, 0.91, 0.96, 0.64)
                },
                size: 10.2.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }

        // 6. Left & Right RGB-Ringed Interactive Analog Thumbsticks (Asymmetric ROG Ally Layout!)
        let l_tilt = if state.dragging_stick == Some(DragStick::Left) {
            state.stick_drag_vec
        } else {
            self.left_stick_tilt
        };
        let r_tilt = if state.dragging_stick == Some(DragStick::Right) {
            state.stick_drag_vec
        } else {
            self.right_stick_tilt
        };
        draw_rgb_thumbstick(
            &mut frame,
            L_STICK_C,
            l_tilt,
            oc.accent_mint,
            oc.accent_cyan,
            state.hovered == Some(HardwareControl::LeftStick)
                || state.dragging_stick == Some(DragStick::Left),
            dark,
        );
        draw_rgb_thumbstick(
            &mut frame,
            R_STICK_C,
            r_tilt,
            oc.accent_cyan,
            oc.pink,
            state.hovered == Some(HardwareControl::RightStick)
                || state.dragging_stick == Some(DragStick::Right),
            dark,
        );

        // 7. Lower-Left Floating 8-Way Circular Concave Disc D-Pad (Authentic ROG Ally Dish!)
        draw_circular_dpad(&mut frame, DPAD_C, oc.accent_mint, state.hovered, dark);

        // 8. Upper-Right Glossy 3D Domed Circular ABXY Diamond Cluster
        draw_abxy_cluster(
            &mut frame,
            ABXY_C,
            self.active_curve,
            state.hovered,
            state.pressed,
            dark,
        );

        // 9. Slanted Bezel Hardware Keys (View, Command Center, Menu, Armoury Crate SE)
        draw_bezel_key(
            &mut frame,
            VIEW_BTN_RECT,
            true,
            self.auto_eq_on,
            oc.green,
            state.hovered == Some(HardwareControl::ViewBtn),
            BezelGlyph::View,
            dark,
        );
        draw_bezel_key(
            &mut frame,
            CMD_BTN_RECT,
            true,
            self.shazam_busy,
            oc.accent_mint,
            state.hovered == Some(HardwareControl::CommandCenter),
            BezelGlyph::CommandCenter,
            dark,
        );
        draw_bezel_key(
            &mut frame,
            MENU_BTN_RECT,
            false,
            false,
            oc.accent_cyan,
            state.hovered == Some(HardwareControl::MenuBtn),
            BezelGlyph::Menu,
            dark,
        );
        draw_bezel_key(
            &mut frame,
            ARMOURY_BTN_RECT,
            false,
            self.screen_tab == ScreenTab::PresetLibrary,
            oc.accent_mint,
            state.hovered == Some(HardwareControl::ArmouryCrate),
            BezelGlyph::ArmouryCrate,
            dark,
        );

        // 10. Front-Facing Diagonal Metallic Speaker Grilles (lower-left & lower-right bezel corners)
        draw_speaker_grille(&mut frame, Point::new(198.0, 372.0), true, dark);
        draw_speaker_grille(&mut frame, Point::new(856.0, 372.0), false, dark);

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging_stick.is_some() {
            return mouse::Interaction::Grabbing;
        }
        if let Some(p) = cursor.position_in(bounds)
            && let Some(ctrl) = Self::hit_test(p)
        {
            return match ctrl {
                HardwareControl::LeftStick | HardwareControl::RightStick => {
                    mouse::Interaction::Grab
                }
                _ => mouse::Interaction::Pointer,
            };
        }
        mouse::Interaction::default()
    }
}

// ---------------------------------------------------------------------------
// Precision Vector Industrial Drawing Helpers (ROG Ally Hardware Geometry)
// ---------------------------------------------------------------------------

/// Traces the exact symmetric curved ASUS ROG Ally silhouette (ergonomic flared palm grips + waist).
fn ally_body_path(ox: f32, oy: f32) -> Path {
    Path::new(|b| {
        b.move_to(Point::new(210.0 + ox, 42.0 + oy));
        // Flat top spine
        b.line_to(Point::new(878.0 + ox, 42.0 + oy));
        // Right upper shoulder chamfer curving into right grip
        b.bezier_curve_to(
            Point::new(964.0 + ox, 42.0 + oy),
            Point::new(1036.0 + ox, 62.0 + oy),
            Point::new(1062.0 + ox, 128.0 + oy),
        );
        // Right ergonomic flared palm grip outer sweep
        b.bezier_curve_to(
            Point::new(1078.0 + ox, 174.0 + oy),
            Point::new(1080.0 + ox, 268.0 + oy),
            Point::new(1066.0 + ox, 344.0 + oy),
        );
        // Right lower palm swell
        b.bezier_curve_to(
            Point::new(1054.0 + ox, 408.0 + oy),
            Point::new(1012.0 + ox, 446.0 + oy),
            Point::new(944.0 + ox, 446.0 + oy),
        );
        // Right inner waist arch rising gracefully up to the flat display chin
        b.bezier_curve_to(
            Point::new(896.0 + ox, 446.0 + oy),
            Point::new(868.0 + ox, 422.0 + oy),
            Point::new(836.0 + ox, 418.0 + oy),
        );
        // Flat lower chin under 7" display
        b.line_to(Point::new(252.0 + ox, 418.0 + oy));
        // Left inner waist arch dipping smoothly down into left palm swell
        b.bezier_curve_to(
            Point::new(220.0 + ox, 422.0 + oy),
            Point::new(192.0 + ox, 446.0 + oy),
            Point::new(144.0 + ox, 446.0 + oy),
        );
        // Left lower palm swell
        b.bezier_curve_to(
            Point::new(76.0 + ox, 446.0 + oy),
            Point::new(34.0 + ox, 408.0 + oy),
            Point::new(22.0 + ox, 344.0 + oy),
        );
        // Left ergonomic flared palm grip outer sweep
        b.bezier_curve_to(
            Point::new(8.0 + ox, 268.0 + oy),
            Point::new(10.0 + ox, 174.0 + oy),
            Point::new(26.0 + ox, 128.0 + oy),
        );
        // Left upper shoulder chamfer back to top spine
        b.bezier_curve_to(
            Point::new(52.0 + ox, 62.0 + oy),
            Point::new(124.0 + ox, 42.0 + oy),
            Point::new(210.0 + ox, 42.0 + oy),
        );
        b.close();
    })
}

/// Draws sculpted curved protruding LB / RB shoulder triggers with status LED edge.
#[allow(clippy::too_many_arguments)]
fn draw_shoulder_bumper(
    frame: &mut Frame,
    is_left: bool,
    top_col: Color,
    bot_col: Color,
    led_col: Color,
    hovered: bool,
    pressed: bool,
    label: &str,
) {
    let py = if pressed { 3.0 } else { 0.0 };
    let path = if is_left {
        Path::new(|b| {
            b.move_to(Point::new(62.0, 62.0 + py));
            b.bezier_curve_to(
                Point::new(86.0, 32.0 + py),
                Point::new(136.0, 20.0 + py),
                Point::new(198.0, 20.0 + py),
            );
            b.line_to(Point::new(206.0, 28.0 + py));
            b.line_to(Point::new(206.0, 48.0 + py));
            b.line_to(Point::new(62.0, 68.0 + py));
            b.close();
        })
    } else {
        Path::new(|b| {
            b.move_to(Point::new(ALLY_W - 62.0, 62.0 + py));
            b.bezier_curve_to(
                Point::new(ALLY_W - 86.0, 32.0 + py),
                Point::new(ALLY_W - 136.0, 20.0 + py),
                Point::new(ALLY_W - 198.0, 20.0 + py),
            );
            b.line_to(Point::new(ALLY_W - 206.0, 28.0 + py));
            b.line_to(Point::new(ALLY_W - 206.0, 48.0 + py));
            b.line_to(Point::new(ALLY_W - 62.0, 68.0 + py));
            b.close();
        })
    };

    let fill_top = if hovered {
        mix_col(top_col, led_col, 0.30)
    } else {
        top_col
    };
    let grad = canvas::gradient::Linear::new(Point::new(0.0, 18.0 + py), Point::new(0.0, 56.0 + py))
        .add_stop(0.0, fill_top)
        .add_stop(1.0, bot_col);
    frame.fill(&path, grad);
    frame.stroke(
        &path,
        Stroke::default()
            .with_color(if hovered {
                led_col
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.55)
            })
            .with_width(1.5),
    );

    // Subtle glowing accent strip along upper edge
    let led_line = if is_left {
        Path::line(Point::new(136.0, 23.0 + py), Point::new(196.0, 23.0 + py))
    } else {
        Path::line(
            Point::new(ALLY_W - 196.0, 23.0 + py),
            Point::new(ALLY_W - 136.0, 23.0 + py),
        )
    };
    frame.stroke(
        &led_line,
        Stroke::default()
            .with_color(Color {
                a: if hovered { 0.95 } else { 0.65 },
                ..led_col
            })
            .with_width(2.0),
    );

    let lx = if is_left { 164.0 } else { ALLY_W - 164.0 };
    frame.fill_text(canvas::Text {
        content: label.to_string(),
        position: Point::new(lx, 33.5 + py),
        color: Color::from_rgba(0.92, 0.95, 0.99, if hovered { 0.98 } else { 0.72 }),
        size: 9.2.into(),
        font: BOLD_FONT,
        align_x: iced::alignment::Horizontal::Center.into(),
        align_y: iced::alignment::Vertical::Center,
        ..Default::default()
    });
}

/// Draws sculpted ergonomic side grip bevel planes + iconic ROG diagonal cyber-slash grooves.
fn draw_ergonomic_grip_facets(frame: &mut Frame, shade: Color, slash: Color, dark: bool) {
    // Left contoured palm facet — tucked strictly outside Left Stick well (x <= 54)
    let left_facet = Path::new(|b| {
        b.move_to(Point::new(56.0, 96.0));
        b.bezier_curve_to(
            Point::new(36.0, 184.0),
            Point::new(38.0, 314.0),
            Point::new(72.0, 428.0),
        );
        b.bezier_curve_to(
            Point::new(38.0, 408.0),
            Point::new(22.0, 362.0),
            Point::new(18.0, 318.0),
        );
        b.bezier_curve_to(
            Point::new(10.0, 244.0),
            Point::new(14.0, 174.0),
            Point::new(28.0, 126.0),
        );
        b.close();
    });
    frame.fill(&left_facet, shade);

    // Right contoured palm facet (exact mirror — strictly outside ABXY cluster)
    let right_facet = Path::new(|b| {
        b.move_to(Point::new(ALLY_W - 56.0, 96.0));
        b.bezier_curve_to(
            Point::new(ALLY_W - 36.0, 184.0),
            Point::new(ALLY_W - 38.0, 314.0),
            Point::new(ALLY_W - 72.0, 428.0),
        );
        b.bezier_curve_to(
            Point::new(ALLY_W - 38.0, 408.0),
            Point::new(ALLY_W - 22.0, 362.0),
            Point::new(ALLY_W - 18.0, 318.0),
        );
        b.bezier_curve_to(
            Point::new(ALLY_W - 10.0, 244.0),
            Point::new(ALLY_W - 14.0, 174.0),
            Point::new(ALLY_W - 28.0, 126.0),
        );
        b.close();
    });
    frame.fill(&right_facet, shade);

    // Subtle crisp bevel crease lines along the outer ergonomic palm ridge
    let crease_col = if dark {
        Color::from_rgba(1.0, 1.0, 1.0, 0.075)
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.78)
    };
    let left_ridge = Path::new(|b| {
        b.move_to(Point::new(56.0, 96.0));
        b.bezier_curve_to(
            Point::new(36.0, 184.0),
            Point::new(38.0, 314.0),
            Point::new(72.0, 428.0),
        );
    });
    let right_ridge = Path::new(|b| {
        b.move_to(Point::new(ALLY_W - 56.0, 96.0));
        b.bezier_curve_to(
            Point::new(ALLY_W - 36.0, 184.0),
            Point::new(ALLY_W - 38.0, 314.0),
            Point::new(ALLY_W - 72.0, 428.0),
        );
    });
    frame.stroke(
        &left_ridge,
        Stroke::default().with_color(crease_col).with_width(1.3),
    );
    frame.stroke(
        &right_ridge,
        Stroke::default().with_color(crease_col).with_width(1.3),
    );

    // Signature ROG CNC-milled diagonal cyber-slash accent grooves on lower palm grips
    let lip_col = if dark {
        Color::from_rgba(1.0, 1.0, 1.0, 0.07)
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.75)
    };
    for i in 0..3 {
        let d = i as f32 * 10.0;
        let lp0 = Point::new(46.0 + d, 358.0 + d * 0.45);
        let lp1 = Point::new(70.0 + d, 388.0 + d * 0.45);
        frame.stroke(
            &Path::line(Point::new(lp0.x + 1.0, lp0.y + 1.0), Point::new(lp1.x + 1.0, lp1.y + 1.0)),
            Stroke::default().with_color(lip_col).with_width(1.8),
        );
        frame.stroke(
            &Path::line(lp0, lp1),
            Stroke::default().with_color(slash).with_width(2.0),
        );

        let rp0 = Point::new(ALLY_W - 46.0 - d, 358.0 + d * 0.45);
        let rp1 = Point::new(ALLY_W - 70.0 - d, 388.0 + d * 0.45);
        frame.stroke(
            &Path::line(Point::new(rp0.x - 1.0, rp0.y + 1.0), Point::new(rp1.x - 1.0, rp1.y + 1.0)),
            Stroke::default().with_color(lip_col).with_width(1.8),
        );
        frame.stroke(
            &Path::line(rp0, rp1),
            Stroke::default().with_color(slash).with_width(2.0),
        );
    }
}

/// Draws an authentic ROG Ally recessed analog thumbstick with glowing dual-tone RGB halo ring
/// and textured concave rubberized dome cap that smoothly responds to tilt/drag!
fn draw_rgb_thumbstick(
    frame: &mut Frame,
    center: Point,
    tilt: (f32, f32),
    rgb_a: Color,
    rgb_b: Color,
    active: bool,
    dark: bool,
) {
    // 1. Recessed circular housing well
    frame.fill(
        &Path::circle(center, STICK_WELL_R),
        if dark {
            Color::from_rgb8(11, 13, 17)
        } else {
            Color::from_rgb8(202, 208, 218)
        },
    );
    frame.fill(&Path::circle(center, STICK_WELL_R - 2.5), Color::from_rgb8(13, 15, 20));

    // 2. Iconic ROG Ally Glowing RGB LED Halo Ring (soft aura + bright dual-tone gradient ring!)
    let aura_alpha = if active { 0.36 } else { 0.20 };
    frame.stroke(
        &Path::circle(center, STICK_RGB_R),
        Stroke::default()
            .with_color(Color {
                a: aura_alpha,
                ..rgb_a
            })
            .with_width(if active { 11.0 } else { 8.0 }),
    );
    let rgb_grad = canvas::gradient::Linear::new(
        Point::new(center.x - STICK_RGB_R, center.y - STICK_RGB_R),
        Point::new(center.x + STICK_RGB_R, center.y + STICK_RGB_R),
    )
    .add_stop(0.0, rgb_a)
    .add_stop(0.52, mix_col(rgb_a, rgb_b, 0.48))
    .add_stop(1.0, rgb_b);
    let ring_half = if active { 2.4 } else { 1.8 };
    frame.fill(&Path::circle(center, STICK_RGB_R + ring_half), rgb_grad);
    // Frosted acrylic RGB diffuser hairline
    frame.stroke(
        &Path::circle(center, STICK_RGB_R),
        Stroke::default()
            .with_color(Color::from_rgba(1.0, 1.0, 1.0, if active { 0.36 } else { 0.22 }))
            .with_width(1.0),
    );
    frame.fill(
        &Path::circle(center, STICK_RGB_R - ring_half),
        Color::from_rgb8(13, 16, 21),
    );

    // 3. Dark gimbal shaft shadow + offset textured concave thumbstick cap
    let cap_c = Point::new(center.x + tilt.0 * 11.5, center.y + tilt.1 * 11.5);
    frame.fill(
        &Path::circle(Point::new(cap_c.x, cap_c.y + 4.5), STICK_CAP_R + 1.0),
        Color::from_rgba(0.0, 0.0, 0.0, 0.62),
    );

    // Outer rubberized tactile collar
    let collar_grad = canvas::gradient::Linear::new(
        Point::new(cap_c.x, cap_c.y - STICK_CAP_R),
        Point::new(cap_c.x, cap_c.y + STICK_CAP_R),
    )
    .add_stop(0.0, Color::from_rgb8(64, 70, 80))
    .add_stop(1.0, Color::from_rgb8(24, 27, 33));
    frame.fill(&Path::circle(cap_c, STICK_CAP_R), collar_grad);

    // Recessed matte concave inner thumb dish
    let dish_grad = canvas::gradient::Linear::new(
        Point::new(cap_c.x, cap_c.y - 19.0),
        Point::new(cap_c.x, cap_c.y + 19.0),
    )
    .add_stop(0.0, Color::from_rgb8(20, 23, 28))
    .add_stop(1.0, Color::from_rgb8(42, 47, 56));
    frame.fill(&Path::circle(cap_c, STICK_CAP_R - 5.5), dish_grad);

    // Subtle micro-ribbed grip ticks around rim
    for i in 0..16 {
        let ang = (i as f32 / 16.0) * PI * 2.0;
        let r0 = STICK_CAP_R - 4.2;
        let r1 = STICK_CAP_R - 1.2;
        frame.stroke(
            &Path::line(
                Point::new(cap_c.x + ang.cos() * r0, cap_c.y + ang.sin() * r0),
                Point::new(cap_c.x + ang.cos() * r1, cap_c.y + ang.sin() * r1),
            ),
            Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.14))
                .with_width(1.1),
        );
    }

    // Crisp rim highlight
    frame.stroke(
        &Path::circle(cap_c, STICK_CAP_R - 0.5),
        Stroke::default()
            .with_color(if active {
                Color { a: 0.72, ..rgb_a }
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.16)
            })
            .with_width(1.2),
    );
}

/// Draws the signature ROG Ally floating 8-way circular concave disc D-Pad.
fn draw_circular_dpad(
    frame: &mut Frame,
    center: Point,
    accent: Color,
    hovered: Option<HardwareControl>,
    dark: bool,
) {
    // Circular recessed socket
    frame.fill(
        &Path::circle(center, DPAD_WELL_R),
        if dark {
            Color::from_rgb8(11, 13, 17)
        } else {
            Color::from_rgb8(204, 210, 220)
        },
    );

    // Drop shadow under floating disc
    frame.fill(
        &Path::circle(Point::new(center.x, center.y + 3.0), DPAD_DISC_R),
        Color::from_rgba(0.0, 0.0, 0.0, 0.45),
    );

    // Main sculpted dark satin circular disc
    let disc_grad = canvas::gradient::Linear::new(
        Point::new(center.x, center.y - DPAD_DISC_R),
        Point::new(center.x, center.y + DPAD_DISC_R),
    )
    .add_stop(0.0, Color::from_rgb8(50, 56, 66))
    .add_stop(0.5, Color::from_rgb8(30, 34, 42))
    .add_stop(1.0, Color::from_rgb8(20, 23, 29));
    frame.fill(&Path::circle(center, DPAD_DISC_R), disc_grad);

    // Subtle 8-way diagonal facet petals (authentic Xbox Series / ROG Ally hybrid dish!)
    for i in 0..4 {
        let ang = (i as f32) * PI * 0.5 + PI * 0.25;
        let p0 = Point::new(center.x + ang.cos() * 14.0, center.y + ang.sin() * 14.0);
        let p1 = Point::new(
            center.x + ang.cos() * (DPAD_DISC_R - 4.0),
            center.y + ang.sin() * (DPAD_DISC_R - 4.0),
        );
        frame.stroke(
            &Path::line(p0, p1),
            Stroke::default()
                .with_color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))
                .with_width(1.6),
        );
    }

    // Raised molded cross ridges
    let cross_w = 18.0;
    let cross_l = DPAD_DISC_R * 2.0 - 14.0;
    let v_bar = Path::rounded_rectangle(
        Point::new(center.x - cross_w * 0.5, center.y - cross_l * 0.5),
        Size::new(cross_w, cross_l),
        6.0.into(),
    );
    let h_bar = Path::rounded_rectangle(
        Point::new(center.x - cross_l * 0.5, center.y - cross_w * 0.5),
        Size::new(cross_l, cross_w),
        6.0.into(),
    );
    let ridge_col = Color::from_rgba(1.0, 1.0, 1.0, 0.11);
    frame.fill(&v_bar, ridge_col);
    frame.fill(&h_bar, ridge_col);
    frame.stroke(
        &v_bar,
        Stroke::default()
            .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.10))
            .with_width(0.9),
    );
    frame.stroke(
        &h_bar,
        Stroke::default()
            .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.10))
            .with_width(0.9),
    );

    // Hover glow highlight on the hovered directional arm
    let mut arm_highlight = |dx: f32, dy: f32| {
        frame.fill(
            &Path::circle(Point::new(center.x + dx, center.y + dy), 13.5),
            Color { a: 0.30, ..accent },
        );
    };
    match hovered {
        Some(HardwareControl::DpadUp) => arm_highlight(0.0, -25.0),
        Some(HardwareControl::DpadDown) => arm_highlight(0.0, 25.0),
        Some(HardwareControl::DpadLeft) => arm_highlight(-25.0, 0.0),
        Some(HardwareControl::DpadRight) => arm_highlight(25.0, 0.0),
        Some(HardwareControl::DpadCenter) => {
            drop(arm_highlight);
            frame.fill(
                &Path::circle(center, 12.0),
                Color { a: 0.36, ..accent },
            );
        }
        _ => {}
    }

    // Concave center pivot dimple
    frame.fill(&Path::circle(center, 9.0), Color::from_rgb8(21, 24, 30));
    frame.stroke(
        &Path::circle(center, 9.0),
        Stroke::default()
            .with_color(if hovered == Some(HardwareControl::DpadCenter) {
                accent
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.14)
            })
            .with_width(1.1),
    );

    // Crisp directional chevrons (▲ ▼ ◀ ▶)
    let dirs = [
        (0.0, -27.5, "▲", HardwareControl::DpadUp),
        (0.0, 27.5, "▼", HardwareControl::DpadDown),
        (-27.5, 0.0, "◀", HardwareControl::DpadLeft),
        (27.5, 0.0, "▶", HardwareControl::DpadRight),
    ];
    for (dx, dy, sym, ctrl) in dirs {
        let is_h = hovered == Some(ctrl);
        frame.fill_text(canvas::Text {
            content: sym.to_string(),
            position: Point::new(center.x + dx, center.y + dy),
            color: if is_h {
                accent
            } else {
                Color::from_rgba(0.86, 0.91, 0.96, 0.56)
            },
            size: 9.0.into(),
            font: BOLD_FONT,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });
    }

    // Outer circular rim specular edge
    frame.stroke(
        &Path::circle(center, DPAD_DISC_R),
        Stroke::default()
            .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))
            .with_width(1.2),
    );
}

/// Draws the glossy 3D clear-coat circular ABXY diamond button cluster.
fn draw_abxy_cluster(
    frame: &mut Frame,
    center: Point,
    active_curve: Option<EqCurvePreset>,
    hovered: Option<HardwareControl>,
    pressed: Option<HardwareControl>,
    dark: bool,
) {
    let specs = [
        (
            Point::new(center.x, center.y - ABXY_ARM),
            "Y",
            Color::from_rgb8(255, 214, 92),
            HardwareControl::BtnY,
            EqCurvePreset::Flat,
        ),
        (
            Point::new(center.x - ABXY_ARM, center.y),
            "X",
            Color::from_rgb8(88, 218, 255),
            HardwareControl::BtnX,
            EqCurvePreset::BassBoost,
        ),
        (
            Point::new(center.x + ABXY_ARM, center.y),
            "B",
            Color::from_rgb8(255, 108, 134),
            HardwareControl::BtnB,
            EqCurvePreset::Vocal,
        ),
        (
            Point::new(center.x, center.y + ABXY_ARM),
            "A",
            Color::from_rgb8(98, 240, 178),
            HardwareControl::BtnA,
            EqCurvePreset::VShape,
        ),
    ];

    for (pos, letter, col, ctrl, curve) in specs {
        let is_act = active_curve == Some(curve);
        let is_hov = hovered == Some(ctrl);
        let is_prs = pressed == Some(ctrl);
        let py = if is_prs { 1.8 } else { 0.0 };
        let bpos = Point::new(pos.x, pos.y + py);

        // Recessed socket
        frame.fill(
            &Path::circle(pos, ABXY_BTN_R + 3.0),
            if dark {
                Color::from_rgb8(10, 12, 16)
            } else {
                Color::from_rgb8(196, 203, 214)
            },
        );
        // Active / Hover glowing halo
        if is_act || is_hov {
            frame.stroke(
                &Path::circle(bpos, ABXY_BTN_R + 1.8),
                Stroke::default()
                    .with_color(Color {
                        a: if is_act { 0.90 } else { 0.55 },
                        ..col
                    })
                    .with_width(if is_act { 2.6 } else { 1.8 }),
            );
        }

        // Button drop shadow
        frame.fill(
            &Path::circle(Point::new(bpos.x, bpos.y + 2.5), ABXY_BTN_R),
            Color::from_rgba(0.0, 0.0, 0.0, 0.55),
        );

        // 3D glossy dark acrylic dome body
        let dome_grad = canvas::gradient::Linear::new(
            Point::new(bpos.x, bpos.y - ABXY_BTN_R),
            Point::new(bpos.x, bpos.y + ABXY_BTN_R),
        )
        .add_stop(
            0.0,
            if is_act {
                mix_col(Color::from_rgb8(54, 60, 72), col, 0.28)
            } else if is_hov {
                mix_col(Color::from_rgb8(52, 58, 70), col, 0.16)
            } else {
                Color::from_rgb8(46, 51, 62)
            },
        )
        .add_stop(0.6, Color::from_rgb8(21, 24, 31))
        .add_stop(1.0, Color::from_rgb8(13, 15, 20));
        frame.fill(&Path::circle(bpos, ABXY_BTN_R), dome_grad);

        // Glossy top-left glass specular crescent
        frame.fill(
            &Path::circle(Point::new(bpos.x - 4.0, bpos.y - 6.5), 6.2),
            Color::from_rgba(1.0, 1.0, 1.0, 0.13),
        );

        // Crisp rim ring
        frame.stroke(
            &Path::circle(bpos, ABXY_BTN_R - 0.5),
            Stroke::default()
                .with_color(if is_act {
                    col
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.18)
                })
                .with_width(1.2),
        );

        // Color-coded crisp letter
        frame.fill_text(canvas::Text {
            content: letter.to_string(),
            position: Point::new(bpos.x, bpos.y + 0.5),
            color: if is_act { Color::WHITE } else { col },
            size: 13.5.into(),
            font: BOLD_FONT,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });
    }
}

#[derive(Debug, Clone, Copy)]
enum BezelGlyph {
    View,
    CommandCenter,
    Menu,
    ArmouryCrate,
}

/// Draws the 4 signature slanted vertical bezel micro-buttons flanking the ROG Ally display.
#[allow(clippy::too_many_arguments)]
fn draw_bezel_key(
    frame: &mut Frame,
    rect: Rectangle,
    is_left_side: bool,
    active: bool,
    accent: Color,
    hovered: bool,
    glyph: BezelGlyph,
    dark: bool,
) {
    // Subtle recessed pocket
    frame.fill(
        &Path::rounded_rectangle(
            Point::new(rect.x - 1.5, rect.y - 1.5),
            Size::new(rect.width + 3.0, rect.height + 3.0),
            7.5.into(),
        ),
        if dark {
            Color::from_rgb8(9, 11, 15)
        } else {
            Color::from_rgb8(194, 200, 212)
        },
    );

    let key_grad = canvas::gradient::Linear::new(
        Point::new(rect.x, rect.y),
        Point::new(rect.x, rect.y + rect.height),
    )
    .add_stop(
        0.0,
        if active {
            mix_col(Color::from_rgb8(42, 48, 58), accent, 0.34)
        } else if hovered {
            Color::from_rgb8(54, 61, 74)
        } else {
            Color::from_rgb8(36, 41, 50)
        },
    )
    .add_stop(1.0, Color::from_rgb8(22, 26, 33));

    frame.fill(
        &Path::rounded_rectangle(rect.position(), rect.size(), 6.0.into()),
        key_grad,
    );
    frame.stroke(
        &Path::rounded_rectangle(rect.position(), rect.size(), 6.0.into()),
        Stroke::default()
            .with_color(if active || hovered {
                Color { a: 0.78, ..accent }
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.14)
            })
            .with_width(1.1),
    );

    // Tiny active LED edge indicator bar on outer flank
    if active {
        let lx = if is_left_side {
            rect.x + 2.5
        } else {
            rect.x + rect.width - 4.5
        };
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(lx, rect.y + 8.0),
                Size::new(2.0, rect.height - 16.0),
                1.0.into(),
            ),
            accent,
        );
    }

    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let ink = if active {
        Color::WHITE
    } else if hovered {
        accent
    } else {
        Color::from_rgba(0.86, 0.91, 0.96, 0.76)
    };

    match glyph {
        BezelGlyph::View => {
            // Overlapping double-window View icon
            frame.stroke(
                &Path::rounded_rectangle(
                    Point::new(cx - 5.5, cy - 5.0),
                    Size::new(7.5, 6.5),
                    1.2.into(),
                ),
                Stroke::default().with_color(ink).with_width(1.3),
            );
            frame.stroke(
                &Path::rounded_rectangle(
                    Point::new(cx - 2.0, cy - 1.5),
                    Size::new(7.5, 6.5),
                    1.2.into(),
                ),
                Stroke::default().with_color(ink).with_width(1.3),
            );
        }
        BezelGlyph::CommandCenter => {
            // ROG Command Center angled dual-chevron / wave icon
            let tri = Path::new(|b| {
                b.move_to(Point::new(cx - 5.0, cy + 4.5));
                b.line_to(Point::new(cx, cy - 5.0));
                b.line_to(Point::new(cx + 5.0, cy + 4.5));
                b.close();
            });
            frame.stroke(&tri, Stroke::default().with_color(ink).with_width(1.4));
            frame.fill(&Path::circle(Point::new(cx, cy + 1.2), 1.6), ink);
        }
        BezelGlyph::Menu => {
            // Classic 3-bar Menu icon
            for dy in [-4.0_f32, 0.0, 4.0] {
                frame.stroke(
                    &Path::line(Point::new(cx - 5.5, cy + dy), Point::new(cx + 5.5, cy + dy)),
                    Stroke::default().with_color(ink).with_width(1.5),
                );
            }
        }
        BezelGlyph::ArmouryCrate => {
            // Iconic Armoury Crate SE angled diamond/crate mark
            let dia = Path::new(|b| {
                b.move_to(Point::new(cx, cy - 6.0));
                b.line_to(Point::new(cx + 6.0, cy));
                b.line_to(Point::new(cx, cy + 6.0));
                b.line_to(Point::new(cx - 6.0, cy));
                b.close();
            });
            frame.stroke(&dia, Stroke::default().with_color(ink).with_width(1.5));
            frame.fill(&Path::circle(Point::new(cx, cy), 2.1), accent);
        }
    }
}

/// Draws 4 slanted front-facing metallic speaker grille slots (exact ROG Ally bezel corners).
fn draw_speaker_grille(frame: &mut Frame, origin: Point, is_left: bool, dark: bool) {
    let slot_col = if dark {
        Color::from_rgb8(9, 11, 15)
    } else {
        Color::from_rgb8(72, 78, 90)
    };
    let rim_col = if dark {
        Color::from_rgba(1.0, 1.0, 1.0, 0.09)
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.72)
    };
    for i in 0..4 {
        let dx = i as f32 * 8.5;
        let (p0, p1) = if is_left {
            (
                Point::new(origin.x + dx, origin.y + 18.0),
                Point::new(origin.x + dx + 8.5, origin.y),
            )
        } else {
            (
                Point::new(origin.x + dx + 8.5, origin.y + 18.0),
                Point::new(origin.x + dx, origin.y),
            )
        };
        frame.stroke(
            &Path::line(Point::new(p0.x, p0.y + 1.0), Point::new(p1.x, p1.y + 1.0)),
            Stroke::default().with_color(rim_col).with_width(2.4),
        );
        frame.stroke(
            &Path::line(p0, p1),
            Stroke::default().with_color(slot_col).with_width(2.6),
        );
    }
}

fn dist(a: Point, b: Point) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

fn truncate_s(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_stepper_wraps_cleanly_across_10_bands() {
        let mut st = EqPadState::new();
        st.selected_band = 0;
        st.step_band(-1);
        assert_eq!(st.selected_band, 9);
        st.step_band(1);
        assert_eq!(st.selected_band, 0);
    }

    #[test]
    fn screen_tab_toggles_between_eq_and_presets() {
        let mut st = EqPadState::new();
        assert_eq!(st.screen_tab, ScreenTab::EqDeck);
        st.toggle_screen_tab();
        assert_eq!(st.screen_tab, ScreenTab::PresetLibrary);
        st.toggle_screen_tab();
        assert_eq!(st.screen_tab, ScreenTab::EqDeck);
    }

    #[test]
    fn rog_ally_hit_tests_match_all_physical_controls() {
        assert_eq!(
            RogAllyHardwareProgram::hit_test(L_STICK_C),
            Some(HardwareControl::LeftStick)
        );
        assert_eq!(
            RogAllyHardwareProgram::hit_test(R_STICK_C),
            Some(HardwareControl::RightStick)
        );
        assert_eq!(
            RogAllyHardwareProgram::hit_test(DPAD_C),
            Some(HardwareControl::DpadCenter)
        );
        assert_eq!(
            RogAllyHardwareProgram::hit_test(Point::new(DPAD_C.x, DPAD_C.y - 28.0)),
            Some(HardwareControl::DpadUp)
        );
        assert_eq!(
            RogAllyHardwareProgram::hit_test(Point::new(ABXY_C.x, ABXY_C.y - ABXY_ARM)),
            Some(HardwareControl::BtnY)
        );
        assert_eq!(
            RogAllyHardwareProgram::hit_test(Point::new(
                ARMOURY_BTN_RECT.x + 12.0,
                ARMOURY_BTN_RECT.y + 12.0
            )),
            Some(HardwareControl::ArmouryCrate)
        );
        assert_eq!(
            RogAllyHardwareProgram::hit_test(Point::new(LB_RECT.x + 40.0, LB_RECT.y + 16.0)),
            Some(HardwareControl::Lb)
        );
    }
}
