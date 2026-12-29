//! SekaiPop Floating Bottom Wallpaper Stage Carousel (`wibu-ctl ui wall-strip` / `Mod+Shift+W`).
//!
//! Keeps the entire upper ~76% of the desktop crystal-clear and unobstructed so you can watch
//! real 144Hz Vulkan GPU shader transitions (`chromatic-bloom`, `ink-splash`, `sand-galaxy`,
//! `zoom-blur-pull`, `soft-warp-fade`, `voronoi-shatter`, `plasma-flow`, `sunlit-arcade`,
//! `crosswarp`) morph your wallpaper edge-to-edge while picking cards from a spring-animated
//! bottom filmstrip dock!

use crate::anim::Spring1D;
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_chip_pill, sekai_diamond,
    sekai_keycap,
};
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, row, scrollable, stack, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Shadow, Vector,
};
use std::collections::HashMap;
use std::time::Instant;
use wibu_proto::{ThemePalette, WallpaperStudioSnapshot};

const STAGE_W: f32 = 960.0;
const PEEK_HOLD_SECS: f32 = 0.92;

/// Curated 144Hz Vulkan GPU shaders supported natively by `skwd-wall-vk`.
/// Tuple: `(skwd_id, chip_label, cinema_label)`.
pub const WALLPAPER_SHADERS: &[(&str, &str, &str)] = &[
    ("chromatic-bloom", "Chromatic", "Chromatic Bloom"),
    ("ink-splash", "Ink", "Ink Splash"),
    ("sand-galaxy", "Galaxy", "Sand Galaxy"),
    ("zoom-blur-pull", "Zoom", "Zoom Pull"),
    ("soft-warp-fade", "Warp", "Soft Warp"),
    ("voronoi-shatter", "Crystal", "Crystal Shatter"),
    ("plasma-flow", "Plasma", "Plasma Flow"),
    ("sunlit-arcade", "Arcade", "Sunlit Arcade"),
    ("crosswarp", "Cross", "Crosswarp"),
    ("random", "Mix", "Auto Mix"),
];

pub const WALLPAPER_SPEEDS: &[(u32, &str)] = &[
    (650, "Fast"),
    (950, "Silky"),
    (1350, "Cinema"),
];

pub fn shader_cinema_label(id: &str) -> &'static str {
    WALLPAPER_SHADERS
        .iter()
        .find(|(k, _, _)| k.eq_ignore_ascii_case(id))
        .map(|(_, _, full)| *full)
        .unwrap_or("Chromatic Bloom")
}

pub fn next_shader_id(current: &str) -> &'static str {
    let idx = WALLPAPER_SHADERS
        .iter()
        .position(|(k, _, _)| k.eq_ignore_ascii_case(current))
        .unwrap_or(0);
    WALLPAPER_SHADERS[(idx + 1) % WALLPAPER_SHADERS.len()].0
}

pub fn next_speed_ms(current_ms: u32) -> u32 {
    let idx = WALLPAPER_SPEEDS
        .iter()
        .position(|(ms, _)| (*ms as i32 - current_ms as i32).abs() <= 150)
        .unwrap_or(1);
    WALLPAPER_SPEEDS[(idx + 1) % WALLPAPER_SPEEDS.len()].0
}

pub fn speed_label(ms: u32) -> &'static str {
    if ms <= 750 {
        "Fast"
    } else if ms <= 1150 {
        "Silky"
    } else {
        "Cinema"
    }
}

#[derive(Debug, Clone)]
pub enum WallStageMsg {
    Noop,
    Close,
    Step(i32),
    FocusAndApply(usize),
    ApplySelected,
    Random,
    SetTargetOutput(Option<String>),
    SetShader(String),
    CycleShader,
    CycleSpeed,
    OpenStudio,
}

pub struct WallStageState {
    pub snapshot: WallpaperStudioSnapshot,
    pub selected: usize,
    pub shader: String,
    pub duration_ms: u32,
    pub target_output: Option<String>,
    pub available_outputs: Vec<String>,
    pub busy: bool,
    pub reduced_motion: bool,
    thumbs: HashMap<String, image::Handle>,
    open_spring: Spring1D,
    peek_spring: Spring1D,
    peek_until: Option<Instant>,
    closing: bool,
    last_tick: Option<Instant>,
}

impl Default for WallStageState {
    fn default() -> Self {
        Self::new()
    }
}

impl WallStageState {
    pub fn new() -> Self {
        Self {
            snapshot: WallpaperStudioSnapshot::default(),
            selected: 0,
            shader: "chromatic-bloom".into(),
            duration_ms: 950,
            target_output: None,
            available_outputs: Vec::new(),
            busy: false,
            reduced_motion: false,
            thumbs: HashMap::new(),
            open_spring: Spring1D::new(0.0, 320.0, 25.0),
            peek_spring: Spring1D::new(0.0, 260.0, 26.0),
            peek_until: None,
            closing: false,
            last_tick: None,
        }
    }

    pub fn sync_transition(&mut self, shader: &str, duration_ms: u32) {
        if !shader.is_empty() {
            self.shader = shader.to_string();
        }
        if duration_ms >= 300 {
            self.duration_ms = duration_ms.clamp(300, 2400);
        }
    }

    pub fn start_open(&mut self, shader: &str, duration_ms: u32) {
        self.sync_transition(shader, duration_ms);
        self.closing = false;
        self.peek_until = None;
        self.peek_spring.snap(0.0);
        if self.reduced_motion {
            self.open_spring.snap(1.0);
        } else {
            self.open_spring.stiffness = 320.0;
            self.open_spring.damping = 24.0;
            self.open_spring.snap(0.0);
            self.open_spring.set_target(1.0);
        }
        self.last_tick = None;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        self.last_tick = Some(now);
    }

    pub fn start_close(&mut self) {
        self.closing = true;
        self.peek_until = None;
        if self.reduced_motion {
            self.peek_spring.snap(0.0);
            self.open_spring.snap(0.0);
        } else {
            self.open_spring.stiffness = 420.0;
            self.open_spring.damping = 38.0;
            self.open_spring.set_target(0.0);
        }
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    /// Briefly ducks the floating dock slightly so the 144Hz GPU shader wave shines unobstructed.
    pub fn trigger_peek(&mut self) {
        if self.reduced_motion {
            return;
        }
        let secs = (self.duration_ms as f32 / 1000.0).clamp(0.60, 1.45).max(PEEK_HOLD_SECS);
        self.peek_until = Some(Instant::now() + std::time::Duration::from_secs_f32(secs));
        self.peek_spring.set_target(1.0);
    }

    pub fn has_active_anim(&self) -> bool {
        self.closing
            || !self.open_spring.is_settled()
            || !self.peek_spring.is_settled()
            || self.peek_until.is_some()
    }

    /// Advances open/close & peek springs. Returns `true` when close finished.
    pub fn step_anim(&mut self, now: Instant) -> bool {
        if self.reduced_motion {
            self.peek_until = None;
            self.peek_spring.snap(0.0);
            if self.closing {
                self.open_spring.snap(0.0);
                self.free_thumbs();
                return true;
            }
            self.open_spring.snap(1.0);
            return false;
        }
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.016)
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);

        if let Some(until) = self.peek_until
            && now >= until
        {
            self.peek_until = None;
            self.peek_spring.set_target(0.0);
        }
        let _ = self.peek_spring.step(dt);
        let moving = self.open_spring.step(dt);

        if self.closing && (!moving || self.open_spring.pos <= 0.02) {
            self.free_thumbs();
            return true;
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
        if let Some(active_idx) = snap.items.iter().position(|it| it.active) {
            self.selected = active_idx;
        } else if self.selected >= snap.items.len() {
            self.selected = 0;
        }
        if !snap.shader.is_empty() {
            self.shader = snap.shader.clone();
        }
        if snap.duration_ms >= 300 {
            self.duration_ms = snap.duration_ms;
        }
        self.snapshot = snap;
        self.busy = false;
    }

    pub fn step_selection(&mut self, delta: i32) {
        if self.snapshot.items.is_empty() {
            return;
        }
        let len = self.snapshot.items.len() as i32;
        self.selected = (self.selected as i32 + delta).rem_euclid(len) as usize;
    }

    #[cfg(test)]
    pub fn selected_path(&self) -> Option<String> {
        self.snapshot
            .items
            .get(self.selected)
            .map(|it| it.path.clone())
    }

    pub fn mark_active_path(&mut self, path: &str) {
        self.snapshot.current_path = path.to_string();
        for (i, item) in self.snapshot.items.iter_mut().enumerate() {
            item.active = item.path == path;
            if item.active {
                self.selected = i;
            }
        }
    }

    pub fn view<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, WallStageMsg> {
        let c = SekaiPalette::from_theme(palette);
        let chip_ink = c.ring_white;
        let open_p = self.open_spring.pos.clamp(0.0, 1.12);
        let peek_p = self.peek_spring.pos.clamp(0.0, 1.0);
        // Almost transparent backdrop so the full 1920x1080 wallpaper & Vulkan GPU shader shine!
        let backdrop_a = (0.14 * open_p.min(1.0) * (1.0 - peek_p * 0.92)).clamp(0.0, 0.16);
        let y_slide = (1.0 - open_p) * 140.0 + peek_p * 42.0;

        let active_name: String = self
            .snapshot
            .items
            .get(self.selected)
            .map(|it| it.name.chars().take(24).collect())
            .unwrap_or_else(|| "Wallpapers".into());

        // 1. Top Control Rail (Brand + Active Name + Speed + Random + Studio + Close)
        let action_btn = |icon: &'static str,
                          label: &'static str,
                          accent_bg: bool,
                          msg: WallStageMsg| {
            button(
                row![
                    text(icon)
                        .font(MS_FONT)
                        .size(14.0)
                        .color(if accent_bg { c.on_accent } else { c.accent_mint }),
                    text(label)
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(if accent_bg { c.on_accent } else { chip_ink }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .on_press(msg)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                let bg = if accent_bg {
                    if hov {
                        mix_col(c.accent_mint, c.ring_white, 0.14)
                    } else {
                        c.accent_mint
                    }
                } else if hov {
                    mix_col(c.chip_fill, c.ring_white, 0.14)
                } else {
                    c.chip_fill
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        color: if accent_bg { c.line } else { c.ring_white },
                        width: 1.3,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }
            })
        };

        let speed_pill_text = format!("{} {}ms", speed_label(self.duration_ms), self.duration_ms);
        let speed_btn = button(
            row![
                text("\u{e9e4}").font(MS_FONT).size(14.0).color(c.accent_cyan),
                text(speed_pill_text)
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(chip_ink),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .on_press(WallStageMsg::CycleSpeed)
        .style(move |_, st| {
            let hov = matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if hov {
                    mix_col(c.chip_fill, c.ring_white, 0.14)
                } else {
                    c.chip_fill
                })),
                border: Border {
                    color: c.ring_white,
                    width: 1.2,
                    radius: 10.0.into(),
                },
                ..Default::default()
            }
        });

        let close_btn = button(
            text("\u{e5cd}").font(MS_FONT).size(15.0).color(chip_ink),
        )
        .padding([5, 8])
        .on_press(WallStageMsg::Close)
        .style(move |_, st| {
            let hov = matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if hov { c.coral } else { c.chip_fill })),
                border: Border {
                    color: c.ring_white,
                    width: 1.2,
                    radius: 10.0.into(),
                },
                ..Default::default()
            }
        });

        let mut target_row = row![].spacing(4).align_y(Alignment::Center);
        let mk_target_btn = |lbl: String, selected: bool, target: Option<String>| {
            button(
                text(lbl)
                    .font(BOLD_FONT)
                    .size(9.2)
                    .color(if selected { c.on_accent } else { chip_ink }),
            )
            .padding([3, 8])
            .on_press(WallStageMsg::SetTargetOutput(target))
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if selected {
                        c.accent_cyan
                    } else if hov {
                        mix_col(c.chip_fill, c.ring_white, 0.14)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if selected { c.line } else { c.ring_white },
                        width: 1.1,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }
            })
        };
        target_row = target_row.push(mk_target_btn(
            "ALL".into(),
            self.target_output.is_none(),
            None,
        ));
        for out_name in &self.available_outputs {
            let is_sel = self.target_output.as_deref() == Some(out_name.as_str());
            target_row = target_row.push(mk_target_btn(
                out_name.clone(),
                is_sel,
                Some(out_name.clone()),
            ));
        }

        let top_rail = row![
            sekai_diamond(8.5, c.accent_mint, c.line),
            text("WALLPAPER STAGE")
                .font(BOLD_FONT)
                .size(11.0)
                .color(c.ink),
            container(
                text(active_name)
                    .font(BOLD_FONT)
                    .size(10.5)
                    .color(chip_ink)
                    .wrapping(text::Wrapping::None),
            )
            .padding([3, 10])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.chip_fill)),
                border: Border {
                    color: Color {
                        a: 0.65,
                        ..c.ring_white
                    },
                    width: 1.1,
                    radius: 9.0.into(),
                },
                ..Default::default()
            }),
            sekai_chip_pill(
                text(format!("{} WALLS", self.snapshot.items.len()))
                    .font(BOLD_FONT)
                    .size(8.8)
                    .color(c.on_accent)
                    .into(),
                Background::Color(c.accent_mint),
                8.0,
                [2, 7],
                c,
            ),
            target_row,
            Space::new().width(Length::Fill),
            speed_btn,
            action_btn("\u{e043}", "RANDOM", true, WallStageMsg::Random),
            action_btn("\u{e3f4}", "STUDIO", false, WallStageMsg::OpenStudio),
            close_btn,
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        // 2. Filmstrip Coverflow Row with tactile Left/Right step buttons
        let nav_btn = |glyph: &'static str, delta: i32| {
            button(
                container(text(glyph).font(MS_FONT).size(20.0).color(chip_ink))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            )
            .width(Length::Fixed(36.0))
            .height(Length::Fixed(96.0))
            .padding(0)
            .on_press(WallStageMsg::Step(delta))
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if hov {
                        mix_col(c.chip_fill, c.accent_mint, 0.25)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if hov { c.accent_mint } else { c.ring_white },
                        width: 1.4,
                        radius: 13.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 3.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }
            })
        };

        let strip_body: Element<'a, WallStageMsg> = if self.snapshot.items.is_empty() {
            container(
                row![
                    text("\u{e3f4}")
                        .font(MS_FONT)
                        .size(26.0)
                        .color(c.accent_mint),
                    text("Add images or videos to ~/Pictures/Wallpapers, or click STUDIO → Wallhaven")
                        .font(MED_FONT)
                        .size(12.0)
                        .color(c.ink_sub),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(126.0)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else {
            let mut cards = row![].spacing(12).align_y(Alignment::End);
            for (idx, ent) in self.snapshot.items.iter().enumerate() {
                let is_sel = idx == self.selected;
                let is_active = ent.active;
                let card_w = if is_sel { 210.0 } else { 174.0 };
                let thumb_h = if is_sel { 104.0 } else { 84.0 };

                let thumb_el: Element<'a, WallStageMsg> = if let Some(tp) = &ent.thumb_path
                    && let Some(h) = self.thumbs.get(tp)
                {
                    image(h.clone())
                        .width(Length::Fill)
                        .height(thumb_h)
                        .content_fit(ContentFit::Cover)
                        .into()
                } else {
                    container(
                        text(if ent.kind == "video" { "\u{e02c}" } else { "\u{e3f4}" })
                            .font(MS_FONT)
                            .size(28.0)
                            .color(c.accent_mint),
                    )
                    .width(Length::Fill)
                    .height(thumb_h)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        ..Default::default()
                    })
                    .into()
                };

                let mut badges = row![].spacing(4);
                if is_active {
                    badges = badges.push(sekai_chip_pill(
                        text("LIVE")
                            .font(BOLD_FONT)
                            .size(8.2)
                            .color(c.on_accent)
                            .into(),
                        Background::Color(c.accent_mint),
                        7.0,
                        [2, 6],
                        c,
                    ));
                }
                if ent.kind == "video" {
                    badges = badges.push(sekai_chip_pill(
                        text("VIDEO")
                            .font(BOLD_FONT)
                            .size(8.2)
                            .color(c.on_accent)
                            .into(),
                        Background::Color(c.pink),
                        7.0,
                        [2, 6],
                        c,
                    ));
                }

                let preview = container(stack![thumb_el, container(badges).padding(5)])
                    .width(Length::Fill)
                    .height(thumb_h)
                    .clip(true)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        border: Border {
                            color: if is_sel {
                                c.ring_white
                            } else {
                                Color {
                                    a: 0.50,
                                    ..c.ring_white
                                }
                            },
                            width: if is_sel { 2.0 } else { 1.3 },
                            radius: 11.0.into(),
                        },
                        ..Default::default()
                    });

                let label: String = ent.name.chars().take(19).collect();
                let caption = container(
                    text(label)
                        .font(BOLD_FONT)
                        .size(if is_sel { 10.5 } else { 9.5 })
                        .color(if is_active { c.accent_mint } else { chip_ink })
                        .wrapping(text::Wrapping::None),
                )
                .width(Length::Fill)
                .padding([3, 7])
                .center_x(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: Color {
                            a: if is_sel { 0.85 } else { 0.42 },
                            ..c.ring_white
                        },
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                });

                let tile = button(
                    column![preview, caption]
                        .spacing(4)
                        .align_x(Alignment::Center),
                )
                .width(card_w)
                .padding(5)
                .on_press(WallStageMsg::FocusAndApply(idx))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    let bg = if is_sel {
                        mix_col(c.surface_hover, c.accent_mint, 0.28)
                    } else if hov {
                        mix_col(c.surface_hover, c.accent_cyan, 0.22)
                    } else {
                        c.surface_hover
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            color: if is_sel {
                                c.accent_mint
                            } else if hov {
                                c.ring_white
                            } else {
                                Color {
                                    a: 0.42,
                                    ..c.surface_divider
                                }
                            },
                            width: if is_sel { 2.0 } else { 1.2 },
                            radius: 14.0.into(),
                        },
                        shadow: Shadow {
                            color: c.line_shadow,
                            offset: Vector::new(0.0, if is_sel { 5.0 } else { 3.0 }),
                            blur_radius: 0.0,
                        },
                        ..Default::default()
                    }
                });

                cards = cards.push(tile);
            }

            let strip_inner = container(cards).padding([4, 8]);

            container(
                scrollable(strip_inner)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .width(Length::Shrink)
                    .height(Length::Fixed(144.0)),
            )
            .width(Length::Fill)
            .height(Length::Fixed(144.0))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        };

        let filmstrip_row = row![nav_btn("\u{e5cb}", -1), strip_body, nav_btn("\u{e5cc}", 1)]
            .spacing(10)
            .height(Length::Fixed(146.0))
            .align_y(Alignment::Center);

        // 3. 144Hz GPU Vulkan Shader Selector Ribbon (1-click instant shader switch!)
        let mut shader_row = row![
            text("GPU SHADER")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        for &(id, short_lbl, _) in WALLPAPER_SHADERS {
            let active = self.shader.eq_ignore_ascii_case(id);
            let id_owned = id.to_string();
            shader_row = shader_row.push(
                button(
                    text(short_lbl)
                        .font(BOLD_FONT)
                        .size(9.5)
                        .color(if active { c.on_accent } else { chip_ink }),
                )
                .padding([4, 9])
                .on_press(WallStageMsg::SetShader(id_owned))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    let bg = if active {
                        c.accent_mint
                    } else if hov {
                        mix_col(c.chip_fill, c.ring_white, 0.16)
                    } else {
                        c.chip_fill
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            color: if active {
                                c.line
                            } else {
                                Color {
                                    a: 0.55,
                                    ..c.ring_white
                                }
                            },
                            width: if active { 1.5 } else { 1.0 },
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
        }

        // 4. Compact Footer Hint Bar
        let hint_row = row![
            sekai_keycap("← →", c),
            text("browse").font(MED_FONT).size(9.8).color(c.ink_sub),
            Space::new().width(4),
            sekai_keycap("Enter", c),
            text("apply").font(MED_FONT).size(9.8).color(c.ink_sub),
            Space::new().width(4),
            sekai_keycap("S", c),
            text("shader").font(MED_FONT).size(9.8).color(c.ink_sub),
            Space::new().width(4),
            sekai_keycap("D", c),
            text("speed").font(MED_FONT).size(9.8).color(c.ink_sub),
            Space::new().width(4),
            sekai_keycap("R", c),
            text("random").font(MED_FONT).size(9.8).color(c.ink_sub),
            Space::new().width(4),
            sekai_keycap("W", c),
            text("studio").font(MED_FONT).size(9.8).color(c.ink_sub),
            Space::new().width(4),
            sekai_keycap("Esc", c),
            text("close").font(MED_FONT).size(9.8).color(c.ink_sub),
            Space::new().width(Length::Fill),
            text(if self.busy {
                format!("✦ Morphing ({})…", shader_cinema_label(&self.shader))
            } else {
                format!("144Hz Vulkan · {}", shader_cinema_label(&self.shader))
            })
            .font(BOLD_FONT)
            .size(9.8)
            .color(c.accent_mint),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        // 3-Layer SekaiPop Dark Enamel Stage Card (outer dark outline -> crisp white ring -> enamel body)
        let inner_card = container(
            column![top_rail, filmstrip_row, shader_row, hint_row]
                .spacing(8)
                .height(Length::Shrink),
        )
        .width(Length::Fixed(STAGE_W))
        .height(Length::Shrink)
        .padding([12, 14])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.94,
                ..c.surface
            })),
            border: Border {
                color: c.ring_white,
                width: 2.2,
                radius: 22.0.into(),
            },
            ..Default::default()
        });

        let outer_card = container(inner_card)
            .width(Length::Shrink)
            .height(Length::Shrink)
            .padding(2)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.5,
                    radius: 24.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let backdrop = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color {
                        a: backdrop_a,
                        ..c.line
                    })),
                    ..Default::default()
                }),
        )
        .on_press(WallStageMsg::Close)
        .on_right_press(WallStageMsg::Close);

        let bottom_dock = float(
            container(mouse_area(outer_card).on_press(WallStageMsg::Noop))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::End)
                .padding(Padding {
                    top: 0.0,
                    right: 16.0,
                    bottom: 18.0,
                    left: 16.0,
                }),
        )
        .translate(move |_, _| Vector::new(0.0, y_slide));

        stack![backdrop, bottom_dock]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use wibu_proto::WallpaperEntry;

    #[test]
    fn shader_and_speed_cycle_cleanly() {
        assert_eq!(shader_cinema_label("ink-splash"), "Ink Splash");
        assert_eq!(shader_cinema_label("unknown"), "Chromatic Bloom");
        assert_eq!(next_shader_id("chromatic-bloom"), "ink-splash");
        assert_eq!(next_shader_id("random"), "chromatic-bloom");
        assert_eq!(next_speed_ms(650), 950);
        assert_eq!(next_speed_ms(950), 1350);
        assert_eq!(next_speed_ms(1350), 650);
    }

    #[test]
    fn wall_stage_steps_wraps_peeks_and_closes() {
        let mut st = WallStageState::new();
        st.set_snapshot(WallpaperStudioSnapshot {
            items: vec![
                WallpaperEntry {
                    path: "/a.png".into(),
                    name: "A".into(),
                    kind: "static".into(),
                    thumb_path: None,
                    active: true,
                },
                WallpaperEntry {
                    path: "/b.png".into(),
                    name: "B".into(),
                    kind: "static".into(),
                    thumb_path: None,
                    active: false,
                },
                WallpaperEntry {
                    path: "/c.png".into(),
                    name: "C".into(),
                    kind: "static".into(),
                    thumb_path: None,
                    active: false,
                },
            ],
            current_path: "/a.png".into(),
            shader: "sand-galaxy".into(),
            duration_ms: 950,
            ..Default::default()
        });
        assert_eq!(st.selected, 0);
        assert_eq!(st.shader, "sand-galaxy");

        st.step_selection(-1);
        assert_eq!(st.selected, 2);
        assert_eq!(st.selected_path().as_deref(), Some("/c.png"));

        st.step_selection(1);
        assert_eq!(st.selected, 0);

        let t0 = Instant::now();
        st.start_open("ink-splash", 950);
        st.notify_surface_ready(t0);
        st.trigger_peek();
        for i in 1..=80 {
            let _ = st.step_anim(t0 + Duration::from_millis(i * 16));
        }
        assert!(st.open_spring.pos > 0.95);

        st.start_close();
        let mut closed = false;
        for i in 81..=160 {
            if st.step_anim(t0 + Duration::from_millis(i * 16)) {
                closed = true;
                break;
            }
        }
        assert!(closed);
    }
}
