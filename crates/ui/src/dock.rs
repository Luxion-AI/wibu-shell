use crate::config::{ActiveAppIcon, load_app_icon_handle, match_app_icon_path};
use crate::desktop_info::DesktopExtras;
use crate::theme::hex_color;
use iced::widget::{
    Space, button, container, float, image, mouse_area, row, svg, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Radians, Shadow,
    Vector,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use wibu_proto::{AppEntry, NiriSnapshot, ThemePalette};

pub const DOCK_SZ: (u32, u32) = (1320, 108);
pub const DOCK_HOT_STRIP_H: i32 = 12;
const DOCK_HIDDEN_Y: f32 = 90.0;
const DOCK_OPEN_SECS: f32 = 0.28;
const DOCK_CLOSE_SECS: f32 = 0.22;
const AUTO_HIDE_GRACE: Duration = Duration::from_millis(850);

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

#[derive(Debug, Clone)]
pub enum DockMsg {
    PointerEnter,
    PointerExit,
    HoverKey(Option<String>),
    ToolSearch,
    ToolFiles,
    ToolMcTablet,
    ClickApp { window_ids: Vec<u64>, launch_id: Option<String> },
    TogglePin,
    MediaToggle,
}

#[derive(Debug, Clone)]
pub struct DockAppItem {
    pub key: String,
    pub label: String,
    pub icon: ActiveAppIcon,
    pub launch_id: Option<String>,
    pub window_ids: Vec<u64>,
    pub is_focused: bool,
}

pub struct DockState {
    pub pinned: bool,
    pub hovering: bool,
    pub hovered_key: Option<String>,
    pub hidden: bool,
    pub y_offset: f32,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    leave_at: Option<Instant>,
    icon_cache: HashMap<String, ActiveAppIcon>,
    items: Vec<DockAppItem>,
}

impl Default for DockState {
    fn default() -> Self {
        Self::new()
    }
}

impl DockState {
    pub fn new() -> Self {
        Self {
            pinned: false,
            hovering: false,
            hovered_key: None,
            hidden: false,
            y_offset: DOCK_HIDDEN_Y,
            open_started: Some(Instant::now()),
            close_started: None,
            leave_at: None,
            icon_cache: HashMap::new(),
            items: Vec::new(),
        }
    }

    pub fn clear_icon_cache(&mut self) {
        self.icon_cache.clear();
    }

    pub fn has_active_animation(&self) -> bool {
        self.open_started.is_some()
            || self.close_started.is_some()
            || (!self.pinned && !self.hovering && self.leave_at.is_some() && !self.hidden)
    }

    pub fn start_reveal(&mut self) {
        if !self.hidden && self.close_started.is_none() {
            return;
        }
        self.hidden = false;
        self.close_started = None;
        self.leave_at = None;
        self.open_started = Some(Instant::now());
    }

    pub fn start_hide(&mut self) {
        if self.pinned || self.hidden || self.close_started.is_some() {
            return;
        }
        self.open_started = None;
        self.close_started = Some(Instant::now());
    }

    pub fn on_pointer_enter(&mut self) {
        self.hovering = true;
        self.leave_at = None;
        self.start_reveal();
    }

    pub fn on_pointer_exit(&mut self) {
        self.hovering = false;
        self.hovered_key = None;
        if !self.pinned {
            self.leave_at = Some(Instant::now());
        }
    }

    pub fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
        if self.pinned {
            self.start_reveal();
        } else if !self.hovering {
            self.leave_at = Some(Instant::now());
        }
    }

    /// Returns `true` when auto-hide finishes sinking (caller shrinks Wayland input region).
    pub fn step_animation(&mut self, now: Instant) -> bool {
        if !self.pinned
            && !self.hovering
            && !self.hidden
            && let Some(t_leave) = self.leave_at
            && now.saturating_duration_since(t_leave) >= AUTO_HIDE_GRACE
        {
            self.leave_at = None;
            self.start_hide();
        }

        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / DOCK_OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            let k = 1.0 + 1.45 * inv.powi(3) + 0.45 * inv.powi(2);
            self.y_offset = (1.0 - k) * DOCK_HIDDEN_Y;
            if t >= 1.0 {
                self.open_started = None;
                self.y_offset = 0.0;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / DOCK_CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.4 + 0.6 * t);
            self.y_offset = k * DOCK_HIDDEN_Y;
            if t >= 1.0 {
                self.close_started = None;
                self.hidden = true;
                self.y_offset = DOCK_HIDDEN_Y;
                return true;
            }
        }
        false
    }

    fn resolve_icon(&mut self, apps: &[AppEntry], key: &str, direct_path: Option<&str>) -> ActiveAppIcon {
        if let Some(cached) = self.icon_cache.get(key) {
            return cached.clone();
        }
        let icon = direct_path
            .map(load_app_icon_handle)
            .or_else(|| match_app_icon_path(apps, key).map(|p| load_app_icon_handle(&p)))
            .unwrap_or(ActiveAppIcon::None);
        if !matches!(icon, ActiveAppIcon::None) {
            self.icon_cache.insert(key.to_string(), icon.clone());
        }
        icon
    }

    /// Rebuilds the ordered Dock app list: smart default pinned apps + all open Niri windows (deduped).
    pub fn rebuild_items(&mut self, apps: &[AppEntry], niri: &NiriSnapshot) {
        let mut items: Vec<DockAppItem> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        // Preferred pinned slots (shown if installed or currently running).
        let preferred: [&[&str]; 3] = [
            &["firefox", "org.mozilla.firefox"],
            &["alacritty", "kitty"],
            &["vesktop", "discord"],
        ];

        // Group running windows by normalized app_id.
        let mut win_groups: HashMap<String, (String, Vec<u64>, bool)> = HashMap::new();
        let mut win_order: Vec<String> = Vec::new();
        for w in &niri.windows {
            let Some(raw_id) = w.app_id.as_deref() else {
                continue;
            };
            let norm = raw_id.trim().to_ascii_lowercase();
            if norm.is_empty() {
                continue;
            }
            if !win_groups.contains_key(&norm) {
                win_order.push(norm.clone());
            }
            let entry = win_groups
                .entry(norm)
                .or_insert_with(|| (raw_id.to_string(), Vec::new(), false));
            entry.1.push(w.id);
            if w.is_focused {
                entry.2 = true;
            }
        }

        // 1. Add preferred pinned apps first.
        for aliases in preferred {
            let running_match = win_order
                .iter()
                .find(|norm| aliases.iter().any(|a| norm.contains(a)))
                .cloned();
            let desktop_match = apps.iter().find(|a| {
                let id = a.id.to_ascii_lowercase();
                let nm = a.name.to_ascii_lowercase();
                aliases.iter().any(|al| id.contains(al) || nm.contains(al))
            });
            if running_match.is_none() && desktop_match.is_none() {
                continue;
            }
            let key = running_match
                .clone()
                .unwrap_or_else(|| aliases[0].to_string());
            if !seen.insert(key.clone()) {
                continue;
            }
            let (window_ids, is_focused) = running_match
                .as_ref()
                .and_then(|k| win_groups.get(k))
                .map(|g| (g.1.clone(), g.2))
                .unwrap_or_default();
            let launch_id = desktop_match.map(|a| a.id.clone());
            let label = desktop_match
                .map(|a| a.name.clone())
                .unwrap_or_else(|| key.clone());
            let direct_icon = desktop_match.and_then(|a| a.icon_path.as_deref());
            let icon = self.resolve_icon(apps, &key, direct_icon);
            items.push(DockAppItem {
                key,
                label,
                icon,
                launch_id,
                window_ids,
                is_focused,
            });
        }

        // 2. Append any other running app windows (including Chromium PWAs with real icons!).
        for norm in win_order {
            if seen.contains(&norm) {
                continue;
            }
            let Some((raw_id, window_ids, is_focused)) = win_groups.get(&norm) else {
                continue;
            };
            seen.insert(norm.clone());
            let matched = apps.iter().find(|a| {
                let id = a.id.to_ascii_lowercase();
                let nm = a.name.to_ascii_lowercase();
                let short = norm.rsplit('.').next().unwrap_or(&norm);
                id == norm
                    || id == format!("{norm}.desktop")
                    || id.ends_with(&format!(".{short}.desktop"))
                    || nm == norm
                    || nm == short
            });
            let direct_icon = matched.and_then(|a| a.icon_path.as_deref());
            let icon = self.resolve_icon(apps, raw_id, direct_icon);
            let label = matched
                .map(|a| a.name.clone())
                .unwrap_or_else(|| raw_id.rsplit('.').next().unwrap_or(raw_id).to_string());
            items.push(DockAppItem {
                key: norm,
                label,
                icon,
                launch_id: matched.map(|a| a.id.clone()),
                window_ids: window_ids.clone(),
                is_focused: *is_focused,
            });
        }

        self.items = items;
    }

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        extras: &'a DesktopExtras,
    ) -> Element<'a, DockMsg> {
        let rim = hex_color(&palette.sticker_border);
        let shadow_col = hex_color(&palette.sticker_shadow);
        let white = hex_color(&palette.light_surface);
        let light_var = hex_color(&palette.light_surface_var);
        let primary = hex_color(&palette.primary);
        let accent_hi = hex_color(&palette.light_accent);
        let on_primary = hex_color(&palette.on_primary);
        let green = hex_color(&palette.green);

        let mut bar_row = row![].spacing(8).align_y(Alignment::Center);

        // Tools: Search (Launcher), Files (Thunar), MC Tablet
        bar_row = bar_row.push(self.tool_key(
            "tool:search",
            "\u{e8b6}",
            primary,
            accent_hi,
            on_primary,
            rim,
            white,
            DockMsg::ToolSearch,
        ));
        bar_row = bar_row.push(self.tool_key(
            "tool:files",
            "\u{e2c7}",
            mix(primary, white, 0.45),
            accent_hi,
            on_primary,
            rim,
            white,
            DockMsg::ToolFiles,
        ));
        bar_row = bar_row.push(self.tool_key(
            "tool:mc",
            "\u{e875}",
            hex_color(&palette.tertiary),
            accent_hi,
            on_primary,
            rim,
            white,
            DockMsg::ToolMcTablet,
        ));

        if !self.items.is_empty() {
            bar_row = bar_row.push(divider(rim));
        }

        for item in &self.items {
            let hovered = self.hovered_key.as_deref() == Some(item.key.as_str());
            let running = !item.window_ids.is_empty();
            let count = item.window_ids.len();
            let key_clone = item.key.clone();
            let msg = DockMsg::ClickApp {
                window_ids: item.window_ids.clone(),
                launch_id: item.launch_id.clone(),
            };

            let icon_el: Element<'a, DockMsg> = match &item.icon {
                ActiveAppIcon::Png(h) => image(h.clone())
                    .width(28.0)
                    .height(28.0)
                    .content_fit(ContentFit::Contain)
                    .into(),
                ActiveAppIcon::Svg(h) => svg(h.clone())
                    .width(28.0)
                    .height(28.0)
                    .content_fit(ContentFit::Contain)
                    .into(),
                ActiveAppIcon::None => text(
                    item.label
                        .chars()
                        .next()
                        .unwrap_or('?')
                        .to_ascii_uppercase()
                        .to_string(),
                )
                .font(BOLD_FONT)
                .size(17.0)
                .color(on_primary)
                .into(),
            };

            let bg = if item.is_focused {
                v_grad(mix(accent_hi, white, 0.35), mix(primary, white, 0.25))
            } else if hovered {
                Background::Color(mix(primary, white, 0.55))
            } else {
                Background::Color(if running { white } else { mix(light_var, white, 0.4) })
            };

            let keycap = button(
                container(icon_el)
                    .width(42.0)
                    .height(42.0)
                    .center_x(42.0)
                    .center_y(42.0),
            )
            .padding(0)
            .on_press(msg)
            .style(move |_, _| button::Style {
                background: Some(bg),
                border: Border {
                    color: if item.is_focused { rim } else { Color { a: 0.55, ..rim } },
                    width: if item.is_focused { 2.2 } else { 1.4 },
                    radius: 13.0.into(),
                },
                shadow: if item.is_focused {
                    Shadow {
                        color: shadow_col,
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 0.0,
                    }
                } else {
                    Shadow::default()
                },
                text_color: on_primary,
                ..Default::default()
            });

            // Active/running indicator dot directly underneath the icon
            let dot_el: Element<'a, DockMsg> = if item.is_focused {
                container(Space::new())
                    .width(14.0)
                    .height(5.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(primary)),
                        border: Border {
                            color: rim,
                            width: 1.2,
                            radius: 3.0.into(),
                        },
                        ..Default::default()
                    })
                    .into()
            } else if running {
                container(Space::new())
                    .width(6.0)
                    .height(6.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(green)),
                        border: Border {
                            color: rim,
                            width: 1.0,
                            radius: 3.0.into(),
                        },
                        ..Default::default()
                    })
                    .into()
            } else {
                Space::new().width(6.0).height(5.0).into()
            };

            let tile_col = if count > 1 {
                iced::widget::column![
                    keycap,
                    row![
                        dot_el,
                        text(format!("{count}"))
                            .size(8.5)
                            .font(BOLD_FONT)
                            .color(rim),
                    ]
                    .spacing(3)
                    .align_y(Alignment::Center),
                ]
                .spacing(2)
                .align_x(Alignment::Center)
            } else {
                iced::widget::column![keycap, dot_el]
                    .spacing(3)
                    .align_x(Alignment::Center)
            };

            let lifted: Element<'a, DockMsg> = if hovered {
                float(tile_col).translate(|_, _| Vector::new(0.0, -5.0)).into()
            } else {
                tile_col.into()
            };

            // Fixed stationary hitbox wrapping the lifted icon so hover lift never triggers on_exit jitter!
            let slot = container(lifted)
                .width(44.0)
                .height(60.0)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Bottom);

            let wrapped = mouse_area(slot)
                .on_enter(DockMsg::HoverKey(Some(key_clone)))
                .on_exit(DockMsg::HoverKey(None));

            bar_row = bar_row.push(wrapped);
        }

        // Right divider + Pin toggle + Media toggle
        bar_row = bar_row.push(divider(rim));
        bar_row = bar_row.push(self.tool_key(
            "tool:pin",
            if self.pinned { "\u{f10d}" } else { "\u{f026}" },
            if self.pinned { primary } else { white },
            accent_hi,
            if self.pinned { on_primary } else { rim },
            rim,
            white,
            DockMsg::TogglePin,
        ));

        if !extras.media_title.trim().is_empty() {
            bar_row = bar_row.push(self.tool_key(
                "tool:media",
                if extras.media_playing { "\u{e034}" } else { "\u{e037}" },
                if extras.media_playing { primary } else { white },
                accent_hi,
                on_primary,
                rim,
                white,
                DockMsg::MediaToggle,
            ));
        }

        // Authentic SekaiPop floating Dock pill: thick white ring + 2.8px sticker_border + 4px hard shadow!
        let pill_body = container(bar_row)
            .padding([4, 16])
            .style(move |_| container::Style {
                background: Some(v_grad(white, mix(light_var, white, 0.52))),
                border: Border {
                    radius: 22.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });

        let pill = container(pill_body)
            .padding(3.5)
            .style(move |_| container::Style {
                background: Some(Background::Color(white)),
                border: Border {
                    color: rim,
                    width: 2.6,
                    radius: 25.5.into(),
                },
                shadow: Shadow {
                    color: shadow_col,
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let dy = self.y_offset;
        let dock_wrap = float(
            container(pill)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 10.0,
                    left: 0.0,
                }),
        )
        .translate(move |_, _| Vector::new(0.0, dy));

        mouse_area(
            container(dock_wrap)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_enter(DockMsg::PointerEnter)
        .on_exit(DockMsg::PointerExit)
        .into()
    }

    #[allow(clippy::too_many_arguments)]
    fn tool_key<'a>(
        &'a self,
        id: &'static str,
        icon_cp: &'static str,
        bg: Color,
        hover_bg: Color,
        fg: Color,
        rim: Color,
        _white: Color,
        msg: DockMsg,
    ) -> Element<'a, DockMsg> {
        let hovered = self.hovered_key.as_deref() == Some(id);
        let btn = button(
            container(
                text(icon_cp)
                    .font(MS_FONT)
                    .size(22.0)
                    .color(fg)
                    .line_height(1.0)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .width(42.0)
            .height(42.0)
            .center_x(42.0)
            .center_y(42.0),
        )
        .padding(0)
        .on_press(msg)
        .style(move |_, st| {
            let c = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                hover_bg
            } else {
                bg
            };
            button::Style {
                background: Some(Background::Color(c)),
                border: Border {
                    color: rim,
                    width: 1.8,
                    radius: 13.0.into(),
                },
                text_color: fg,
                ..Default::default()
            }
        });

        let col = iced::widget::column![btn, Space::new().height(5.0)]
            .spacing(3)
            .align_x(Alignment::Center);
        let lifted: Element<'a, DockMsg> = if hovered {
            float(col).translate(|_, _| Vector::new(0.0, -5.0)).into()
        } else {
            col.into()
        };
        let slot = container(lifted)
            .width(44.0)
            .height(60.0)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Bottom);
        mouse_area(slot)
            .on_enter(DockMsg::HoverKey(Some(id.to_string())))
            .on_exit(DockMsg::HoverKey(None))
            .into()
    }
}

fn divider<'a, M: 'a>(rim: Color) -> Element<'a, M> {
    container(Space::new().width(2.0).height(34.0))
        .padding([0, 2])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.28, ..rim })),
            border: Border {
                radius: 2.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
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
