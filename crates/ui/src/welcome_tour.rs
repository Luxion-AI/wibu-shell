//! Wave I — Interactive Welcome Tour / Onboarding UI (`Mod+Alt+W` / `wibu-ctl ui welcome`).
//!
//! 5-slide Dark-Enamel SekaiPop walkthrough introducing Wibu-Shell's native Rust 144Hz
//! Wayland experience, complete with live interactive quick-actions on each slide.

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_diamond,
    sekai_pill_btn, sekai_plate, sticker_text,
};
use iced::widget::{Space, button, column, container, float, mouse_area, row, stack, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Vector};
use std::time::Instant;
use wibu_proto::ThemePalette;

const OPEN_SECS: f32 = 0.28;
const CLOSE_SECS: f32 = 0.20;
const CARD_W: f32 = 650.0;
pub const TOTAL_SLIDES: usize = 5;

#[derive(Debug, Clone)]
pub enum WelcomeMsg {
    Noop,
    Close,
    Finish,
    Next,
    Prev,
    Goto(usize),
    SetThemeMode(String),
    OpenWallpaperStudio,
    OpenEqPad,
    OpenDesktopEdit,
    OpenSysMonitor,
}

pub struct WelcomeTourState {
    pub slide: usize,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for WelcomeTourState {
    fn default() -> Self {
        Self::new()
    }
}

impl WelcomeTourState {
    pub fn new() -> Self {
        Self {
            slide: 0,
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn start_open(&mut self) {
        self.slide = 0;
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

    pub fn next_slide(&mut self) {
        if self.slide + 1 < TOTAL_SLIDES {
            self.slide += 1;
        }
    }

    pub fn prev_slide(&mut self) {
        self.slide = self.slide.saturating_sub(1);
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, WelcomeMsg> {
        let c = SekaiPalette::from_theme(palette);
        let prog = self.progress.clamp(0.0, 1.05);
        let dim_a = 0.22 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 38.0;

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
            WelcomeMsg::Close,
        ))
        .width(32.0);

        let slide_tag = format!("TUR {} / {}", self.slide + 1, TOTAL_SLIDES);
        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(7.5, c.on_accent, Color::TRANSPARENT),
                        text(slide_tag)
                            .font(BOLD_FONT)
                            .size(9.8)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        "Wibu-Shell",
                        21.0,
                        156.0,
                        30.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                close_btn,
            ]
            .spacing(8)
            .padding([8, 12])
            .align_y(Alignment::Center)
            .into(),
            68.0,
            c.accent_mint,
            c.accent_cyan,
            16.0,
            c,
        );

        let slide_body = match self.slide {
            0 => slide_card(
                "\u{e88a}",
                "Selamat Datang di Wibu-Shell",
                "Desktop shell Wayland 100% Native Rust + Iced yang berjalan mulus di 144Hz VSync, hemat RAM (~58 MB idle), dan tanpa bangun dGPU NVIDIA saat idle.",
                vec![
                    ("Tema Adaptif", "Matugen wallpaper + 6 Unit Project SEKAI + Monochrome + Custom 5-Swatch"),
                    ("3 Mode Kontras", "Ganti live antara Dark, Darker OLED, dan Light Mode kapan saja"),
                    ("Transisi 144Hz", "Efek wipe Iris, Star, Ring, dan Blocks otomatis saat ganti tema/wallpaper"),
                ],
                row![
                    action_btn("Dark", palette.theme_mode == "dark", c, WelcomeMsg::SetThemeMode("dark".into())),
                    action_btn("Darker", palette.theme_mode == "darker", c, WelcomeMsg::SetThemeMode("darker".into())),
                    action_btn("Light", palette.theme_mode == "light", c, WelcomeMsg::SetThemeMode("light".into())),
                    Space::new().width(Length::Fill),
                    action_btn("Buka Tema & Wallpaper", true, c, WelcomeMsg::OpenWallpaperStudio),
                ]
                .spacing(6)
                .into(),
                c,
            ),
            1 => slide_card(
                "\u{e5c3}",
                "Launcher, Dock & Visual Alt+Tab",
                "Navigasi super cepat lintas aplikasi, jendela, dan workspace Niri hanya dari keyboard atau tepi layar.",
                vec![
                    ("Mod + Space", "2.5D ROG Phone Omni-Launcher (App, Kalkulator, Konversi, Terjemahan, Emoji)"),
                    ("Alt + Tab", "Visual Window Switcher MRU dengan ikon asli, badge workspace, dan tutup cepat"),
                    ("Side Dock", "Dock samping adaptif + Quick Files browser, Wibu Shelf (Copy URI), & Pomodoro"),
                ],
                row![
                    hint_pill("Mod+Space · Launcher", c),
                    hint_pill("Alt+Tab · Switcher", c),
                    hint_pill("Mod+M · WibuPhone OS", c),
                ]
                .spacing(6)
                .into(),
                c,
            ),
            2 => slide_card(
                "\u{e029}",
                "Audiophile Studio & ROG Ally Wibu Pad",
                "Kontrol penuh EasyEffects 10-band EQ + PipeWire 2048-pt FFT spectrum dalam balutan konsol handheld ASUS ROG Ally interaktif.",
                vec![
                    ("Mod + Alt + Q", "Buka ROG Ally Wibu Pad (Obsidian di Dark, Moonlight White di Light Mode)"),
                    ("Gamepad Fisik", "Colok stik Xbox/PS/Ally untuk geser band EQ, preamp, & ganti preset langsung"),
                    ("Live Karaoke", "Lirik word-by-word sinkron (LRCLIB, NetEase YRC, Kugou, QQ, & .lrc lokal)"),
                ],
                row![
                    hint_pill("Mod+Alt+L · Floating Lyrics", c),
                    Space::new().width(Length::Fill),
                    action_btn("Coba ROG Ally Wibu Pad", true, c, WelcomeMsg::OpenEqPad),
                ]
                .spacing(6)
                .into(),
                c,
            ),
            3 => slide_card(
                "\u{e43f}",
                "Produktivitas & Capture Pro",
                "Peralatan harian lengkap bawaan shell — tanpa perlu install puluhan utility terpisah.",
                vec![
                    ("Mod + V / Mod + .", "Clipboard Studio (riwayat teks & gambar + auto-paste) & Emoji/Kaomoji Picker"),
                    ("Mod + /", "Keybind Cheatsheet live Niri dengan mode Daftar & Keyboard Visual QWERTY"),
                    ("Mod + P / Mod + Alt + P", "Screenshot Region (Copy, Save, Annotate, OCR, QR, Google Lens) & Zoom Loupe Color Picker"),
                ],
                row![
                    hint_pill("Mod+V · Clipboard", c),
                    hint_pill("Mod+/ · Keybinds", c),
                    hint_pill("Mod+Alt+P · Loupe Picker", c),
                ]
                .spacing(6)
                .into(),
                c,
            ),
            _ => slide_card(
                "\u{e871}",
                "Desktop Widgets, Display & Telemetry",
                "Personalisasi wallpaper dengan 9 widget interaktif yang otomatis tidur 0% CPU saat kamu bekerja, plus monitor sistem & display manager.",
                vec![
                    ("Mod + Alt + E", "Edit Desktop Mode (Clock, Calendar+Events, Photo Polaroid, Palette, 6-Mode FFT Visualizer)"),
                    ("Mod + Shift + Esc", "Mini System Monitor & Task Manager (sparkline 60d + safe End/Kill proses)"),
                    ("Mod + A / Settings", "Control Hub 4-tab (Wi-Fi, Bluetooth, Fan/RGB) + Display & Output Manager (144Hz/VRR)"),
                ],
                row![
                    action_btn("Edit Desktop Widgets", false, c, WelcomeMsg::OpenDesktopEdit),
                    action_btn("Buka System Monitor", true, c, WelcomeMsg::OpenSysMonitor),
                ]
                .spacing(8)
                .into(),
                c,
            ),
        };

        // Progress dots
        let mut dots = row![].spacing(6).align_y(Alignment::Center);
        for i in 0..TOTAL_SLIDES {
            let act = i == self.slide;
            dots = dots.push(
                button(Space::new().width(if act { 22.0 } else { 9.0 }).height(9.0))
                    .padding(0)
                    .on_press(WelcomeMsg::Goto(i))
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(if act {
                            c.accent_mint
                        } else {
                            c.surface_tile
                        })),
                        border: Border {
                            color: if act { c.line } else { c.surface_divider },
                            width: 1.0,
                            radius: 5.0.into(),
                        },
                        ..Default::default()
                    }),
            );
        }

        let is_last = self.slide + 1 >= TOTAL_SLIDES;
        let nav_row = row![
            dots,
            Space::new().width(Length::Fill),
            action_btn(
                "Sebelumnya",
                false,
                c,
                if self.slide > 0 {
                    WelcomeMsg::Prev
                } else {
                    WelcomeMsg::Noop
                },
            ),
            action_btn(
                if is_last { "Selesai & Mulai" } else { "Lanjut" },
                true,
                c,
                if is_last {
                    WelcomeMsg::Finish
                } else {
                    WelcomeMsg::Next
                },
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let card = sekai_card(
            column![header, slide_body, nav_row].spacing(12).into(),
            CARD_W,
            14,
            c,
        );

        let dismiss_bg = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                    ..Default::default()
                }
            }),
        )
        .on_press(WelcomeMsg::Close)
        .on_right_press(WelcomeMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(WelcomeMsg::Noop))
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

fn slide_card<'a>(
    icon: &'static str,
    title: &'static str,
    lead: &'static str,
    bullets: Vec<(&'static str, &'static str)>,
    actions: Element<'a, WelcomeMsg>,
    c: SekaiPalette,
) -> Element<'a, WelcomeMsg> {
    let hero = row![
        container(text(icon).font(MS_FONT).size(26.0).color(c.on_accent))
            .width(48.0)
            .height(48.0)
            .center_x(48.0)
            .center_y(48.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.accent_mint)),
                border: Border {
                    color: c.line,
                    width: 1.6,
                    radius: 14.0.into(),
                },
                ..Default::default()
            }),
        column![
            text(title).font(BOLD_FONT).size(15.5).color(c.ink),
            text(lead).font(MED_FONT).size(11.0).color(c.ink_sub),
        ]
        .spacing(3)
        .width(Length::Fill),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut list = column![].spacing(6).width(Length::Fill);
    for (k, desc) in bullets {
        list = list.push(
            container(
                row![
                    container(
                        text(k).font(BOLD_FONT).size(10.0).color(c.on_accent),
                    )
                    .padding([3, 9])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.accent_cyan)),
                        border: Border {
                            color: c.line,
                            width: 1.1,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }),
                    text(desc)
                        .font(MED_FONT)
                        .size(10.8)
                        .color(c.ink)
                        .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.30,
                        ..c.surface_divider
                    },
                    width: 1.0,
                    radius: 11.0.into(),
                },
                ..Default::default()
            }),
        );
    }

    column![hero, list, actions].spacing(10).into()
}

fn action_btn<'a>(
    label: &'static str,
    primary: bool,
    c: SekaiPalette,
    msg: WelcomeMsg,
) -> Element<'a, WelcomeMsg> {
    button(
        text(label)
            .font(BOLD_FONT)
            .size(10.5)
            .color(if primary { c.on_accent } else { c.ink }),
    )
    .padding([6, 13])
    .on_press(msg)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if primary {
                c.accent_mint
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.22)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if primary { c.line } else { c.surface_divider },
                width: if primary { 1.4 } else { 1.0 },
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn hint_pill<'a>(label: &'static str, c: SekaiPalette) -> Element<'a, WelcomeMsg> {
    container(text(label).font(BOLD_FONT).size(9.5).color(c.ink_sub))
        .padding([5, 9])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface_tile)),
            border: Border {
                color: c.surface_divider,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_slides_clamp_cleanly_at_bounds() {
        let mut st = WelcomeTourState::new();
        assert_eq!(st.slide, 0);
        st.prev_slide();
        assert_eq!(st.slide, 0);
        for _ in 0..10 {
            st.next_slide();
        }
        assert_eq!(st.slide, TOTAL_SLIDES - 1);
        st.start_open();
        assert_eq!(st.slide, 0);
        assert!(st.has_active_anim());
    }
}
