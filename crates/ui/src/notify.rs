use crate::config::{ActiveAppIcon, load_app_icon_handle, match_app_icon_path};
use crate::theme::hex_color;
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, row, scrollable, svg, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Radians, Shadow,
    Vector,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use wibu_proto::{AppEntry, NotificationItem, NotificationSnapshot, ThemePalette};

pub const NOTIFY_SZ: (u32, u32) = (416, 480);
const MAX_VISIBLE_TOASTS: usize = 4;
const CARD_H: f32 = 96.0;
const CARD_GAP: f32 = 10.0;
const SLIDE_OFF_X: f32 = 430.0;
const ENTER_SECS: f32 = 0.30;
const EXIT_SECS: f32 = 0.22;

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
pub enum NotifyMsg {
    DismissToast(u32),
    HoverToast(u32, bool),
}

struct ActiveToast {
    item: NotificationItem,
    enter_started: Option<Instant>,
    exit_started: Option<Instant>,
    slide_x: f32,
    expires_at: Instant,
    hovered: bool,
}

pub struct NotifyUiState {
    pub snapshot: NotificationSnapshot,
    seen_ids: HashSet<u32>,
    toasts: Vec<ActiveToast>,
    icon_cache: HashMap<String, ActiveAppIcon>,
}

impl Default for NotifyUiState {
    fn default() -> Self {
        Self::new()
    }
}

impl NotifyUiState {
    pub fn new() -> Self {
        Self {
            snapshot: NotificationSnapshot::default(),
            seen_ids: HashSet::new(),
            toasts: Vec::new(),
            icon_cache: HashMap::new(),
        }
    }

    pub fn prime_history(&mut self, snap: NotificationSnapshot) {
        for it in &snap.items {
            self.seen_ids.insert(it.id);
        }
        self.snapshot = snap;
    }

    /// Syncs newly arrived notifications from `wibud` and opens animated toasts for unseen IDs.
    /// Returns `true` if there are visible toasts to show.
    pub fn sync_snapshot(&mut self, snap: NotificationSnapshot, apps: &[AppEntry]) -> bool {
        let now = Instant::now();
        let present: HashSet<u32> = snap.items.iter().map(|n| n.id).collect();
        // Slide out any toast dismissed externally
        for t in &mut self.toasts {
            if !present.contains(&t.item.id) && t.exit_started.is_none() {
                t.enter_started = None;
                t.exit_started = Some(now);
            }
        }
        // Push newly arrived notifications (newest first)
        for item in snap.items.iter().rev() {
            if self.seen_ids.insert(item.id) {
                if snap.dnd && item.urgency < 2 {
                    continue;
                }
                self.cache_icon(&item.app_name, &item.app_icon, apps);
                let ms = if item.expire_ms > 0 {
                    item.expire_ms as u64
                } else if item.urgency >= 2 {
                    9000
                } else {
                    4800
                };
                self.toasts.insert(
                    0,
                    ActiveToast {
                        item: item.clone(),
                        enter_started: Some(now),
                        exit_started: None,
                        slide_x: SLIDE_OFF_X,
                        expires_at: now + Duration::from_millis(ms.clamp(1800, 15_000)),
                        hovered: false,
                    },
                );
            }
        }
        if self.toasts.len() > MAX_VISIBLE_TOASTS {
            self.toasts.truncate(MAX_VISIBLE_TOASTS);
        }
        self.snapshot = snap;
        !self.toasts.is_empty()
    }

    fn cache_icon(&mut self, app_name: &str, app_icon: &str, apps: &[AppEntry]) {
        if self.icon_cache.contains_key(app_name) {
            return;
        }
        let icon = if !app_icon.is_empty() && std::path::Path::new(app_icon).is_file() {
            load_app_icon_handle(app_icon)
        } else {
            match_app_icon_path(apps, app_name)
                .map(|p| load_app_icon_handle(&p))
                .unwrap_or(ActiveAppIcon::None)
        };
        if !matches!(icon, ActiveAppIcon::None) {
            self.icon_cache.insert(app_name.to_string(), icon);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }

    pub fn used_height(&self) -> i32 {
        if self.toasts.is_empty() {
            return 0;
        }
        let n = self.toasts.len() as f32;
        ((n * CARD_H + (n - 1.0).max(0.0) * CARD_GAP + 16.0).ceil() as i32)
            .min(NOTIFY_SZ.1 as i32)
    }

    pub fn dismiss_toast(&mut self, id: u32) {
        let now = Instant::now();
        for t in &mut self.toasts {
            if t.item.id == id && t.exit_started.is_none() {
                t.enter_started = None;
                t.exit_started = Some(now);
            }
        }
    }

    pub fn set_hover(&mut self, id: u32, hovered: bool) {
        let now = Instant::now();
        for t in &mut self.toasts {
            if t.item.id == id {
                t.hovered = hovered;
                if !hovered && t.exit_started.is_none() {
                    // Give 2.4s grace after mouse leaves
                    t.expires_at = t.expires_at.max(now + Duration::from_millis(2400));
                }
            }
        }
    }

    pub fn has_active_animation(&self) -> bool {
        self.toasts
            .iter()
            .any(|t| t.enter_started.is_some() || t.exit_started.is_some())
    }

    pub fn has_pending_toasts(&self) -> bool {
        !self.toasts.is_empty()
    }

    /// Returns `(changed, became_empty)`.
    pub fn tick(&mut self, now: Instant) -> (bool, bool) {
        let mut changed = false;
        let mut drop_ids = Vec::new();
        for t in &mut self.toasts {
            if let Some(t0) = t.enter_started {
                let p = (now.saturating_duration_since(t0).as_secs_f32() / ENTER_SECS).clamp(0.0, 1.0);
                let inv = p - 1.0;
                let k = 1.0 + 1.45 * inv.powi(3) + 0.45 * inv.powi(2);
                t.slide_x = (1.0 - k) * SLIDE_OFF_X;
                changed = true;
                if p >= 1.0 {
                    t.enter_started = None;
                    t.slide_x = 0.0;
                }
            } else if let Some(t0) = t.exit_started {
                let p = (now.saturating_duration_since(t0).as_secs_f32() / EXIT_SECS).clamp(0.0, 1.0);
                let k = p * p * (0.35 + 0.65 * p);
                t.slide_x = k * SLIDE_OFF_X;
                changed = true;
                if p >= 1.0 {
                    drop_ids.push(t.item.id);
                }
            } else if !t.hovered && now >= t.expires_at {
                t.exit_started = Some(now);
                changed = true;
            }
        }
        if !drop_ids.is_empty() {
            self.toasts.retain(|t| !drop_ids.contains(&t.item.id));
            changed = true;
        }
        (changed, self.toasts.is_empty())
    }

    pub fn view_toasts<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, NotifyMsg> {
        let rim = hex_color(&palette.sticker_border);
        let shadow_col = hex_color(&palette.sticker_shadow);
        let deep = hex_color(&palette.deep);
        let primary_cont = hex_color(&palette.primary_cont);
        let primary = hex_color(&palette.primary);
        let accent_hi = hex_color(&palette.light_accent);
        let white = hex_color(&palette.light_surface);
        let fg = hex_color(&palette.fg);
        let red = hex_color(&palette.red);
        let tertiary = hex_color(&palette.tertiary);

        let mut list = column![].spacing(CARD_GAP).width(Length::Fill);
        for t in &self.toasts {
            let id = t.item.id;
            let accent = match t.item.urgency {
                2 => red,
                0 => tertiary,
                _ => primary,
            };
            let icon_el: Element<'a, NotifyMsg> = match self.icon_cache.get(&t.item.app_name) {
                Some(ActiveAppIcon::Png(h)) => image(h.clone())
                    .width(26.0)
                    .height(26.0)
                    .content_fit(ContentFit::Contain)
                    .into(),
                Some(ActiveAppIcon::Svg(h)) => svg(h.clone())
                    .width(26.0)
                    .height(26.0)
                    .content_fit(ContentFit::Contain)
                    .into(),
                _ => text(if t.item.urgency >= 2 { "\u{e002}" } else { "\u{e7f4}" })
                    .font(MS_FONT)
                    .size(20.0)
                    .color(deep)
                    .into(),
            };

            let icon_box = container(icon_el)
                .width(40.0)
                .height(40.0)
                .center_x(40.0)
                .center_y(40.0)
                .style(move |_| container::Style {
                    background: Some(v_grad(mix(accent, white, 0.35), accent)),
                    border: Border {
                        color: white,
                        width: 1.6,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                });

            let summary = compact(&t.item.summary, 36);
            let body = compact(&t.item.body, 78);
            let app_lbl = compact(&t.item.app_name, 20);

            let close_btn = button(
                text("\u{e5cd}")
                    .font(MS_FONT)
                    .size(15.0)
                    .color(fg),
            )
            .padding([3, 5])
            .on_press(NotifyMsg::DismissToast(id))
            .style(move |_, st| button::Style {
                background: Some(Background::Color(if matches!(st, button::Status::Hovered) {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                } else {
                    Color::TRANSPARENT
                })),
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                text_color: fg,
                ..Default::default()
            });

            let mut text_col = column![
                row![
                    text(app_lbl)
                        .size(10.0)
                        .font(BOLD_FONT)
                        .color(accent_hi),
                    Space::new().width(Length::Fill),
                    close_btn,
                ]
                .align_y(Alignment::Center),
                text(summary).size(13.0).font(BOLD_FONT).color(white),
            ]
            .spacing(2)
            .width(Length::Fill);

            if !body.is_empty() {
                text_col = text_col.push(
                    text(body)
                        .size(11.2)
                        .font(MED_FONT)
                        .color(Color { a: 0.84, ..fg }),
                );
            }

            // Enamel toast card with left urgency accent bar + pure white outer ring + hard shadow
            let urgency_bar = container(Space::new().width(4.0).height(Length::Fill))
                .style(move |_| container::Style {
                    background: Some(Background::Color(accent)),
                    border: Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            let card_inner = container(
                row![urgency_bar, icon_box, text_col]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(CARD_H - 12.0)
            .padding([8, 12])
            .clip(true)
            .style(move |_| container::Style {
                background: Some(v_grad(mix(primary_cont, deep, 0.45), deep)),
                border: Border {
                    color: Color { a: 0.42, ..accent_hi },
                    width: 1.2,
                    radius: 16.0.into(),
                },
                ..Default::default()
            });

            let card = container(card_inner)
                .width(Length::Fill)
                .padding(3.2)
                .style(move |_| container::Style {
                    background: Some(Background::Color(white)),
                    border: Border {
                        color: rim,
                        width: 2.6,
                        radius: 20.0.into(),
                    },
                    shadow: Shadow {
                        color: shadow_col,
                        offset: Vector::new(0.0, 4.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });

            let sx = t.slide_x;
            let interactive = mouse_area(card)
                .on_press(NotifyMsg::DismissToast(id))
                .on_enter(NotifyMsg::HoverToast(id, true))
                .on_exit(NotifyMsg::HoverToast(id, false));

            let sliding: Element<'a, NotifyMsg> = float(interactive)
                .translate(move |_, _| Vector::new(sx, 0.0))
                .into();

            list = list.push(sliding);
        }

        container(list)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([4, 6])
            .into()
    }
}

/// Renders the Notification History Center card inside the Top Bar popup.
pub fn view_notify_history<'a, M: Clone + 'a>(
    palette: &ThemePalette,
    snap: &'a NotificationSnapshot,
    on_toggle_dnd: M,
    on_clear: M,
    on_dismiss: impl Fn(u32) -> M + 'a,
) -> Element<'a, M> {
    let rim = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let deep = hex_color(&palette.deep);
    let primary = hex_color(&palette.primary);
    let accent_hi = hex_color(&palette.light_accent);
    let on_primary = hex_color(&palette.on_primary);
    let white = hex_color(&palette.light_surface);
    let surface_var = hex_color(&palette.light_surface_var);
    let red = hex_color(&palette.red);

    let dnd = snap.dnd;
    let dnd_btn = button(
        text(if dnd { "DND: ON" } else { "DND: OFF" })
            .size(10.5)
            .font(BOLD_FONT)
            .color(if dnd { deep } else { rim }),
    )
    .padding([4, 10])
    .on_press(on_toggle_dnd)
    .style(move |_, _| button::Style {
        background: Some(Background::Color(if dnd { red } else { white })),
        border: Border {
            color: rim,
            width: 1.8,
            radius: 999.0.into(),
        },
        text_color: rim,
        ..Default::default()
    });

    let clear_btn = button(text("Clear").size(10.5).font(BOLD_FONT).color(on_primary))
        .padding([4, 10])
        .on_press(on_clear)
        .style(move |_, _| button::Style {
            background: Some(Background::Color(white)),
            border: Border {
                color: rim,
                width: 1.8,
                radius: 999.0.into(),
            },
            text_color: on_primary,
            ..Default::default()
        });

    let header = container(
        row![
            text("\u{e7f4}").font(MS_FONT).size(18.0).color(on_primary),
            text(format!("Notifications ({})", snap.items.len()))
                .size(13.0)
                .font(BOLD_FONT)
                .color(on_primary),
            Space::new().width(Length::Fill),
            dnd_btn,
            clear_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(v_grad(accent_hi, primary)),
        border: Border {
            color: rim,
            width: 2.2,
            radius: 15.0.into(),
        },
        shadow: Shadow {
            color: shadow_col,
            offset: Vector::new(0.0, 3.0),
            blur_radius: 0.0,
        },
        ..Default::default()
    });

    let mut list = column![].spacing(6).width(Length::Fill);
    if snap.items.is_empty() {
        list = list.push(
            container(
                text("Belum ada notifikasi.")
                    .size(12.0)
                    .font(MED_FONT)
                    .color(mix(rim, white, 0.35)),
            )
            .width(Length::Fill)
            .padding([28, 8])
            .center_x(Length::Fill),
        );
    } else {
        for it in snap.items.iter().take(20) {
            let dismiss_msg = on_dismiss(it.id);
            let card = container(
                row![
                    column![
                        text(compact(&it.app_name, 18))
                            .size(9.5)
                            .font(BOLD_FONT)
                            .color(rim),
                        text(compact(&it.summary, 32))
                            .size(12.0)
                            .font(BOLD_FONT)
                            .color(deep),
                        if !it.body.is_empty() {
                            text(compact(&it.body, 64))
                                .size(10.8)
                                .color(mix(deep, white, 0.25))
                        } else {
                            text("").size(1.0)
                        },
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    button(text("\u{e5cd}").font(MS_FONT).size(14.0).color(rim))
                        .padding([3, 5])
                        .on_press(dismiss_msg)
                        .style(|_, _| button::Style {
                            background: None,
                            ..Default::default()
                        }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(white)),
                border: Border {
                    color: rim,
                    width: 1.6,
                    radius: 12.0.into(),
                },
                ..Default::default()
            });
            list = list.push(card);
        }
    }

    let body = column![
        header,
        scrollable(list).width(Length::Fill).height(Length::Fixed(220.0)),
    ]
    .spacing(10)
    .width(Length::Fill);

    let inner = container(body)
        .padding(12)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(mix(surface_var, white, 0.45))),
            border: Border {
                color: rim,
                width: 2.2,
                radius: 19.0.into(),
            },
            ..Default::default()
        });

    container(inner)
        .width(360.0)
        .padding(5)
        .style(move |_| container::Style {
            background: Some(Background::Color(white)),
            border: Border {
                color: rim,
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

fn compact(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = chars.into_iter().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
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
