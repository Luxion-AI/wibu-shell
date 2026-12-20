use crate::config::{ActiveAppIcon, load_app_icon_handle, match_app_icon_path};
use crate::desktop_info::DesktopExtras;
use crate::theme::hex_color;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, row, svg, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Point, Radians,
    Rectangle, Shadow, Size, Vector, mouse,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use wibu_proto::{AppEntry, NiriSnapshot, ThemePalette};

/// Generous width & headroom so the inline album-art media strip + tooltip strip + wave hover never clip.
pub const DOCK_SZ: (u32, u32) = (1520, 146);
pub const DOCK_HOT_STRIP_H: i32 = 12;
const DOCK_HIDDEN_Y: f32 = 96.0;
const DOCK_OPEN_SECS: f32 = 0.30;
const DOCK_CLOSE_SECS: f32 = 0.22;
const AUTO_HIDE_GRACE: Duration = Duration::from_millis(900);

const BASE_KEY: f32 = 42.0;
const SLOT_W: f32 = 52.0;
const SLOT_H: f32 = 64.0;
const MAX_LIFT: f32 = 9.0;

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
    MediaPrev,
    MediaNext,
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
    pub eq_phase: f32,
    lifts: HashMap<String, f32>,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    leave_at: Option<Instant>,
    last_tick: Instant,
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
            eq_phase: 0.0,
            lifts: HashMap::new(),
            open_started: Some(Instant::now()),
            close_started: None,
            leave_at: None,
            last_tick: Instant::now(),
            icon_cache: HashMap::new(),
            items: Vec::new(),
        }
    }

    pub fn clear_icon_cache(&mut self) {
        self.icon_cache.clear();
    }

    pub fn has_active_animation(&self) -> bool {
        if self.open_started.is_some()
            || self.close_started.is_some()
            || (!self.pinned && !self.hovering && self.leave_at.is_some() && !self.hidden)
        {
            return true;
        }
        let keys = self.ordered_keys();
        let target_idx = self
            .hovered_key
            .as_deref()
            .and_then(|hk| keys.iter().position(|k| k == hk));
        for (i, k) in keys.iter().enumerate() {
            let cur = self.lifts.get(k).copied().unwrap_or(0.0);
            let tgt = wave_target(i, target_idx);
            if (tgt - cur).abs() > 0.01 {
                return true;
            }
        }
        false
    }

    pub fn start_reveal(&mut self) {
        if !self.hidden && self.close_started.is_none() {
            return;
        }
        self.hidden = false;
        self.close_started = None;
        self.leave_at = None;
        self.open_started = Some(Instant::now());
        self.last_tick = Instant::now();
    }

    pub fn start_hide(&mut self) {
        if self.pinned || self.hidden || self.close_started.is_some() {
            return;
        }
        self.open_started = None;
        self.close_started = Some(Instant::now());
        self.last_tick = Instant::now();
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

    fn ordered_keys(&self) -> Vec<String> {
        let mut keys = vec![
            "tool:search".to_string(),
            "tool:files".to_string(),
            "tool:mc".to_string(),
        ];
        for it in &self.items {
            keys.push(it.key.clone());
        }
        keys.push("tool:pin".to_string());
        keys
    }

    /// Returns `true` when auto-hide finishes sinking (caller shrinks Wayland input region).
    pub fn step_animation(&mut self, now: Instant) -> bool {
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_tick = now;

        let keys = self.ordered_keys();
        let target_idx = self
            .hovered_key
            .as_deref()
            .and_then(|hk| keys.iter().position(|k| k == hk));
        let alpha = 1.0 - (-dt * 18.0).exp();
        for (i, k) in keys.into_iter().enumerate() {
            let tgt = wave_target(i, target_idx);
            let cur = self.lifts.get(&k).copied().unwrap_or(0.0);
            let next = cur + (tgt - cur) * alpha;
            if (tgt - next).abs() < 0.008 {
                if tgt == 0.0 {
                    self.lifts.remove(&k);
                } else {
                    self.lifts.insert(k, tgt);
                }
            } else {
                self.lifts.insert(k, next);
            }
        }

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
            let k = 1.0 + 1.55 * inv.powi(3) + 0.55 * inv.powi(2);
            self.y_offset = (1.0 - k) * DOCK_HIDDEN_Y;
            if t >= 1.0 {
                self.open_started = None;
                self.y_offset = 0.0;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / DOCK_CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.38 + 0.62 * t);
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

    pub fn rebuild_items(&mut self, apps: &[AppEntry], niri: &NiriSnapshot) {
        let mut items: Vec<DockAppItem> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let preferred: [&[&str]; 3] = [
            &["firefox", "org.mozilla.firefox"],
            &["alacritty", "kitty"],
            &["vesktop", "discord"],
        ];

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
        album_art: Option<&'a iced::widget::image::Handle>,
    ) -> Element<'a, DockMsg> {
        let rim = hex_color(&palette.sticker_border);
        let shadow_col = hex_color(&palette.sticker_shadow);
        let deep = hex_color(&palette.deep);
        let primary_cont = hex_color(&palette.primary_cont);
        let white = hex_color(&palette.light_surface);
        let primary = hex_color(&palette.primary);
        let accent_hi = hex_color(&palette.light_accent);
        let on_primary = hex_color(&palette.on_primary);
        let fg = hex_color(&palette.fg);
        let green = hex_color(&palette.green);
        let yellow = hex_color(&palette.yellow);
        let tertiary = hex_color(&palette.tertiary);

        let mut bar_row = row![].spacing(4).align_y(Alignment::Center);

        // Tactile gradient tool keycaps (pop cleanly against dark wallpaper-tinted enamel capsule!)
        bar_row = bar_row.push(self.tool_key(
            "tool:search",
            "\u{e8b6}",
            v_grad(accent_hi, primary),
            on_primary,
            rim,
            shadow_col,
            DockMsg::ToolSearch,
        ));
        bar_row = bar_row.push(self.tool_key(
            "tool:files",
            "\u{e2c7}",
            v_grad(mix(yellow, white, 0.35), yellow),
            deep,
            rim,
            shadow_col,
            DockMsg::ToolFiles,
        ));
        bar_row = bar_row.push(self.tool_key(
            "tool:mc",
            "\u{e875}",
            v_grad(mix(tertiary, white, 0.35), tertiary),
            deep,
            rim,
            shadow_col,
            DockMsg::ToolMcTablet,
        ));

        if !self.items.is_empty() {
            bar_row = bar_row.push(divider(primary));
        }

        for item in &self.items {
            let hovered = self.hovered_key.as_deref() == Some(item.key.as_str());
            let lift = self.lifts.get(&item.key).copied().unwrap_or(0.0);
            let running = !item.window_ids.is_empty();
            let count = item.window_ids.len();
            let key_clone = item.key.clone();
            let msg = DockMsg::ClickApp {
                window_ids: item.window_ids.clone(),
                launch_id: item.launch_id.clone(),
            };

            let icon_sz = 27.0 + lift * 4.5;
            let icon_el: Element<'a, DockMsg> = match &item.icon {
                ActiveAppIcon::Png(h) => image(h.clone())
                    .width(icon_sz)
                    .height(icon_sz)
                    .content_fit(ContentFit::Contain)
                    .into(),
                ActiveAppIcon::Svg(h) => svg(h.clone())
                    .width(icon_sz)
                    .height(icon_sz)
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
                .size(18.0 + lift * 2.0)
                .color(if item.is_focused { on_primary } else { fg })
                .into(),
            };

            let key_sz = BASE_KEY + lift * 4.5;
            let bg = if item.is_focused {
                v_grad(mix(accent_hi, white, 0.35), primary)
            } else if hovered {
                v_grad(mix(primary_cont, primary, 0.45), primary_cont)
            } else if running {
                v_grad(mix(primary_cont, deep, 0.25), mix(deep, primary_cont, 0.15))
            } else {
                Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))
            };

            let cap_inner = button(
                container(icon_el)
                    .width(key_sz)
                    .height(key_sz)
                    .center_x(key_sz)
                    .center_y(key_sz),
            )
            .padding(0)
            .on_press(msg)
            .style(move |_, _| button::Style {
                background: Some(bg),
                border: Border {
                    color: if item.is_focused {
                        white
                    } else if hovered {
                        accent_hi
                    } else {
                        Color { a: 0.42, ..primary }
                    },
                    width: if item.is_focused { 2.2 } else { 1.4 },
                    radius: 14.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.32),
                    offset: Vector::new(0.0, if item.is_focused { 1.5 } else { 3.0 }),
                    blur_radius: 0.0,
                },
                text_color: fg,
                ..Default::default()
            });

            // Stacked peeking paper sheet behind multi-window apps
            let cap_visual: Element<'a, DockMsg> = if count > 1 {
                let sheet = container(Space::new().width(key_sz - 6.0).height(key_sz - 6.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(mix(primary, white, 0.35))),
                        border: Border {
                            color: white,
                            width: 1.2,
                            radius: 11.0.into(),
                        },
                        ..Default::default()
                    });
                let offset_sheet = float(sheet).translate(|_, _| Vector::new(3.0, -4.0));
                iced::widget::stack![offset_sheet, cap_inner].into()
            } else {
                cap_inner.into()
            };

            // Signature 45° rotated rhythm diamond indicator!
            let dot_el: Element<'a, DockMsg> = Canvas::new(RunDiamondCanvas {
                mode: if item.is_focused {
                    RunDotMode::Focused
                } else if running {
                    RunDotMode::Running
                } else {
                    RunDotMode::None
                },
                focused_col: accent_hi,
                running_col: green,
                rim: white,
            })
            .width(Length::Fixed(14.0))
            .height(Length::Fixed(12.0))
            .into();

            let tile_col = column![cap_visual, dot_el]
                .spacing(2)
                .align_x(Alignment::Center);

            // Stable widget tree (no Float <-> Column swap on hover!) -> zero hover jitter!
            let lift_pad = (lift * MAX_LIFT).max(0.0);
            let lifted = container(tile_col).padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: lift_pad,
                left: 0.0,
            });

            let slot = container(lifted)
                .width(SLOT_W)
                .height(SLOT_H)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Bottom);

            bar_row = bar_row.push(
                mouse_area(slot)
                    .on_enter(DockMsg::HoverKey(Some(key_clone)))
                    .on_exit(DockMsg::HoverKey(None)),
            );
        }

        bar_row = bar_row.push(divider(primary));

        bar_row = bar_row.push(self.tool_key(
            "tool:pin",
            if self.pinned { "\u{f10d}" } else { "\u{f026}" },
            if self.pinned {
                v_grad(accent_hi, primary)
            } else {
                v_grad(mix(primary_cont, deep, 0.2), deep)
            },
            if self.pinned { on_primary } else { accent_hi },
            if self.pinned { white } else { Color { a: 0.45, ..primary } },
            shadow_col,
            DockMsg::TogglePin,
        ));

        // Inline Mini Media Player Capsule (real album art + title + Prev/Play-Pause/Next + live EQ!)
        if !extras.media_title.trim().is_empty() {
            bar_row = bar_row.push(divider(primary));
            bar_row = bar_row.push(self.media_strip(
                extras,
                album_art,
                primary,
                accent_hi,
                on_primary,
                primary_cont,
                deep,
                white,
                fg,
            ));
        }

        // Signature Wibu-Shell Enamel Dock Capsule:
        // Deep wallpaper-tinted tonal enamel body + luminous primary hairline + crisp white ring + hard shadow!
        let pill_body = container(bar_row)
            .padding(iced::Padding {
                top: 0.0,
                right: 14.0,
                bottom: 5.0,
                left: 14.0,
            })
            .style(move |_| container::Style {
                background: Some(v_grad(mix(primary_cont, deep, 0.42), deep)),
                border: Border {
                    color: Color { a: 0.42, ..accent_hi },
                    width: 1.3,
                    radius: 21.0.into(),
                },
                ..Default::default()
            });

        let pill = container(pill_body)
            .padding(3.6)
            .style(move |_| container::Style {
                background: Some(Background::Color(white)),
                border: Border {
                    color: rim,
                    width: 2.8,
                    radius: 25.0.into(),
                },
                shadow: Shadow {
                    color: shadow_col,
                    offset: Vector::new(0.0, 5.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        // Floating tooltip strip cleanly above the pill
        let hovered_label: Option<String> = self.hovered_key.as_deref().and_then(|hk| match hk {
            "tool:search" => Some("Launcher".into()),
            "tool:files" => Some("Files".into()),
            "tool:mc" => Some("MC Tablet".into()),
            "tool:pin" => Some(if self.pinned { "Pinned" } else { "Auto-Hide" }.into()),
            other => self.items.iter().find(|it| it.key == other).map(|it| {
                if it.window_ids.len() > 1 {
                    format!("{} ({})", compact_name(&it.label, 18), it.window_ids.len())
                } else {
                    compact_name(&it.label, 18)
                }
            }),
        });

        let tip_strip: Element<'a, DockMsg> = if let Some(lbl) = hovered_label {
            tooltip_pill(lbl, white, rim, shadow_col, deep)
        } else {
            Space::new().height(26.0).into()
        };

        let dy = self.y_offset;
        let dock_stack = column![tip_strip, pill]
            .spacing(6)
            .align_x(Alignment::Center);

        let dock_wrap = float(
            container(dock_stack)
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
        bg: Background,
        fg: Color,
        border_col: Color,
        shadow_col: Color,
        msg: DockMsg,
    ) -> Element<'a, DockMsg> {
        let lift = self.lifts.get(id).copied().unwrap_or(0.0);
        let key_sz = BASE_KEY + lift * 4.5;
        let btn = button(
            container(
                text(icon_cp)
                    .font(MS_FONT)
                    .size(21.0 + lift * 2.5)
                    .color(fg)
                    .line_height(1.0)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .width(key_sz)
            .height(key_sz)
            .center_x(key_sz)
            .center_y(key_sz),
        )
        .padding(0)
        .on_press(msg)
        .style(move |_, _| button::Style {
            background: Some(bg),
            border: Border {
                color: border_col,
                width: 1.8,
                radius: 14.0.into(),
            },
            shadow: Shadow {
                color: shadow_col,
                offset: Vector::new(0.0, 2.5),
                blur_radius: 0.0,
            },
            text_color: fg,
            ..Default::default()
        });

        let col = column![btn, Space::new().height(12.0)]
            .spacing(2)
            .align_x(Alignment::Center);
        let lift_pad = (lift * MAX_LIFT).max(0.0);
        let lifted = container(col).padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom: lift_pad,
            left: 0.0,
        });

        let slot = container(lifted)
            .width(SLOT_W)
            .height(SLOT_H)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Bottom);
        mouse_area(slot)
            .on_enter(DockMsg::HoverKey(Some(id.to_string())))
            .on_exit(DockMsg::HoverKey(None))
            .into()
    }

    #[allow(clippy::too_many_arguments)]
    fn media_strip<'a>(
        &'a self,
        extras: &'a DesktopExtras,
        album_art: Option<&'a iced::widget::image::Handle>,
        primary: Color,
        accent_hi: Color,
        on_primary: Color,
        primary_cont: Color,
        deep: Color,
        white: Color,
        fg: Color,
    ) -> Element<'a, DockMsg> {
        let art_el: Element<'a, DockMsg> = if let Some(h) = album_art {
            container(
                image((*h).clone())
                    .width(34.0)
                    .height(34.0)
                    .content_fit(ContentFit::Cover),
            )
            .width(34.0)
            .height(34.0)
            .clip(true)
            .style(move |_| container::Style {
                border: Border {
                    color: white,
                    width: 1.4,
                    radius: 9.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            container(
                Canvas::new(MiniEqCanvas {
                    phase: self.eq_phase,
                    color: on_primary,
                })
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0)),
            )
            .width(34.0)
            .height(34.0)
            .center_x(34.0)
            .center_y(34.0)
            .style(move |_| container::Style {
                background: Some(v_grad(accent_hi, primary)),
                border: Border {
                    color: white,
                    width: 1.4,
                    radius: 9.0.into(),
                },
                ..Default::default()
            })
            .into()
        };

        let title = compact_name(&extras.media_title, 19);
        let artist = if extras.media_artist.trim().is_empty() {
            if extras.media_playing { "Playing" } else { "Paused" }.to_string()
        } else {
            compact_name(&extras.media_artist, 19)
        };

        let mini_btn = |cp: &'static str, filled: bool, msg: DockMsg| -> Element<'a, DockMsg> {
            button(
                container(
                    text(cp)
                        .font(MS_FONT)
                        .size(if filled { 18.0 } else { 16.0 })
                        .color(if filled { on_primary } else { fg })
                        .line_height(1.0),
                )
                .width(if filled { 28.0 } else { 24.0 })
                .height(if filled { 28.0 } else { 24.0 })
                .center_x(if filled { 28.0 } else { 24.0 })
                .center_y(if filled { 28.0 } else { 24.0 }),
            )
            .padding(0)
            .on_press(msg)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(if filled {
                        v_grad(if hov { white } else { accent_hi }, primary)
                    } else if hov {
                        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))
                    } else {
                        Background::Color(Color::TRANSPARENT)
                    }),
                    border: Border {
                        color: if filled { white } else { Color::TRANSPARENT },
                        width: if filled { 1.2 } else { 0.0 },
                        radius: 999.0.into(),
                    },
                    text_color: fg,
                    ..Default::default()
                }
            })
            .into()
        };

        let strip_body = container(
            row![
                art_el,
                column![
                    text(title).size(11.0).font(BOLD_FONT).color(white).line_height(1.05),
                    text(artist)
                        .size(9.5)
                        .font(MED_FONT)
                        .color(Color { a: 0.78, ..accent_hi })
                        .line_height(1.05),
                ]
                .spacing(2),
                Space::new().width(2.0),
                mini_btn("\u{e045}", false, DockMsg::MediaPrev),
                mini_btn(
                    if extras.media_playing { "\u{e034}" } else { "\u{e037}" },
                    true,
                    DockMsg::MediaToggle,
                ),
                mini_btn("\u{e044}", false, DockMsg::MediaNext),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .style(move |_| container::Style {
            background: Some(v_grad(mix(primary_cont, deep, 0.25), deep)),
            border: Border {
                color: Color { a: 0.42, ..primary },
                width: 1.4,
                radius: 15.0.into(),
            },
            ..Default::default()
        });

        container(strip_body)
            .height(SLOT_H)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 10.0,
                left: 2.0,
            })
            .align_y(iced::alignment::Vertical::Bottom)
            .into()
    }
}

#[derive(Clone, Copy)]
enum RunDotMode {
    None,
    Running,
    Focused,
}

struct RunDiamondCanvas {
    mode: RunDotMode,
    focused_col: Color,
    running_col: Color,
    rim: Color,
}

impl<M> canvas::Program<M> for RunDiamondCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if matches!(self.mode, RunDotMode::None) {
            return Vec::new();
        }
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let (r, fill) = match self.mode {
            RunDotMode::Focused => (5.0, self.focused_col),
            RunDotMode::Running => (3.8, self.running_col),
            RunDotMode::None => return Vec::new(),
        };
        let path = Path::new(|b| {
            b.move_to(Point::new(cx, cy - r));
            b.line_to(Point::new(cx + r, cy));
            b.line_to(Point::new(cx, cy + r));
            b.line_to(Point::new(cx - r, cy));
            b.close();
        });
        frame.fill(&path, fill);
        frame.stroke(&path, Stroke::default().with_color(self.rim).with_width(1.3));
        vec![frame.into_geometry()]
    }
}

struct MiniEqCanvas {
    phase: f32,
    color: Color,
}

impl<M> canvas::Program<M> for MiniEqCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let bw = 3.2;
        let gap = 2.2;
        for i in 0..3 {
            let s = (self.phase * 6.5 + (i as f32) * 1.8).sin() * 0.5 + 0.5;
            let h = 5.0 + s * (bounds.height - 6.0);
            let x = 1.5 + (i as f32) * (bw + gap);
            let y = (bounds.height - h) * 0.5;
            frame.fill(
                &Path::rounded_rectangle(Point::new(x, y), Size::new(bw, h), 1.6.into()),
                self.color,
            );
        }
        vec![frame.into_geometry()]
    }
}

fn wave_target(idx: usize, hovered: Option<usize>) -> f32 {
    let Some(h) = hovered else {
        return 0.0;
    };
    let d = idx.abs_diff(h) as f32;
    if d == 0.0 {
        1.0
    } else if d == 1.0 {
        0.48
    } else if d == 2.0 {
        0.16
    } else {
        0.0
    }
}

fn tooltip_pill<'a, M: 'a>(
    label: String,
    white: Color,
    rim: Color,
    shadow_col: Color,
    fg: Color,
) -> Element<'a, M> {
    container(
        container(text(label).size(10.5).font(BOLD_FONT).color(fg))
            .padding([3, 10])
            .style(move |_| container::Style {
                background: Some(Background::Color(white)),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )
    .padding(2.0)
    .style(move |_| container::Style {
        background: Some(Background::Color(white)),
        border: Border {
            color: rim,
            width: 2.0,
            radius: 999.0.into(),
        },
        shadow: Shadow {
            color: shadow_col,
            offset: Vector::new(0.0, 2.0),
            blur_radius: 0.0,
        },
        ..Default::default()
    })
    .into()
}

fn divider<'a, M: 'a>(accent: Color) -> Element<'a, M> {
    container(
        container(Space::new().width(2.0).height(30.0)).style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.35, ..accent })),
            border: Border {
                radius: 2.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }),
    )
    .padding(iced::Padding {
        top: 0.0,
        right: 3.0,
        bottom: 10.0,
        left: 3.0,
    })
    .height(SLOT_H)
    .align_y(iced::alignment::Vertical::Bottom)
    .into()
}

fn compact_name(s: &str, max_chars: usize) -> String {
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
