use crate::config::{load_app_icon_handle, match_app_icon_path, ActiveAppIcon};
use crate::sekai::{
    mix_col, sekai_card, sekai_diamond, sekai_glossy_tile, sekai_pill_btn, sekai_plate,
    sekai_toast_bg, sticker_text, SekaiPalette,
};
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke, Style};
use iced::widget::{
    button, column, container, float, image, mouse_area, row, scrollable, stack, svg, text, Space,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Point, Rectangle, Shadow,
    Size, Vector,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use wibu_proto::{AppEntry, NotificationItem, NotificationSnapshot, ThemePalette};

pub const NOTIFY_SZ: (u32, u32) = (416, 480);
const MAX_VISIBLE_TOASTS: usize = 4;
const CARD_H: f32 = 96.0;
const CARD_GAP: f32 = 10.0;
const HIST_H: f32 = 74.0;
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
        ((n * CARD_H + (n - 1.0).max(0.0) * CARD_GAP + 16.0).ceil() as i32).min(NOTIFY_SZ.1 as i32)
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
                let p =
                    (now.saturating_duration_since(t0).as_secs_f32() / ENTER_SECS).clamp(0.0, 1.0);
                let inv = p - 1.0;
                let k = 1.0 + 1.45 * inv.powi(3) + 0.45 * inv.powi(2);
                t.slide_x = (1.0 - k) * SLIDE_OFF_X;
                changed = true;
                if p >= 1.0 {
                    t.enter_started = None;
                    t.slide_x = 0.0;
                }
            } else if let Some(t0) = t.exit_started {
                let p =
                    (now.saturating_duration_since(t0).as_secs_f32() / EXIT_SECS).clamp(0.0, 1.0);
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
        let c = SekaiPalette::from_theme(palette);

        let mut list = column![].spacing(CARD_GAP).width(Length::Fill);
        for (slot, t) in self.toasts.iter().enumerate() {
            let id = t.item.id;
            let (plate_top, plate_bot, diamond_col) = match t.item.urgency {
                2 => (mix_col(c.pink, Color::WHITE, 0.22), c.coral, c.coral),
                0 => (
                    mix_col(c.accent_alt, Color::WHITE, 0.18),
                    c.accent_alt,
                    c.accent_alt,
                ),
                _ => (c.accent_mint, c.accent_cyan, c.accent_mint),
            };

            let icon_el: Element<'a, NotifyMsg> = match self.icon_cache.get(&t.item.app_name) {
                Some(ActiveAppIcon::Png(h)) => image(h.clone())
                    .width(28.0)
                    .height(28.0)
                    .content_fit(ContentFit::Contain)
                    .into(),
                Some(ActiveAppIcon::Svg(h)) => svg(h.clone())
                    .width(28.0)
                    .height(28.0)
                    .content_fit(ContentFit::Contain)
                    .into(),
                _ => text(if t.item.urgency >= 2 {
                    "\u{e002}"
                } else {
                    "\u{e7f4}"
                })
                .font(MS_FONT)
                .size(22.0)
                .color(c.on_accent)
                .into(),
            };

            // Die-cut ticket micro-accent: even/odd slot variation so the seam/stamp
            // subtly alternates down the stack like a fan of physical sticker tickets.
            let (seam_dot, seam_pitch) = if slot % 2 == 0 {
                (1.6, 9.0)
            } else {
                (1.35, 7.0)
            };
            // Stamp badge: contrasting ink per urgency, swapped subtly for odd ticket slots.
            let (stamp_label, stamp_ink, stamp_border) = match t.item.urgency {
                2 => ("ALERT", c.coral, c.yellow),
                1 => ("PING", c.yellow, c.coral),
                _ => ("NEW", c.accent_mint, c.pink),
            };
            let (stamp_ink, stamp_border) = if slot % 2 == 1 {
                (stamp_border, stamp_ink)
            } else {
                (stamp_ink, stamp_border)
            };
            // Tinted vertical accent rail isolating the stub icon from the ticket body.
            let rail_col = match t.item.urgency {
                2 => c.coral,
                0 => c.yellow,
                _ => c.accent_mint,
            };

            // White-bordered sticker icon tile resting over the slanted colored left plate!
            let icon_sticker = container(icon_el)
                .width(44.0)
                .height(44.0)
                .center_x(44.0)
                .center_y(44.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.ring_white)),
                    border: Border {
                        color: c.line,
                        width: 2.2,
                        radius: 13.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 3.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });

            let icon_slot = container(icon_sticker)
                .width(86.0)
                .height(CARD_H - 4.0)
                .center_x(86.0)
                .center_y(CARD_H - 4.0);

            let summary = compact(&t.item.summary, 30);
            let body = compact(&t.item.body, 66);
            let app_lbl = compact(&t.item.app_name, 18);

            let app_chip = container(
                row![
                    sekai_diamond(6.5, diamond_col, Color::TRANSPARENT),
                    text(app_lbl.to_ascii_uppercase())
                        .size(9.5)
                        .font(BOLD_FONT)
                        .color(c.ink),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([2, 8])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.30,
                        ..c.surface_divider
                    },
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });

            let close_btn = button(text("\u{e5cd}").font(MS_FONT).size(14.5).color(c.ink_sub))
                .padding([2, 4])
                .on_press(NotifyMsg::DismissToast(id))
                .style(move |_, st| button::Style {
                    background: Some(Background::Color(
                        if matches!(st, button::Status::Hovered) {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                        } else {
                            Color::TRANSPARENT
                        },
                    )),
                    border: Border {
                        radius: 7.0.into(),
                        ..Default::default()
                    },
                    text_color: c.ink,
                    ..Default::default()
                });

            // Crisp double-bordered ransom-stamp corner badge (ALERT / PING / NEW).
            let stamp_badge = container(
                container(text(stamp_label).size(8.5).font(BOLD_FONT).color(stamp_ink))
                    .padding([2, 6])
                    .style(move |_| container::Style {
                        border: Border {
                            color: stamp_border,
                            width: 1.4,
                            radius: 5.0.into(),
                        },
                        ..Default::default()
                    }),
            )
            .padding(2.0)
            .style(move |_| container::Style {
                border: Border {
                    color: stamp_ink,
                    width: 1.4,
                    radius: 7.0.into(),
                },
                ..Default::default()
            });

            let mut text_col = column![
                row![
                    app_chip,
                    Space::new().width(Length::Fill),
                    stamp_badge,
                    close_btn
                ]
                .align_y(Alignment::Center),
                text(summary).size(13.5).font(BOLD_FONT).color(c.ink),
            ]
            .spacing(3)
            .width(Length::Fill);

            if !body.is_empty() {
                text_col = text_col.push(text(body).size(11.2).font(MED_FONT).color(c.ink_sub));
            }

            let right_body = container(text_col)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 10.0,
                    right: 16.0,
                    bottom: 12.0,
                    left: 16.0,
                })
                .align_y(Alignment::Center);

            // Perforated stub seam: crisp repeating rounded dots along the card divider color,
            // floating just left of the content column as an absolutely-positioned ticket cut.
            let seam = container(
                Canvas::new(TicketPerforation {
                    color: c.surface_divider,
                    dot_r: seam_dot,
                    pitch: seam_pitch,
                })
                .width(6.0)
                .height(CARD_H - 26.0),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 13.0,
                right: 0.0,
                bottom: 0.0,
                left: 92.0,
            })
            .align_x(Alignment::Start)
            .align_y(Alignment::Start);

            // Tinted vertical accent rail separating the ticket stub from the message body.
            let accent_rail = container(Space::new().width(3.0).height(CARD_H - 34.0))
                .width(3.0)
                .height(CARD_H - 34.0)
                .center_y(CARD_H - 34.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(rail_col)),
                    border: Border {
                        color: Color {
                            a: 0.35,
                            ..rail_col
                        },
                        width: 1.0,
                        radius: 2.0.into(),
                    },
                    ..Default::default()
                });

            // SekaiPop raised dark-enamel toast card with true rounded left slanted halftone plate (zero sharp corners!)
            let is_crit = t.item.urgency >= 2;
            let bg = sekai_toast_bg(CARD_H, 86.0, plate_top, plate_bot, is_crit, c);
            let fg = container(
                row![accent_rail, icon_slot, right_body]
                    .spacing(0)
                    .align_y(Alignment::Center)
                    .height(CARD_H - 4.0),
            )
            .width(Length::Fill)
            .height(CARD_H)
            .padding(iced::Padding {
                top: 0.0,
                right: 4.0,
                bottom: 4.0,
                left: 4.0,
            });

            // Hover lift: stronger hard-offset shadow + brighter crisp white outer rim.
            let hovered = t.hovered;
            let shadow = if hovered {
                Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(6.0, 7.0),
                    blur_radius: 0.0,
                }
            } else {
                Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(3.0, 4.0),
                    blur_radius: 0.0,
                }
            };
            let rim = Canvas::new(TicketHoverRim {
                width: if hovered { 3.0 } else { 2.0 },
                color: c.ring_white,
            })
            .width(Length::Fill)
            .height(CARD_H);
            let card = container(stack![bg, seam, fg, rim].width(Length::Fill).height(CARD_H))
                .width(Length::Fill)
                .height(CARD_H)
                .style(move |_| container::Style {
                    border: Border {
                        radius: 20.0.into(),
                        ..Default::default()
                    },
                    shadow,
                    ..Default::default()
                });

            let sx = t.slide_x;
            let lift_y = if hovered { -2.5 } else { 0.0 };
            let interactive = mouse_area(card)
                .on_press(NotifyMsg::DismissToast(id))
                .on_enter(NotifyMsg::HoverToast(id, true))
                .on_exit(NotifyMsg::HoverToast(id, false));

            let sliding: Element<'a, NotifyMsg> = float(interactive)
                .translate(move |_, _| Vector::new(sx, lift_y))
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

/// Crisp vertical perforated ticket-stub seam: a column of small rounded dots along the divider color.
struct TicketPerforation {
    color: Color,
    dot_r: f32,
    pitch: f32,
}

impl<M> canvas::Program<M> for TicketPerforation {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let r = self.dot_r;
        let mut cy = self.pitch / 2.0;
        while cy + r <= bounds.height {
            frame.fill(&Path::circle(Point::new(cx, cy), r), self.color);
            cy += self.pitch;
        }
        vec![frame.into_geometry()]
    }
}

/// Crisp hover rim: a thin bright `ring_white` outline traced around the whole ticket edge.
struct TicketHoverRim {
    width: f32,
    color: Color,
}

impl<M> canvas::Program<M> for TicketHoverRim {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = self.width;
        let size = Size::new((bounds.width - w).max(1.0), (bounds.height - w).max(1.0));
        frame.stroke(
            &Path::rounded_rectangle(Point::new(w / 2.0, w / 2.0), size, 20.0.into()),
            Stroke {
                style: Style::Solid(self.color),
                width: w,
                ..Default::default()
            },
        );
        vec![frame.into_geometry()]
    }
}

/// Renders the Notification History Center card inside the Top Bar popup (SekaiPop Dark Enamel + SekaiPlate).
pub fn view_notify_history<'a, M: Clone + 'a>(
    palette: &ThemePalette,
    snap: &'a NotificationSnapshot,
    on_toggle_dnd: M,
    on_clear: M,
    on_dismiss: impl Fn(u32) -> M + 'a,
) -> Element<'a, M> {
    let c = SekaiPalette::from_theme(palette);
    let dnd = snap.dnd;

    let dnd_btn = container(sekai_pill_btn(
        text(if dnd { "DND ON" } else { "DND" })
            .size(10.5)
            .font(BOLD_FONT)
            .color(if dnd { Color::WHITE } else { c.ring_white })
            .into(),
        Background::Color(if dnd { c.coral } else { c.chip_fill }),
        11.0,
        [4, 9],
        c,
        on_toggle_dnd,
    ))
    .width(if dnd { 72.0 } else { 56.0 });

    let clear_btn = container(sekai_pill_btn(
        text("Clear")
            .size(10.5)
            .font(BOLD_FONT)
            .color(c.ring_white)
            .into(),
        Background::Color(c.chip_fill),
        11.0,
        [4, 9],
        c,
        on_clear,
    ))
    .width(60.0);

    let header = sekai_plate(
        row![
            column![
                text("NOTIFICATIONS")
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(c.on_accent),
                sticker_text(
                    format!("{}", snap.items.len()),
                    28.0,
                    66.0,
                    36.0,
                    c.number_fill,
                    c.ring_white,
                    c.line,
                    iced::alignment::Horizontal::Left,
                ),
            ]
            .spacing(0),
            Space::new().width(Length::Fill),
            dnd_btn,
            clear_btn,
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

    let mut list = column![].spacing(7).width(Length::Fill);
    if snap.items.is_empty() {
        // SekaiPop ticket-stub emblem: rounded double-ring icon chip + crisp copy.
        let emblem = container(
            container(
                text("\u{e7f4}")
                    .font(MS_FONT)
                    .size(22.0)
                    .color(c.accent_mint),
            )
            .width(58.0)
            .height(58.0)
            .center_x(58.0)
            .center_y(58.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.35,
                        ..c.surface_divider
                    },
                    width: 1.4,
                    radius: 17.0.into(),
                },
                ..Default::default()
            }),
        )
        .padding(4.0)
        .style(move |_| container::Style {
            border: Border {
                color: Color {
                    a: 0.55,
                    ..c.surface_divider
                },
                width: 1.4,
                radius: 21.0.into(),
            },
            ..Default::default()
        });
        list = list.push(
            container(
                column![
                    emblem,
                    text("No notifications yet")
                        .size(13.0)
                        .font(BOLD_FONT)
                        .color(c.ink),
                    text("Toast alerts & pings land here")
                        .size(10.5)
                        .font(MED_FONT)
                        .color(c.ink_sub),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([34, 8])
            .center_x(Length::Fill),
        );
    } else {
        for (slot, it) in snap.items.iter().take(20).enumerate() {
            let dismiss_msg = on_dismiss(it.id);

            // Mini die-cut ticket, mirroring the live toast craft: tinted accent rail,
            // white-rimmed icon stub, perforated seam and corner stamp badge.
            let rail_col = match it.urgency {
                2 => c.coral,
                0 => c.yellow,
                _ => c.accent_mint,
            };
            let (stamp_label, stamp_ink, stamp_border) = match it.urgency {
                2 => ("ALERT", c.coral, c.yellow),
                1 => ("PING", c.yellow, c.coral),
                _ => ("NEW", c.accent_mint, c.pink),
            };
            let (seam_dot, seam_pitch) = if slot % 2 == 0 {
                (1.6, 9.0)
            } else {
                (1.35, 7.0)
            };

            let icon_el: Element<'a, M> = if it.urgency >= 2 {
                text("\u{e002}")
            } else {
                text("\u{e7f4}")
            }
            .font(MS_FONT)
            .size(20.0)
            .color(rail_col)
            .into();
            let icon_sticker = container(icon_el)
                .width(34.0)
                .height(34.0)
                .center_x(34.0)
                .center_y(34.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.ring_white)),
                    border: Border {
                        color: c.line,
                        width: 2.0,
                        radius: 11.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });
            let icon_slot = container(icon_sticker)
                .width(48.0)
                .height(HIST_H)
                .center_x(48.0)
                .center_y(HIST_H);

            let app_lbl = compact(&it.app_name, 18);
            let app_chip = container(
                row![
                    sekai_diamond(6.0, rail_col, Color::TRANSPARENT),
                    text(app_lbl.to_ascii_uppercase())
                        .size(9.0)
                        .font(BOLD_FONT)
                        .color(c.ink),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([2, 7])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.30,
                        ..c.surface_divider
                    },
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });

            let time_lbl = time_label(it.timestamp);

            let stamp_badge = container(
                container(text(stamp_label).size(8.0).font(BOLD_FONT).color(stamp_ink))
                    .padding([2, 5])
                    .style(move |_| container::Style {
                        border: Border {
                            color: stamp_border,
                            width: 1.3,
                            radius: 4.0.into(),
                        },
                        ..Default::default()
                    }),
            )
            .padding(1.5)
            .style(move |_| container::Style {
                border: Border {
                    color: stamp_ink,
                    width: 1.3,
                    radius: 6.0.into(),
                },
                ..Default::default()
            });

            let header_row = row![
                app_chip,
                Space::new().width(Length::Fill),
                stamp_badge,
                text(time_lbl).size(9.0).font(MED_FONT).color(c.ink_sub),
                button(text("\u{e5cd}").font(MS_FONT).size(14.0).color(c.ink_sub))
                    .padding([3, 5])
                    .on_press(dismiss_msg)
                    .style(move |_, st| button::Style {
                        background: Some(Background::Color(
                            if matches!(st, button::Status::Hovered) {
                                Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                            } else {
                                Color::TRANSPARENT
                            },
                        )),
                        border: Border {
                            radius: 7.0.into(),
                            ..Default::default()
                        },
                        text_color: c.ink,
                        ..Default::default()
                    }),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let mut text_col = column![
                header_row,
                text(compact(&it.summary, 34))
                    .size(12.5)
                    .font(BOLD_FONT)
                    .color(c.ink),
            ]
            .spacing(3)
            .width(Length::Fill);
            if !it.body.is_empty() {
                text_col = text_col.push(
                    text(compact(&it.body, 60))
                        .size(10.8)
                        .font(MED_FONT)
                        .color(c.ink_sub),
                );
            }

            let right_body = container(text_col)
                .width(Length::Fill)
                .padding(iced::Padding {
                    top: 7.0,
                    right: 12.0,
                    bottom: 8.0,
                    left: 4.0,
                })
                .align_y(Alignment::Center);

            // Perforated stub seam floating just right of the icon slot (like live toasts).
            let seam = container(
                Canvas::new(TicketPerforation {
                    color: c.surface_divider,
                    dot_r: seam_dot,
                    pitch: seam_pitch,
                })
                .width(5.0)
                .height(HIST_H - 22.0),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 11.0,
                right: 0.0,
                bottom: 0.0,
                left: 56.0,
            })
            .align_x(Alignment::Start)
            .align_y(Alignment::Start);

            // Tinted vertical accent rail isolating the stub icon from the ticket body.
            let accent_rail = container(Space::new().width(3.0).height(HIST_H - 26.0))
                .width(3.0)
                .height(HIST_H - 26.0)
                .center_y(HIST_H - 26.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(rail_col)),
                    border: Border {
                        color: Color {
                            a: 0.35,
                            ..rail_col
                        },
                        width: 1.0,
                        radius: 2.0.into(),
                    },
                    ..Default::default()
                });

            let card = container(
                stack![
                    sekai_glossy_tile(
                        row![accent_rail, icon_slot, right_body]
                            .spacing(0)
                            .align_y(Alignment::Center)
                            .height(HIST_H)
                            .into(),
                        [0, 0],
                        c,
                    ),
                    seam,
                ]
                .width(Length::Fill)
                .height(HIST_H),
            )
            .width(Length::Fill)
            .height(HIST_H)
            .style(move |_| container::Style {
                border: Border {
                    radius: 14.0.into(),
                    ..Default::default()
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(2.0, 3.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

            list = list.push(card);
        }
    }

    let body = column![
        header,
        scrollable(list)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fill)
            .height(Length::Fixed(248.0)),
    ]
    .spacing(10)
    .width(Length::Fill);

    sekai_card(body.into(), 364.0, 13, c)
}

/// Formats a unix epoch timestamp as a compact local `HH:MM` ticket header tag.
fn time_label(ts: u64) -> String {
    let t = ts as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: localtime_r writes local wall-clock time into our stack `tm`.
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return format!("{:02}:{:02}", (ts / 3600) % 24, (ts / 60) % 60);
    }
    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
}

fn compact(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = chars
            .into_iter()
            .take(max_chars.saturating_sub(1))
            .collect();
        out.push('…');
        out
    }
}
