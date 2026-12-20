use crate::theme::hex_color;
use iced::widget::operation::focus;
use iced::widget::{
    Id as WidgetId, Space, button, column, container, float, row, text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Gradient, Length, Radians, Shadow, Task, Vector,
};
use std::time::Instant;
use wibu_proto::{PolkitPromptInfo, ThemePalette};

pub const POLKIT_SZ: (u32, u32) = (520, 360);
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
            y_offset: -28.0,
            shake_x: 0.0,
            open_started: None,
            shake_started: None,
        }
    }

    pub fn set_prompt(&mut self, info: Option<PolkitPromptInfo>) -> bool {
        let was_failed = self.info.as_ref().map(|i| i.failed).unwrap_or(false);
        let is_new = self.info.is_none() && info.is_some();
        let now_failed = info.as_ref().map(|i| i.failed).unwrap_or(false);
        if is_new {
            self.password.clear();
            self.y_offset = -30.0;
            self.open_started = Some(Instant::now());
        }
        if now_failed && !was_failed {
            self.password.clear();
            self.shake_started = Some(Instant::now());
        }
        self.info = info;
        self.info.is_some()
    }

    pub fn focus_input<M: 'static>() -> Task<M> {
        focus(WidgetId::new(PW_INPUT_ID))
    }

    pub fn has_active_animation(&self) -> bool {
        self.open_started.is_some() || self.shake_started.is_some()
    }

    pub fn step_animation(&mut self, now: Instant) {
        if let Some(t0) = self.open_started {
            let p = (now.saturating_duration_since(t0).as_secs_f32() / 0.28).clamp(0.0, 1.0);
            let inv = p - 1.0;
            let k = 1.0 + 1.55 * inv.powi(3) + 0.55 * inv.powi(2);
            self.y_offset = (1.0 - k) * -32.0;
            if p >= 1.0 {
                self.open_started = None;
                self.y_offset = 0.0;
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
    }

    pub fn view<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, PolkitMsg> {
        let Some(info) = &self.info else {
            return Space::new().into();
        };
        let rim = hex_color(&palette.sticker_border);
        let shadow_col = hex_color(&palette.sticker_shadow);
        let deep = hex_color(&palette.deep);
        let primary_cont = hex_color(&palette.primary_cont);
        let primary = hex_color(&palette.primary);
        let accent_hi = hex_color(&palette.light_accent);
        let on_primary = hex_color(&palette.on_primary);
        let white = hex_color(&palette.light_surface);
        let fg = hex_color(&palette.fg);
        let red = hex_color(&palette.red);
        let term_bg = mix(hex_color(&palette.bg), deep, 0.25);

        let lock_badge = container(
            text("\u{e897}")
                .font(MS_FONT)
                .size(22.0)
                .color(on_primary),
        )
        .width(44.0)
        .height(44.0)
        .center_x(44.0)
        .center_y(44.0)
        .style(move |_| container::Style {
            background: Some(v_grad(accent_hi, primary)),
            border: Border {
                color: white,
                width: 2.0,
                radius: 14.0.into(),
            },
            shadow: Shadow {
                color: shadow_col,
                offset: Vector::new(0.0, 3.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        });

        let user_pill = container(
            text(format!("@{}", info.user))
                .size(10.5)
                .font(BOLD_FONT)
                .color(on_primary),
        )
        .padding([3, 10])
        .style(move |_| container::Style {
            background: Some(Background::Color(accent_hi)),
            border: Border {
                color: rim,
                width: 1.4,
                radius: 999.0.into(),
            },
            ..Default::default()
        });

        let header = row![
            lock_badge,
            column![
                row![
                    text("Authentication Required")
                        .size(16.0)
                        .font(BOLD_FONT)
                        .color(white),
                    Space::new().width(Length::Fill),
                    user_pill,
                ]
                .align_y(Alignment::Center),
                text(info.message.as_str())
                    .size(12.0)
                    .font(MED_FONT)
                    .color(Color { a: 0.86, ..fg }),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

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
            .padding([10, 14])
            .size(13.5)
            .style(move |_, _| text_input::Style {
                background: Background::Color(term_bg),
                border: Border {
                    color: if info.failed { red } else { primary },
                    width: 2.0,
                    radius: 13.0.into(),
                },
                icon: primary,
                placeholder: mix(fg, term_bg, 0.55),
                value: white,
                selection: Color { a: 0.35, ..primary },
            });

        let mut content = column![header, pw_input].spacing(14).width(Length::Fill);

        if info.failed && !info.error.is_empty() {
            content = content.push(
                container(
                    row![
                        text("\u{e002}").font(MS_FONT).size(15.0).color(deep),
                        text(info.error.as_str()).size(11.5).font(BOLD_FONT).color(deep),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(red)),
                    border: Border {
                        color: white,
                        width: 1.5,
                        radius: 11.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        let cancel_btn = button(
            container(text("Cancel").size(12.5).font(BOLD_FONT).color(white))
                .width(116.0)
                .center_x(116.0),
        )
        .padding([9, 14])
        .on_press(PolkitMsg::Cancel)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if matches!(st, button::Status::Hovered) {
                Color::from_rgba(1.0, 1.0, 1.0, 0.16)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.08)
            })),
            border: Border {
                color: Color { a: 0.45, ..primary },
                width: 1.6,
                radius: 13.0.into(),
            },
            text_color: white,
            ..Default::default()
        });

        let unlock_btn = button(
            container(
                text(if info.busy { "Checking..." } else { "Unlock" })
                    .size(12.5)
                    .font(BOLD_FONT)
                    .color(on_primary),
            )
            .width(126.0)
            .center_x(126.0),
        )
        .padding([9, 14])
        .on_press(PolkitMsg::Submit)
        .style(move |_, st| button::Style {
            background: Some(if matches!(st, button::Status::Hovered) {
                v_grad(white, accent_hi)
            } else {
                v_grad(accent_hi, primary)
            }),
            border: Border {
                color: white,
                width: 1.8,
                radius: 13.0.into(),
            },
            shadow: Shadow {
                color: shadow_col,
                offset: Vector::new(0.0, 3.0),
                blur_radius: 0.0,
            },
            text_color: on_primary,
            ..Default::default()
        });

        content = content.push(
            row![Space::new().width(Length::Fill), cancel_btn, unlock_btn]
                .spacing(10)
                .align_y(Alignment::Center),
        );

        let card_inner = container(content)
            .padding(20)
            .width(460.0)
            .style(move |_| container::Style {
                background: Some(v_grad(mix(primary_cont, deep, 0.42), deep)),
                border: Border {
                    color: Color { a: 0.45, ..accent_hi },
                    width: 1.4,
                    radius: 21.0.into(),
                },
                ..Default::default()
            });

        let card = container(card_inner)
            .padding(4.5)
            .style(move |_| container::Style {
                background: Some(Background::Color(white)),
                border: Border {
                    color: rim,
                    width: 3.0,
                    radius: 26.0.into(),
                },
                shadow: Shadow {
                    color: shadow_col,
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let sx = self.shake_x;
        let dy = self.y_offset;
        let centered = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill);

        if sx.abs() > 0.1 || dy.abs() > 0.1 {
            float(centered)
                .translate(move |_, _| Vector::new(sx, dy))
                .into()
        } else {
            centered.into()
        }
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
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
