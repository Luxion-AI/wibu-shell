//! Wave E — Wibu Pad 2.5D Handheld Console Audiophile EQ (`wibu-ctl ui eqpad` / `Mod+Alt+Q`).
//!
//! SekaiPop-inspired handheld game console chassis wrapping our live PipeWire 2048-pt FFT
//! + 10-band EasyEffects Parametric EQ:
//! - Left grip: L1 DSP Bypass trigger + interactive D-Pad (←/→ select band, ↑/↓ ±1 dB gain)
//! - Center OLED screen: real-time FFT spectrum + draggable 10-band curve + Hi-Fi rate readout
//! - Right grip: R1 Preset Cartridge cycler + A/B/X/Y Curve Buttons + Preamp Wheel + Shazam!

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::eq_widget::{EqCurvePreset, eq_graph_widget, preamp_slider};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_chip_pill, sekai_diamond,
    sekai_pill_btn,
};
use crate::spectrum::NUM_BARS;
use iced::widget::{Space, button, column, container, float, mouse_area, row, stack, text};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector,
};
use std::time::Instant;
use wibu_proto::{AudioSnapshot, EqBand, ThemePalette};

const OPEN_SECS: f32 = 0.28;
const CLOSE_SECS: f32 = 0.20;
const PAD_W: f32 = 880.0;

pub const BAND_LABELS: [&str; 10] = [
    "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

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
    ToggleBypass,
    ApplyCurve(EqCurvePreset),
    CyclePreset(i8),
    ToggleAutoEq,
    RecognizeSong,
    OpenEasyEffects,
}

pub struct EqPadState {
    pub selected_band: usize,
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
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn start_open(&mut self) {
        self.close_started = None;
        self.open_started = Some(Instant::now());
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

    pub fn has_active_anim(&self) -> bool {
        self.open_started.is_some() || self.close_started.is_some()
    }

    pub fn step_anim(&mut self, now: Instant) -> bool {
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            self.progress = ease_out_back(t, 0.78).clamp(0.0, 1.06);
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
        let ee = &audio.easyeffects;
        let dsp_active = ee.running && !ee.bypassed;
        let prog = self.progress.clamp(0.0, 1.06);
        let dim_a = 0.18 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 48.0;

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

        // Top shoulder triggers row (L1 DSP Bypass · Cartridge Banner · R1 Next Preset · Close)
        let l1 = shoulder_btn(
            if dsp_active { "L1 · DSP ON" } else { "L1 · BYPASS" },
            dsp_active,
            c,
            EqPadMsg::ToggleBypass,
        );
        let r1 = shoulder_btn("R1 · NEXT PRESET", false, c, EqPadMsg::CyclePreset(1));

        let preset_name = if ee.active_preset.is_empty() {
            "Wibu Live EQ"
        } else {
            ee.active_preset.as_str()
        };
        let cart_pill = sekai_chip_pill(
            row![
                sekai_diamond(7.0, c.accent_mint, Color::TRANSPARENT),
                text(format!("CARTRIDGE · {}", truncate_s(preset_name, 26)))
                    .font(BOLD_FONT)
                    .size(10.5)
                    .color(c.ring_white),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            Background::Color(c.chip_fill),
            11.0,
            [4, 12],
            c,
        );

        let close_btn = container(sekai_pill_btn(
            text("\u{e5cd}")
                .font(MS_FONT)
                .size(15.0)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            10.0,
            [4, 4],
            c,
            EqPadMsg::Close,
        ))
        .width(32.0);

        let top_bar = row![l1, Space::new().width(Length::Fill), cart_pill, Space::new().width(Length::Fill), r1, close_btn]
            .spacing(8)
            .align_y(Alignment::Center);

        // LEFT GRIP: D-Pad + Selected Band HUD + Auto-EQ toggle
        let dpad_btn = |cp: &'static str, msg: EqPadMsg| {
            button(
                container(text(cp).font(MS_FONT).size(18.0).color(c.ring_white))
                    .width(36.0)
                    .height(36.0)
                    .center_x(36.0)
                    .center_y(36.0),
            )
            .padding(0)
            .on_press(msg)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov {
                        c.accent_mint
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: c.ring_white,
                        width: 1.5,
                        radius: 10.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.5),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }
            })
        };

        let dpad_center = button(
            container(text("0dB").font(BOLD_FONT).size(8.8).color(c.on_accent))
                .width(36.0)
                .height(36.0)
                .center_x(36.0)
                .center_y(36.0),
        )
        .padding(0)
        .on_press(EqPadMsg::ResetSelectedBand)
        .style(move |_, _| button::Style {
            background: Some(Background::Color(c.accent_cyan)),
            border: Border {
                color: c.line,
                width: 1.4,
                radius: 10.0.into(),
            },
            ..Default::default()
        });

        let dpad = column![
            row![Space::new().width(38.0), dpad_btn("\u{e316}", EqPadMsg::NudgeSelectedGain(1.0)), Space::new().width(38.0)],
            row![
                dpad_btn("\u{e314}", EqPadMsg::StepBand(-1)),
                dpad_center,
                dpad_btn("\u{e315}", EqPadMsg::StepBand(1)),
            ]
            .spacing(2),
            row![Space::new().width(38.0), dpad_btn("\u{e313}", EqPadMsg::NudgeSelectedGain(-1.0)), Space::new().width(38.0)],
        ]
        .spacing(2)
        .align_x(Alignment::Center);

        let band_readout = container(
            column![
                text(format!("BAND {} Hz", BAND_LABELS[sel_idx]))
                    .font(BOLD_FONT)
                    .size(9.5)
                    .color(c.ink_sub),
                text(format!("{sel_gain:+.1} dB"))
                    .font(BOLD_FONT)
                    .size(16.0)
                    .color(if palette.is_dark { c.accent_mint } else { c.line }),
            ]
            .spacing(1)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([7, 8])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface_hover)),
            border: Border {
                color: c.surface_divider,
                width: 1.1,
                radius: 11.0.into(),
            },
            ..Default::default()
        });

        let aeq_on = audio.auto_eq.enabled;
        let aeq_btn = button(
            container(
                text(if aeq_on { "AUTO-EQ ON" } else { "AUTO-EQ OFF" })
                    .font(BOLD_FONT)
                    .size(9.2)
                    .color(if aeq_on { c.on_accent } else { c.ink }),
            )
            .width(Length::Fill)
            .center_x(Length::Fill),
        )
        .width(Length::Fill)
        .padding([6, 6])
        .on_press(EqPadMsg::ToggleAutoEq)
        .style(move |_, _| button::Style {
            background: Some(Background::Color(if aeq_on { c.green } else { c.surface_tile })),
            border: Border {
                color: if aeq_on { c.line } else { c.surface_divider },
                width: 1.2,
                radius: 9.0.into(),
            },
            ..Default::default()
        });

        let left_grip = container(
            column![
                text("WIBU PAD")
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(c.ink_sub),
                dpad,
                band_readout,
                aeq_btn,
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(142.0)
        .padding([12, 10])
        .style(move |_| container::Style {
            background: Some(Background::Color(mix_col(c.surface, c.accent_mint, 0.08))),
            border: Border {
                color: c.surface_divider,
                width: 1.2,
                radius: 18.0.into(),
            },
            ..Default::default()
        });

        // CENTER OLED SCREEN: FFT + 10-band EQ curve + Band Selector Strip + Preamp Bar
        let khz = (ee.sample_rate.max(44100) as f32) / 1000.0;
        let fmt = if ee.sample_format.is_empty() {
            "32f"
        } else {
            ee.sample_format.as_str()
        };
        let screen_hdr = row![
            sekai_diamond(
                7.0,
                if dsp_active { c.green } else { c.coral },
                Color::TRANSPARENT,
            ),
            text("LIVE 2048-PT PIPEWIRE FFT + 10-BAND DSP")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ring_white),
            Space::new().width(Length::Fill),
            text(format!("{khz:.1}kHz · {fmt}"))
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.accent_mint),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let graph = eq_graph_widget(
            bands.clone(),
            !dsp_active,
            *bars,
            *peaks,
            c,
            EqPadMsg::SetBand,
        );

        let mut band_tabs = row![].spacing(3).width(Length::Fill);
        for (i, lbl) in BAND_LABELS.iter().enumerate() {
            let act = i == sel_idx;
            band_tabs = band_tabs.push(
                button(
                    container(
                        text(*lbl)
                            .font(BOLD_FONT)
                            .size(8.6)
                            .color(if act { c.on_accent } else { c.ring_white }),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                )
                .width(Length::Fill)
                .padding([3, 2])
                .on_press(EqPadMsg::SelectBand(i))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if act {
                        c.accent_mint
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if act { c.ring_white } else { Color::TRANSPARENT },
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        let preamp_row = row![
            text("PREAMP")
                .font(BOLD_FONT)
                .size(9.2)
                .color(c.ink_sub)
                .width(50.0),
            preamp_slider(ee.input_gain, c, EqPadMsg::SetPreamp),
            text(format!("{:+.1} dB", ee.input_gain))
                .font(BOLD_FONT)
                .size(10.0)
                .color(c.ring_white)
                .width(52.0)
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let oled_screen = container(
            column![screen_hdr, graph, band_tabs, preamp_row]
                .spacing(7),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(8, 17, 20))),
            border: Border {
                color: c.ring_white,
                width: 2.0,
                radius: 16.0.into(),
            },
            ..Default::default()
        });

        // RIGHT GRIP: A/B/X/Y Curve Buttons + Preset Prev/Next + Shazam + EasyEffects GUI
        let face_btn = |letter: &'static str, lbl: &'static str, col: Color, curve: EqCurvePreset| {
            let active = curve.matches_bands(&ee.bands, ee.input_gain);
            button(
                column![
                    text(letter)
                        .font(BOLD_FONT)
                        .size(12.0)
                        .color(if active { c.on_accent } else { col }),
                    text(lbl)
                        .font(BOLD_FONT)
                        .size(8.2)
                        .color(if active { c.on_accent } else { c.ring_white }),
                ]
                .spacing(1)
                .align_x(Alignment::Center),
            )
            .width(58.0)
            .height(48.0)
            .padding(2)
            .on_press(EqPadMsg::ApplyCurve(curve))
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if active {
                        col
                    } else if hov {
                        mix_col(c.chip_fill, col, 0.30)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if active { c.ring_white } else { col },
                        width: 1.6,
                        radius: 14.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.5),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }
            })
        };

        let abxy = column![
            row![
                face_btn("Y", "Flat", c.accent_mint, EqCurvePreset::Flat),
                face_btn("X", "Bass+", c.pink, EqCurvePreset::BassBoost),
            ]
            .spacing(6),
            row![
                face_btn("B", "Vocal", c.yellow, EqCurvePreset::Vocal),
                face_btn("A", "V-Pop", c.accent_cyan, EqCurvePreset::VShape),
            ]
            .spacing(6),
        ]
        .spacing(6)
        .align_x(Alignment::Center);

        let cart_nav = row![
            button(text("◀").font(BOLD_FONT).size(11.0).color(c.ink))
                .padding([5, 10])
                .on_press(EqPadMsg::CyclePreset(-1))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(c.surface_tile)),
                    border: Border { color: c.surface_divider, width: 1.0, radius: 8.0.into() },
                    ..Default::default()
                }),
            button(text("Preset").font(BOLD_FONT).size(9.5).color(c.ink))
                .width(Length::Fill)
                .padding([5, 4])
                .on_press(EqPadMsg::OpenEasyEffects)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(c.surface_tile)),
                    border: Border { color: c.surface_divider, width: 1.0, radius: 8.0.into() },
                    ..Default::default()
                }),
            button(text("▶").font(BOLD_FONT).size(11.0).color(c.ink))
                .padding([5, 10])
                .on_press(EqPadMsg::CyclePreset(1))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(c.surface_tile)),
                    border: Border { color: c.surface_divider, width: 1.0, radius: 8.0.into() },
                    ..Default::default()
                }),
        ]
        .spacing(4)
        .width(Length::Fill);

        let shazam_btn = button(
            container(
                row![
                    text("\u{e428}")
                        .font(MS_FONT)
                        .size(14.0)
                        .color(if shazam_busy { c.on_accent } else { c.accent_mint }),
                    text(if shazam_busy { "Listening..." } else { "Shazam" })
                        .font(BOLD_FONT)
                        .size(9.5)
                        .color(if shazam_busy { c.on_accent } else { c.ink }),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .center_x(Length::Fill),
        )
        .width(Length::Fill)
        .padding([6, 6])
        .on_press(EqPadMsg::RecognizeSong)
        .style(move |_, _| button::Style {
            background: Some(Background::Color(if shazam_busy {
                c.accent_mint
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if shazam_busy { c.line } else { c.surface_divider },
                width: 1.2,
                radius: 9.0.into(),
            },
            ..Default::default()
        });

        let right_grip = container(
            column![
                text("CURVES")
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(c.ink_sub),
                abxy,
                cart_nav,
                shazam_btn,
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(150.0)
        .padding([12, 10])
        .style(move |_| container::Style {
            background: Some(Background::Color(mix_col(c.surface, c.accent_cyan, 0.08))),
            border: Border {
                color: c.surface_divider,
                width: 1.2,
                radius: 18.0.into(),
            },
            ..Default::default()
        });

        let main_deck = row![left_grip, oled_screen, right_grip]
            .spacing(12)
            .align_y(Alignment::Center);

        let footer = row![
            sekai_diamond(6.0, c.accent_mint, Color::TRANSPARENT),
            text("←/→ Pilih Band · ↑/↓ Gain ±1 dB · Space: DSP Bypass · Drag kurva langsung · Esc: Tutup")
                .font(MED_FONT)
                .size(10.0)
                .color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Handheld Console Double-Outlined Chassis
        let chassis = container(
            container(
                column![top_bar, main_deck, footer]
                    .spacing(10),
            )
            .width(PAD_W)
            .padding([14, 16])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface)),
                border: Border {
                    color: c.ring_white,
                    width: 2.2,
                    radius: 26.0.into(),
                },
                ..Default::default()
            }),
        )
        .padding(3)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.line)),
            border: Border {
                color: c.line,
                width: 2.0,
                radius: 29.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 7.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        });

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
            container(mouse_area(chassis).on_press(EqPadMsg::Noop))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding(Padding::from(16)),
        )
        .translate(move |_, _| Vector::new(0.0, y_off));

        stack![dismiss_bg, fg]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

fn shoulder_btn<'a>(
    label: &'static str,
    active: bool,
    c: SekaiPalette,
    msg: EqPadMsg,
) -> Element<'a, EqPadMsg> {
    button(
        text(label)
            .font(BOLD_FONT)
            .size(9.8)
            .color(if active { c.on_accent } else { c.ink }),
    )
    .padding([5, 12])
    .on_press(msg)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if active {
                c.accent_mint
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.24)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if active { c.line } else { c.surface_divider },
                width: 1.3,
                radius: 12.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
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
}
