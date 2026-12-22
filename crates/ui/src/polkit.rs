use crate::sekai::{
    SekaiPalette, mix_col, sekai_card, sekai_chip_pill, sekai_diamond, sekai_keycap,
    sekai_pill_btn, sekai_plate, v_grad,
};
use iced::widget::operation::focus;
use iced::widget::{Id as WidgetId, Space, column, container, float, row, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Task, Vector};
use std::time::Instant;
use wibu_proto::{PolkitPromptInfo, ThemePalette};

pub const POLKIT_SZ: (u32, u32) = (540, 380);
const PW_INPUT_ID: &str = "wibu_polkit_pw";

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

const MED_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Google Sans Flex"),
    weight: iced::font::Weight::Bold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

#[derive(Debug, Clone)]
pub enum PolkitMsg {
    InputChanged(String),
    Submit,
    Cancel,
}

pub struct PolkitUiState {
    pub info: Option<PolkitPromptInfo>,
    pub password: String,
    pub y_offset: f32,
    pub shake_x: f32,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    shake_started: Option<Instant>,
}

impl Default for PolkitUiState {
    fn default() -> Self {
        Self::new()
    }
}

impl PolkitUiState {
    pub fn new() -> Self {
        Self {
            info: None,
            password: String::new(),
            y_offset: -32.0,
            shake_x: 0.0,
            open_started: None,
            close_started: None,
            shake_started: None,
        }
    }

    pub fn set_prompt(&mut self, info: Option<PolkitPromptInfo>) -> bool {
        let was_failed = self.info.as_ref().map(|i| i.failed).unwrap_or(false);
        let is_new = (self.info.is_none() || self.close_started.is_some()) && info.is_some();
        let now_failed = info.as_ref().map(|i| i.failed).unwrap_or(false);
        if is_new {
            self.password.clear();
            self.y_offset = -36.0;
            self.close_started = None;
            self.open_started = Some(Instant::now());
        }
        if now_failed && !was_failed {
            self.password.clear();
            self.shake_started = Some(Instant::now());
        }
        if info.is_none() {
            self.open_started = None;
            self.close_started = None;
        }
        self.info = info;
        self.info.is_some()
    }

    pub fn start_close_animation(&mut self) -> bool {
        if self.close_started.is_some() || self.info.is_none() {
            return false;
        }
        self.open_started = None;
        self.close_started = Some(Instant::now());
        true
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn focus_input<M: 'static>() -> Task<M> {
        focus(WidgetId::new(PW_INPUT_ID))
    }

    pub fn has_active_animation(&self) -> bool {
        self.open_started.is_some()
            || self.close_started.is_some()
            || self.shake_started.is_some()
    }

    /// Returns `true` when close animation finishes and caller should hide the layer surface.
    pub fn step_animation(&mut self, now: Instant) -> bool {
        let mut finished_close = false;
        if let Some(t0) = self.open_started {
            let p = (now.saturating_duration_since(t0).as_secs_f32() / 0.30).clamp(0.0, 1.0);
            let k = crate::anim::ease_out_back(p, 1.15);
            self.y_offset = (1.0 - k) * -36.0;
            if p >= 1.0 {
                self.open_started = None;
                self.y_offset = 0.0;
            }
        } else if let Some(t0) = self.close_started {
            let p = (now.saturating_duration_since(t0).as_secs_f32() / 0.20).clamp(0.0, 1.0);
            let k = crate::anim::ease_in_cubic(p);
            self.y_offset = k * -48.0;
            if p >= 1.0 {
                self.close_started = None;
                finished_close = true;
            }
        }
        if let Some(t0) = self.shake_started {
            let p = (now.saturating_duration_since(t0).as_secs_f32() / 0.32).clamp(0.0, 1.0);
            self.shake_x = (p * std::f32::consts::TAU * 3.0).sin() * (1.0 - p) * 12.0;
            if p >= 1.0 {
                self.shake_started = None;
                self.shake_x = 0.0;
            }
        }
        finished_close
    }

    pub fn view<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, PolkitMsg> {
        let Some(info) = &self.info else {
            return Space::new().into();
        };
        let c = SekaiPalette::from_theme(palette);

        let lock_badge = sekai_chip_pill(
            text("\u{e897}")
                .font(MS_FONT)
                .size(22.0)
                .color(c.accent_mint)
                .into(),
            Background::Color(c.chip_fill),
            14.0,
            [9, 10],
            c,
        );

        let user_pill = sekai_chip_pill(
            text(format!("@{}", info.user))
                .size(10.5)
                .font(BOLD_FONT)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            11.0,
            [3, 10],
            c,
        );

        // SekaiPlate Hero Header (halftone dots + 2 slanted light bands!)
        let header_plate = sekai_plate(
            row![
                lock_badge,
                column![
                    row![
                        sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                        text("Authentication Required")
                            .size(16.0)
                            .font(BOLD_FONT)
                            .color(c.on_accent),
                        Space::new().width(Length::Fill),
                        user_pill,
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                    text(info.message.as_str())
                        .size(11.8)
                        .font(MED_FONT)
                        .color(Color { a: 0.84, ..c.on_accent }),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(12)
            .padding([10, 14])
            .align_y(Alignment::Center)
            .into(),
            96.0,
            if info.failed {
                mix_col(c.pink, Color::WHITE, 0.18)
            } else {
                c.accent_mint
            },
            if info.failed { c.coral } else { c.accent_cyan },
            16.0,
            c,
        );

        let pw_label = if info.prompt.is_empty() {
            "Password"
        } else {
            &info.prompt
        };
        let pw_input = text_input(pw_label, &self.password)
            .id(WidgetId::new(PW_INPUT_ID))
            .secure(!info.echo_on)
            .on_input(PolkitMsg::InputChanged)
            .on_submit(PolkitMsg::Submit)
            .padding([11, 14])
            .size(14.0)
            .style(move |_, _| text_input::Style {
                background: Background::Color(c.surface_hover),
                border: Border {
                    color: if info.failed { c.coral } else { c.ring_white },
                    width: 2.0,
                    radius: 13.0.into(),
                },
                icon: c.accent_mint,
                placeholder: c.ink_sub,
                value: c.ink,
                selection: Color {
                    a: 0.35,
                    ..c.accent_cyan
                },
            });

        let mut content = column![header_plate, pw_input]
            .spacing(13)
            .width(Length::Fill);

        if info.failed && !info.error.is_empty() {
            content = content.push(
                container(
                    row![
                        text("\u{e002}")
                            .font(MS_FONT)
                            .size(16.0)
                            .color(c.on_accent),
                        text(info.error.as_str())
                            .size(11.5)
                            .font(BOLD_FONT)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.coral)),
                    border: Border {
                        color: c.line,
                        width: 1.8,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        let cancel_btn = container(sekai_pill_btn(
            row![
                text("Cancel").size(13.0).font(BOLD_FONT).color(c.ring_white),
                sekai_keycap("ESC", c),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            Background::Color(c.chip_fill),
            13.0,
            [7, 11],
            c,
            PolkitMsg::Cancel,
        ))
        .width(134.0);

        let unlock_btn = container(sekai_pill_btn(
            row![
                text(if info.busy { "Checking…" } else { "Unlock" })
                    .size(13.0)
                    .font(BOLD_FONT)
                    .color(c.on_accent),
                sekai_keycap("ENTER", c),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            v_grad(c.accent_mint, c.accent_cyan),
            13.0,
            [7, 11],
            c,
            PolkitMsg::Submit,
        ))
        .width(136.0);

        content = content.push(
            row![Space::new().width(Length::Fill), cancel_btn, unlock_btn]
                .spacing(10)
                .align_y(Alignment::Center),
        );

        let card = sekai_card(content.into(), 480.0, 16, c);

        let sx = self.shake_x;
        let dy = self.y_offset;
        let centered = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill);

        float(centered)
            .translate(move |_, _| Vector::new(sx, dy))
            .into()
    }
}
