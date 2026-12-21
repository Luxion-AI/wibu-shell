//! Native Wallpaper & Matugen Theme Studio (`wibu-ctl ui wallpapers` / Top Bar / Hub).
//! Dark-Enamel SekaiPop overlay with cached PNG thumbnails, 7 Matugen schemes, contrast presets,
//! live 6-swatch palette bar, and optional Wallpaper-Synced RGB Keyboard toggle.

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_pill_btn, sekai_plate, sticker_text,
};
use crate::theme::hex_color;
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, row, scrollable, stack, text,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Vector};
use std::collections::HashMap;
use std::time::Instant;
use wibu_proto::{ThemePalette, WallpaperStudioSnapshot};

const OPEN_SECS: f32 = 0.28;
const CLOSE_SECS: f32 = 0.20;
const CARD_W: f32 = 640.0;

pub const MATUGEN_SCHEMES: &[(&str, &str)] = &[
    ("scheme-tonal-spot", "Tonal"),
    ("scheme-vibrant", "Vibrant"),
    ("scheme-expressive", "Express"),
    ("scheme-fidelity", "Fidelity"),
    ("scheme-fruit-salad", "Pastel"),
    ("scheme-rainbow", "Rainbow"),
    ("scheme-monochrome", "Mono"),
];

pub const CONTRAST_LEVELS: &[(f32, &str)] = &[
    (-0.30, "Soft"),
    (0.00, "Normal"),
    (0.40, "Crisp"),
    (0.80, "Max"),
];

#[derive(Debug, Clone)]
pub enum WallStudioMsg {
    Noop,
    Close,
    Refresh,
    Random,
    ApplyWallpaper(String),
    SetScheme(String),
    SetContrast(f32),
    ToggleRgbSync,
}

pub struct WallpaperStudioState {
    pub snapshot: WallpaperStudioSnapshot,
    pub busy: bool,
    thumbs: HashMap<String, image::Handle>,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for WallpaperStudioState {
    fn default() -> Self {
        Self::new()
    }
}

impl WallpaperStudioState {
    pub fn new() -> Self {
        Self {
            snapshot: WallpaperStudioSnapshot::default(),
            busy: false,
            thumbs: HashMap::new(),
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
            self.progress = ease_out_back(t, 0.72).clamp(0.0, 1.06);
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
                self.free_thumbs();
                return true;
            }
        }
        false
    }

    pub fn free_thumbs(&mut self) {
        self.thumbs.clear();
    }

    pub fn set_snapshot(&mut self, snap: WallpaperStudioSnapshot) {
        let mut next = HashMap::new();
        for item in &snap.items {
            if let Some(tp) = &item.thumb_path {
                if let Some(old) = self.thumbs.remove(tp) {
                    next.insert(tp.clone(), old);
                } else if std::path::Path::new(tp).is_file() {
                    next.insert(tp.clone(), image::Handle::from_path(tp));
                }
            }
        }
        self.thumbs = next;
        self.snapshot = snap;
        self.busy = false;
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, WallStudioMsg> {
        let c = SekaiPalette::from_theme(palette);
        let prog = self.progress.clamp(0.0, 1.06);
        let dim_a = 0.14 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 40.0;

        let icon_btn = |cp: &'static str, fg: Color, msg: WallStudioMsg| {
            container(sekai_pill_btn(
                text(cp).font(MS_FONT).size(16.0).color(fg).into(),
                Background::Color(c.chip_fill),
                11.0,
                [4, 4],
                c,
                msg,
            ))
            .width(34.0)
        };

        let rand_pill = container(sekai_pill_btn(
            row![
                text("\u{e043}")
                    .font(MS_FONT)
                    .size(14.0)
                    .color(c.on_accent),
                text("RANDOM")
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(c.on_accent),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            Background::Color(c.accent_mint),
            11.0,
            [5, 10],
            c,
            WallStudioMsg::Random,
        ))
        .width(Length::Shrink);

        let count_lbl = format!("{} walls", self.snapshot.items.len());
        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                        text("WALLPAPER & THEME STUDIO")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        count_lbl,
                        22.0,
                        150.0,
                        32.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                rand_pill,
                icon_btn("\u{e5d5}", c.ring_white, WallStudioMsg::Refresh),
                icon_btn("\u{e5cd}", c.ring_white, WallStudioMsg::Close),
            ]
            .spacing(6)
            .padding([8, 12])
            .align_y(Alignment::Center)
            .into(),
            72.0,
            c.accent_mint,
            c.accent_cyan,
            16.0,
            c,
        );

        // Wallpaper Gallery Grid (3 columns, scrollbar hidden)
        let gallery: Element<'a, WallStudioMsg> = if self.snapshot.items.is_empty() {
            container(
                column![
                    text("\u{e3f4}")
                        .font(MS_FONT)
                        .size(34.0)
                        .color(c.accent_mint),
                    text("Taruh gambar atau video wallpaper di ~/Pictures/Wallpapers")
                        .font(MED_FONT)
                        .size(12.5)
                        .color(c.ink_sub),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(250.0)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else {
            let mut grid = column![].spacing(10);
            for chunk in self.snapshot.items.chunks(3) {
                let mut r = row![].spacing(10).width(Length::Fill);
                for ent in chunk {
                    let active = ent.active;
                    let thumb_el: Element<'a, WallStudioMsg> = if let Some(tp) = &ent.thumb_path
                        && let Some(h) = self.thumbs.get(tp)
                    {
                        image(h.clone())
                            .width(Length::Fill)
                            .height(104.0)
                            .content_fit(ContentFit::Cover)
                            .into()
                    } else {
                        container(
                            text(if ent.kind == "video" { "\u{e02c}" } else { "\u{e3f4}" })
                                .font(MS_FONT)
                                .size(30.0)
                                .color(c.accent_mint),
                        )
                        .width(Length::Fill)
                        .height(104.0)
                        .center_x(Length::Fill)
                        .center_y(104.0)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            ..Default::default()
                        })
                        .into()
                    };

                    let mut badges = row![].spacing(4);
                    if active {
                        badges = badges.push(sekai_chip_pill(
                            text("ACTIVE")
                                .font(BOLD_FONT)
                                .size(8.5)
                                .color(c.on_accent)
                                .into(),
                            Background::Color(c.accent_mint),
                            8.0,
                            [2, 6],
                            c,
                        ));
                    }
                    if ent.kind == "video" {
                        badges = badges.push(sekai_chip_pill(
                            text("VIDEO")
                                .font(BOLD_FONT)
                                .size(8.5)
                                .color(Color::WHITE)
                                .into(),
                            Background::Color(c.pink),
                            8.0,
                            [2, 6],
                            c,
                        ));
                    }

                    let preview_box = container(stack![
                        thumb_el,
                        container(badges).padding(5),
                    ])
                    .width(Length::Fill)
                    .height(104.0)
                    .clip(true)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        border: Border {
                            color: if active {
                                c.accent_mint
                            } else {
                                Color {
                                    a: 0.45,
                                    ..c.surface_divider
                                }
                            },
                            width: if active { 2.2 } else { 1.2 },
                            radius: 11.0.into(),
                        },
                        ..Default::default()
                    });

                    let short_name: String = ent.name.chars().take(20).collect();
                    let tile = button(
                        column![
                            preview_box,
                            text(short_name)
                                .font(BOLD_FONT)
                                .size(10.5)
                                .color(if active { c.accent_mint } else { c.ink }),
                        ]
                        .spacing(5)
                        .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(5)
                    .on_press(WallStudioMsg::ApplyWallpaper(ent.path.clone()))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(Background::Color(if active || hov {
                                mix_col(c.surface_hover, c.accent_cyan, 0.22)
                            } else {
                                c.surface_hover
                            })),
                            border: Border {
                                color: if active {
                                    c.ring_white
                                } else if hov {
                                    c.accent_mint
                                } else {
                                    Color {
                                        a: 0.28,
                                        ..c.surface_divider
                                    }
                                },
                                width: if active { 1.6 } else { 1.0 },
                                radius: 13.0.into(),
                            },
                            ..Default::default()
                        }
                    });
                    r = r.push(tile);
                }
                for _ in chunk.len()..3 {
                    r = r.push(Space::new().width(Length::Fill));
                }
                grid = grid.push(r);
            }
            let gallery_h = if self.snapshot.items.len() <= 3 {
                148.0
            } else {
                276.0
            };
            scrollable(grid)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(gallery_h)
                .width(Length::Fill)
                .into()
        };

        // Matugen Palette Swatch Preview + Scheme Switcher + Contrast + RGB Keyboard Sync
        let swatches = [
            ("PRI", hex_color(&palette.primary)),
            ("ACC", hex_color(&palette.light_accent)),
            ("TER", hex_color(&palette.tertiary)),
            ("GRN", hex_color(&palette.green)),
            ("YLW", hex_color(&palette.yellow)),
            ("RED", hex_color(&palette.red)),
        ];
        let mut swatch_row = row![
            text("PALETTE")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for (lbl, col) in swatches {
            swatch_row = swatch_row.push(
                container(
                    row![
                        container(Space::new().width(10.0).height(10.0)).style(move |_| {
                            container::Style {
                                background: Some(Background::Color(col)),
                                border: Border {
                                    color: c.ring_white,
                                    width: 1.0,
                                    radius: 5.0.into(),
                                },
                                ..Default::default()
                            }
                        }),
                        text(lbl).font(BOLD_FONT).size(8.5).color(c.ink),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([3, 7])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: c.surface_divider,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        let mut scheme_row = row![].spacing(5).width(Length::Fill);
        for &(key, lbl) in MATUGEN_SCHEMES {
            let active = self.snapshot.scheme == key;
            scheme_row = scheme_row.push(
                button(
                    container(
                        text(lbl)
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(if active { c.on_accent } else { c.ink }),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                )
                .width(Length::Fill)
                .padding([6, 4])
                .on_press(WallStudioMsg::SetScheme(key.to_string()))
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
                            width: if active { 1.5 } else { 1.0 },
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
        }

        let mut contrast_row = row![
            text("CONTRAST")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        for &(val, lbl) in CONTRAST_LEVELS {
            let active = (self.snapshot.contrast - val).abs() < 0.15;
            contrast_row = contrast_row.push(
                button(
                    text(lbl)
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(if active { c.on_accent } else { c.ink }),
                )
                .padding([5, 9])
                .on_press(WallStudioMsg::SetContrast(val))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if active {
                        c.accent_cyan
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if active { c.ring_white } else { c.surface_divider },
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        let rgb_on = self.snapshot.rgb_sync_wallpaper;
        contrast_row = contrast_row
            .push(Space::new().width(Length::Fill))
            .push(
                button(
                    row![
                        text("\u{e312}")
                            .font(MS_FONT)
                            .size(14.0)
                            .color(if rgb_on { c.on_accent } else { c.accent_mint }),
                        text(if rgb_on { "RGB SYNC ON" } else { "RGB SYNC OFF" })
                            .font(BOLD_FONT)
                            .size(9.5)
                            .color(if rgb_on { c.on_accent } else { c.ink }),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([5, 10])
                .on_press(WallStudioMsg::ToggleRgbSync)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if rgb_on { c.green } else { c.chip_fill })),
                    border: Border {
                        color: if rgb_on { c.ring_white } else { c.surface_divider },
                        width: 1.2,
                        radius: 9.0.into(),
                    },
                    ..Default::default()
                }),
            );

        let style_deck = container(column![swatch_row, scheme_row, contrast_row].spacing(8))
            .width(Length::Fill)
            .padding(10)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.35,
                        ..c.surface_divider
                    },
                    width: 1.1,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

        let status_txt = if self.busy {
            "Menerapkan wallpaper & menyinkronkan palet Matugen..."
        } else {
            "Klik wallpaper untuk terapkan via skwd-wall + Matugen · Esc: Tutup"
        };
        let footer = row![
            sekai_diamond(6.0, c.accent_mint, Color::TRANSPARENT),
            text(status_txt).font(MED_FONT).size(10.5).color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let card = sekai_card(
            column![header, gallery, style_deck, footer]
                .spacing(10)
                .into(),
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
        .on_press(WallStudioMsg::Close)
        .on_right_press(WallStudioMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(WallStudioMsg::Noop))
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
