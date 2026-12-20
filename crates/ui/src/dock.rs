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
use std::process::Command;
use std::time::{Duration, Instant};
use wibu_proto::{AppEntry, NiriSnapshot, ThemePalette};

/// Generous width & headroom so the inline album-art media strip + tooltip strip + wave hover never clip.
pub const DOCK_SZ: (u32, u32) = (1520, 146);
pub const DOCK_POPUP_SZ: (u32, u32) = (1520, 480);
pub const DOCK_HOT_STRIP_H: i32 = 12;
const DOCK_HIDDEN_Y: f32 = 96.0;
const DOCK_OPEN_SECS: f32 = 0.30;
const DOCK_CLOSE_SECS: f32 = 0.22;
const POPUP_OPEN_SECS: f32 = 0.22;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockPopup {
    None,
    Clipboard,
    Timer,
}

#[derive(Debug, Clone)]
pub struct ClipEntry {
    pub id: String,
    pub preview: String,
    pub is_image: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerTab {
    Timer,
    Stopwatch,
    Pomodoro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PomoPhase {
    Focus,
    ShortBreak,
    LongBreak,
}

impl PomoPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus",
            Self::ShortBreak => "Short Break",
            Self::LongBreak => "Long Break",
        }
    }

    pub fn secs(self) -> u64 {
        match self {
            Self::Focus => 25 * 60,
            Self::ShortBreak => 5 * 60,
            Self::LongBreak => 15 * 60,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DockTimerState {
    pub tab: TimerTab,
    // Countdown Timer
    pub timer_total_secs: u64,
    pub timer_left_ms: u64,
    pub timer_running: bool,
    // Stopwatch
    pub sw_elapsed_ms: u64,
    pub sw_running: bool,
    pub sw_laps: Vec<u64>,
    // Pomodoro
    pub pomo_phase: PomoPhase,
    pub pomo_left_ms: u64,
    pub pomo_running: bool,
    pub pomo_completed: u32,
}

impl Default for DockTimerState {
    fn default() -> Self {
        Self {
            tab: TimerTab::Timer,
            timer_total_secs: 5 * 60,
            timer_left_ms: 5 * 60 * 1000,
            timer_running: false,
            sw_elapsed_ms: 0,
            sw_running: false,
            sw_laps: Vec::new(),
            pomo_phase: PomoPhase::Focus,
            pomo_left_ms: PomoPhase::Focus.secs() * 1000,
            pomo_running: false,
            pomo_completed: 0,
        }
    }
}

impl DockTimerState {
    pub fn any_running(&self) -> bool {
        self.timer_running || self.sw_running || self.pomo_running
    }

    /// Advances active clocks by `dt_ms`. Returns optional `(summary, body)` notification when a countdown finishes.
    pub fn advance(&mut self, dt_ms: u64) -> Option<(String, String)> {
        let mut finished: Option<(String, String)> = None;
        if self.timer_running {
            if self.timer_left_ms <= dt_ms {
                self.timer_left_ms = 0;
                self.timer_running = false;
                finished = Some((
                    "Timer selesai!".into(),
                    format!("Hitung mundur {} menit telah berakhir.", self.timer_total_secs / 60),
                ));
            } else {
                self.timer_left_ms -= dt_ms;
            }
        }
        if self.sw_running {
            self.sw_elapsed_ms = self.sw_elapsed_ms.saturating_add(dt_ms);
        }
        if self.pomo_running {
            if self.pomo_left_ms <= dt_ms {
                self.pomo_running = false;
                let prev = self.pomo_phase;
                if prev == PomoPhase::Focus {
                    self.pomo_completed += 1;
                    self.pomo_phase = if self.pomo_completed.is_multiple_of(4) {
                        PomoPhase::LongBreak
                    } else {
                        PomoPhase::ShortBreak
                    };
                } else {
                    self.pomo_phase = PomoPhase::Focus;
                }
                self.pomo_left_ms = self.pomo_phase.secs() * 1000;
                finished = Some((
                    format!("Pomodoro {} selesai!", prev.label()),
                    format!("Lanjut sesi berikutnya: {}.", self.pomo_phase.label()),
                ));
            } else {
                self.pomo_left_ms -= dt_ms;
            }
        }
        finished
    }

    pub fn active_short_status(&self) -> Option<String> {
        if self.timer_running {
            Some(format_mmss(self.timer_left_ms.div_ceil(1000)))
        } else if self.pomo_running {
            Some(format_mmss(self.pomo_left_ms.div_ceil(1000)))
        } else if self.sw_running {
            Some(format_mmss(self.sw_elapsed_ms / 1000))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub enum DockMsg {
    PointerEnter,
    PointerExit,
    HoverKey(Option<String>),
    ToolSearch,
    ToolFiles,
    ToolMcTablet,
    ToolClipboard,
    ToolTimer,
    ClosePopup,
    ClipRefresh,
    ClipCopy { id: String, is_image: bool },
    ClipDelete(String),
    TimerSelectTab(TimerTab),
    TimerSetPreset(u64),
    TimerToggle,
    TimerReset,
    SwToggle,
    SwLap,
    SwReset,
    PomoToggle,
    PomoSkip,
    PomoReset,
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
    pub popup: DockPopup,
    pub popup_y: f32,
    popup_started: Option<Instant>,
    pub clip_entries: Vec<ClipEntry>,
    pub clip_missing: bool,
    pub timer: DockTimerState,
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
            hidden: true,
            y_offset: DOCK_HIDDEN_Y,
            eq_phase: 0.0,
            popup: DockPopup::None,
            popup_y: 0.0,
            popup_started: None,
            clip_entries: Vec::new(),
            clip_missing: false,
            timer: DockTimerState::default(),
            lifts: HashMap::new(),
            open_started: None,
            close_started: None,
            leave_at: None,
            last_tick: Instant::now(),
            icon_cache: HashMap::new(),
            items: Vec::new(),
        }
    }

    pub fn surface_size(&self) -> (u32, u32) {
        if self.popup != DockPopup::None {
            DOCK_POPUP_SZ
        } else {
            DOCK_SZ
        }
    }

    pub fn set_popup(&mut self, next: DockPopup) {
        if self.popup == next {
            self.popup = DockPopup::None;
            self.popup_started = None;
            self.popup_y = 0.0;
        } else {
            self.popup = next;
            self.popup_y = 22.0;
            self.popup_started = Some(Instant::now());
            self.start_reveal();
            if next == DockPopup::Timer {
                if self.timer.timer_running {
                    self.timer.tab = TimerTab::Timer;
                } else if self.timer.pomo_running {
                    self.timer.tab = TimerTab::Pomodoro;
                } else if self.timer.sw_running {
                    self.timer.tab = TimerTab::Stopwatch;
                }
            }
        }
    }

    pub fn close_popup(&mut self) {
        self.popup = DockPopup::None;
        self.popup_started = None;
        self.popup_y = 0.0;
    }

    pub fn clear_icon_cache(&mut self) {
        self.icon_cache.clear();
    }

    pub fn has_active_animation(&self) -> bool {
        if self.open_started.is_some()
            || self.close_started.is_some()
            || self.popup_started.is_some()
            || (!self.pinned
                && self.popup == DockPopup::None
                && !self.hovering
                && self.leave_at.is_some()
                && !self.hidden)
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
        if !self.hidden && self.y_offset <= 0.5 && self.close_started.is_none() {
            return;
        }
        self.hidden = false;
        self.close_started = None;
        self.leave_at = None;
        self.open_started = Some(Instant::now());
        self.last_tick = Instant::now();
    }

    pub fn start_hide(&mut self) {
        if self.pinned || self.popup != DockPopup::None || self.hidden || self.close_started.is_some() {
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
        if !self.pinned && self.popup == DockPopup::None {
            self.leave_at = Some(Instant::now());
        }
    }

    pub fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
        if self.pinned {
            self.start_reveal();
        } else if !self.hovering && self.popup == DockPopup::None {
            self.leave_at = Some(Instant::now());
        }
    }

    fn ordered_keys(&self) -> Vec<String> {
        let mut keys = vec![
            "tool:search".to_string(),
            "tool:files".to_string(),
            "tool:mc".to_string(),
            "tool:clipboard".to_string(),
            "tool:timer".to_string(),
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
            && self.popup == DockPopup::None
            && !self.hovering
            && !self.hidden
            && let Some(t_leave) = self.leave_at
            && now.saturating_duration_since(t_leave) >= AUTO_HIDE_GRACE
        {
            self.leave_at = None;
            self.start_hide();
        }

        if let Some(t0) = self.popup_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / POPUP_OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            let k = 1.0 + 1.45 * inv.powi(3) + 0.45 * inv.powi(2);
            self.popup_y = (1.0 - k) * 22.0;
            if t >= 1.0 {
                self.popup_started = None;
                self.popup_y = 0.0;
            }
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
        let secondary = hex_color(&palette.secondary);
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
        let clip_active = self.popup == DockPopup::Clipboard;
        bar_row = bar_row.push(self.tool_key(
            "tool:clipboard",
            "\u{e14d}",
            if clip_active {
                v_grad(white, accent_hi)
            } else {
                v_grad(mix(secondary, white, 0.32), secondary)
            },
            deep,
            if clip_active { white } else { rim },
            shadow_col,
            DockMsg::ToolClipboard,
        ));
        let timer_active = self.popup == DockPopup::Timer || self.timer.any_running();
        bar_row = bar_row.push(self.tool_key(
            "tool:timer",
            "\u{e425}",
            if timer_active {
                v_grad(mix(green, white, 0.45), green)
            } else {
                v_grad(mix(green, white, 0.25), mix(green, deep, 0.15))
            },
            deep,
            if timer_active { white } else { rim },
            shadow_col,
            DockMsg::ToolTimer,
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
            "tool:clipboard" => Some("Clipboard".into()),
            "tool:timer" => Some(
                self.timer
                    .active_short_status()
                    .map(|t| format!("Timer · {t}"))
                    .unwrap_or_else(|| "Timer & Pomodoro".into()),
            ),
            "tool:pin" => Some(if self.pinned { "Pinned" } else { "Auto-Hide" }.into()),
            other => self.items.iter().find(|it| it.key == other).map(|it| {
                if it.window_ids.len() > 1 {
                    format!("{} ({})", compact_name(&it.label, 18), it.window_ids.len())
                } else {
                    compact_name(&it.label, 18)
                }
            }),
        });

        let popup_el: Option<Element<'a, DockMsg>> = match self.popup {
            DockPopup::None => None,
            DockPopup::Clipboard => Some(self.view_clipboard_popup(
                primary,
                accent_hi,
                on_primary,
                primary_cont,
                deep,
                white,
                rim,
                shadow_col,
                fg,
            )),
            DockPopup::Timer => Some(self.view_timer_popup(
                primary,
                accent_hi,
                on_primary,
                primary_cont,
                deep,
                white,
                rim,
                shadow_col,
                fg,
                green,
                tertiary,
            )),
        };

        let tip_strip: Element<'a, DockMsg> = if let Some(card) = popup_el {
            let py = self.popup_y;
            float(card).translate(move |_, _| Vector::new(0.0, py)).into()
        } else if let Some(lbl) = hovered_label {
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

    #[allow(clippy::too_many_arguments)]
    fn view_clipboard_popup<'a>(
        &'a self,
        primary: Color,
        accent_hi: Color,
        on_primary: Color,
        primary_cont: Color,
        deep: Color,
        white: Color,
        rim: Color,
        shadow_col: Color,
        fg: Color,
    ) -> Element<'a, DockMsg> {
        let icon_btn = |cp: &'static str, msg: DockMsg| -> Element<'a, DockMsg> {
            button(
                container(text(cp).font(MS_FONT).size(16.0).color(fg))
                    .width(28.0)
                    .height(28.0)
                    .center_x(28.0)
                    .center_y(28.0),
            )
            .padding(0)
            .on_press(msg)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                    })),
                    border: Border {
                        color: Color { a: 0.30, ..primary },
                        width: 1.0,
                        radius: 9.0.into(),
                    },
                    text_color: fg,
                    ..Default::default()
                }
            })
            .into()
        };

        let header = row![
            Canvas::new(RunDiamondCanvas {
                mode: RunDotMode::Focused,
                focused_col: accent_hi,
                running_col: primary,
                rim: white,
            })
            .width(Length::Fixed(14.0))
            .height(Length::Fixed(14.0)),
            text("Clipboard").size(15.0).font(BOLD_FONT).color(white),
            container(
                text(format!("{}", self.clip_entries.len()))
                    .size(10.5)
                    .font(BOLD_FONT)
                    .color(on_primary),
            )
            .padding([2, 7])
            .style(move |_| container::Style {
                background: Some(Background::Color(primary)),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            Space::new().width(Length::Fill),
            icon_btn("\u{e5d5}", DockMsg::ClipRefresh),
            icon_btn("\u{e5cd}", DockMsg::ClosePopup),
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        let mut list_col = column![].spacing(5);
        if self.clip_entries.is_empty() {
            let msg = if self.clip_missing {
                "Install cliphist & wl-clipboard untuk riwayat clipboard."
            } else {
                "Belum ada teks atau gambar yang disalin."
            };
            list_col = list_col.push(
                container(
                    text(msg)
                        .size(12.5)
                        .font(MED_FONT)
                        .color(Color { a: 0.72, ..fg }),
                )
                .width(Length::Fill)
                .padding([24, 12])
                .align_x(Alignment::Center),
            );
        } else {
            for ent in self.clip_entries.iter().take(7) {
                let copy_msg = DockMsg::ClipCopy {
                    id: ent.id.clone(),
                    is_image: ent.is_image,
                };
                let del_msg = DockMsg::ClipDelete(ent.id.clone());
                let badge_glyph = if ent.is_image { "\u{e3f4}" } else { "\u{e14d}" };
                let preview = compact_name(&ent.preview, 40);

                let copy_btn = button(
                    row![
                        text(badge_glyph)
                            .font(MS_FONT)
                            .size(15.0)
                            .color(accent_hi),
                        text(preview)
                            .size(12.0)
                            .font(MED_FONT)
                            .color(white)
                            .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .on_press(copy_msg)
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(if hov {
                            mix(primary_cont, primary, 0.35)
                        } else {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                        })),
                        border: Border {
                            color: if hov {
                                accent_hi
                            } else {
                                Color { a: 0.25, ..primary }
                            },
                            width: 1.0,
                            radius: 10.0.into(),
                        },
                        text_color: white,
                        ..Default::default()
                    }
                });

                let del_btn = button(
                    container(text("\u{e5cd}").font(MS_FONT).size(14.0).color(fg))
                        .width(26.0)
                        .height(30.0)
                        .center_x(26.0)
                        .center_y(30.0),
                )
                .padding(0)
                .on_press(del_msg)
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(if hov {
                            Color::from_rgba(0.95, 0.35, 0.45, 0.35)
                        } else {
                            Color::TRANSPARENT
                        })),
                        border: Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        text_color: fg,
                        ..Default::default()
                    }
                });

                list_col = list_col.push(
                    row![copy_btn, del_btn]
                        .spacing(4)
                        .align_y(Alignment::Center),
                );
            }
        }

        enamel_popup_shell(
            412.0,
            column![header, list_col].spacing(10).into(),
            accent_hi,
            primary_cont,
            deep,
            white,
            rim,
            shadow_col,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn view_timer_popup<'a>(
        &'a self,
        primary: Color,
        accent_hi: Color,
        on_primary: Color,
        primary_cont: Color,
        deep: Color,
        white: Color,
        rim: Color,
        shadow_col: Color,
        fg: Color,
        green: Color,
        tertiary: Color,
    ) -> Element<'a, DockMsg> {
        let tab_btn = |tab: TimerTab, glyph: &'static str, label: &'static str| -> Element<'a, DockMsg> {
            let active = self.timer.tab == tab;
            button(
                row![
                    text(glyph)
                        .font(MS_FONT)
                        .size(15.0)
                        .color(if active { on_primary } else { accent_hi }),
                    text(label)
                        .size(12.0)
                        .font(BOLD_FONT)
                        .color(if active { on_primary } else { fg }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([6, 11])
            .on_press(DockMsg::TimerSelectTab(tab))
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(if active {
                        v_grad(accent_hi, primary)
                    } else if hov {
                        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14))
                    } else {
                        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.05))
                    }),
                    border: Border {
                        color: if active {
                            white
                        } else {
                            Color { a: 0.28, ..primary }
                        },
                        width: 1.2,
                        radius: 11.0.into(),
                    },
                    text_color: fg,
                    ..Default::default()
                }
            })
            .into()
        };

        let close_btn = button(
            container(text("\u{e5cd}").font(MS_FONT).size(16.0).color(fg))
                .width(28.0)
                .height(28.0)
                .center_x(28.0)
                .center_y(28.0),
        )
        .padding(0)
        .on_press(DockMsg::ClosePopup)
        .style(move |_, st| {
            let hov = matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if hov {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.16)
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.06)
                })),
                border: Border {
                    color: Color { a: 0.30, ..primary },
                    width: 1.0,
                    radius: 9.0.into(),
                },
                text_color: fg,
                ..Default::default()
            }
        });

        let header = row![
            tab_btn(TimerTab::Timer, "\u{e425}", "Timer"),
            tab_btn(TimerTab::Stopwatch, "\u{e190}", "Stopwatch"),
            tab_btn(TimerTab::Pomodoro, "\u{eb3e}", "Pomodoro"),
            Space::new().width(Length::Fill),
            close_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let action_btn = |glyph: &'static str,
                          label: &'static str,
                          accent: bool,
                          msg: DockMsg|
         -> Element<'a, DockMsg> {
            button(
                row![
                    text(glyph)
                        .font(MS_FONT)
                        .size(17.0)
                        .color(if accent { on_primary } else { fg }),
                    text(label)
                        .size(13.0)
                        .font(BOLD_FONT)
                        .color(if accent { on_primary } else { white }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 16])
            .on_press(msg)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(if accent {
                        v_grad(if hov { white } else { accent_hi }, primary)
                    } else if hov {
                        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))
                    } else {
                        Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))
                    }),
                    border: Border {
                        color: if accent {
                            white
                        } else {
                            Color { a: 0.35, ..primary }
                        },
                        width: 1.3,
                        radius: 12.0.into(),
                    },
                    text_color: fg,
                    ..Default::default()
                }
            })
            .into()
        };

        let body: Element<'a, DockMsg> = match self.timer.tab {
            TimerTab::Timer => {
                let readout = format_mmss(self.timer.timer_left_ms.div_ceil(1000));
                let mut presets = row![].spacing(6).align_y(Alignment::Center);
                for mins in [1_u64, 5, 10, 15, 25, 45] {
                    let sel = self.timer.timer_total_secs == mins * 60;
                    presets = presets.push(
                        button(
                            text(format!("{mins}m"))
                                .size(11.5)
                                .font(BOLD_FONT)
                                .color(if sel { deep } else { fg }),
                        )
                        .padding([5, 9])
                        .on_press(DockMsg::TimerSetPreset(mins))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(if sel {
                                    v_grad(mix(green, white, 0.35), green)
                                } else if hov {
                                    Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.15))
                                } else {
                                    Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))
                                }),
                                border: Border {
                                    color: if sel {
                                        white
                                    } else {
                                        Color { a: 0.25, ..primary }
                                    },
                                    width: 1.0,
                                    radius: 9.0.into(),
                                },
                                text_color: fg,
                                ..Default::default()
                            }
                        }),
                    );
                }

                column![
                    text(readout)
                        .size(48.0)
                        .font(BOLD_FONT)
                        .color(if self.timer.timer_running { white } else { accent_hi }),
                    presets,
                    row![
                        action_btn(
                            if self.timer.timer_running { "\u{e034}" } else { "\u{e037}" },
                            if self.timer.timer_running { "Pause" } else { "Start" },
                            true,
                            DockMsg::TimerToggle,
                        ),
                        action_btn("\u{e5d5}", "Reset", false, DockMsg::TimerReset),
                    ]
                    .spacing(10),
                ]
                .spacing(12)
                .align_x(Alignment::Center)
                .into()
            }
            TimerTab::Stopwatch => {
                let readout = format_sw(self.timer.sw_elapsed_ms);
                let mut col = column![
                    text(readout)
                        .size(46.0)
                        .font(BOLD_FONT)
                        .color(if self.timer.sw_running { white } else { accent_hi }),
                    row![
                        action_btn(
                            if self.timer.sw_running { "\u{e034}" } else { "\u{e037}" },
                            if self.timer.sw_running { "Pause" } else { "Start" },
                            true,
                            DockMsg::SwToggle,
                        ),
                        action_btn("\u{e153}", "Lap", false, DockMsg::SwLap),
                        action_btn("\u{e5d5}", "Reset", false, DockMsg::SwReset),
                    ]
                    .spacing(8),
                ]
                .spacing(12)
                .align_x(Alignment::Center);

                if !self.timer.sw_laps.is_empty() {
                    let mut laps_row = row![].spacing(6).align_y(Alignment::Center);
                    let total = self.timer.sw_laps.len();
                    for (idx, ms) in self.timer.sw_laps.iter().rev().take(3).enumerate() {
                        let lap_num = total - idx;
                        laps_row = laps_row.push(
                            container(
                                text(format!("#{lap_num} {}", format_sw(*ms)))
                                    .size(11.0)
                                    .font(MED_FONT)
                                    .color(white),
                            )
                            .padding([4, 9])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(Color::from_rgba(
                                    1.0, 1.0, 1.0, 0.08,
                                ))),
                                border: Border {
                                    color: Color { a: 0.30, ..primary },
                                    width: 1.0,
                                    radius: 9.0.into(),
                                },
                                ..Default::default()
                            }),
                        );
                    }
                    col = col.push(laps_row);
                }
                col.into()
            }
            TimerTab::Pomodoro => {
                let readout = format_mmss(self.timer.pomo_left_ms.div_ceil(1000));
                let phase_col = match self.timer.pomo_phase {
                    PomoPhase::Focus => primary,
                    PomoPhase::ShortBreak => green,
                    PomoPhase::LongBreak => tertiary,
                };
                let badge = container(
                    text(format!(
                        "{}  ·  {} sesi selesai",
                        self.timer.pomo_phase.label(),
                        self.timer.pomo_completed
                    ))
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(deep),
                )
                .padding([4, 12])
                .style(move |_| container::Style {
                    background: Some(v_grad(mix(phase_col, white, 0.35), phase_col)),
                    border: Border {
                        color: white,
                        width: 1.0,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                });

                column![
                    badge,
                    text(readout)
                        .size(48.0)
                        .font(BOLD_FONT)
                        .color(if self.timer.pomo_running { white } else { accent_hi }),
                    row![
                        action_btn(
                            if self.timer.pomo_running { "\u{e034}" } else { "\u{e037}" },
                            if self.timer.pomo_running { "Pause" } else { "Focus" },
                            true,
                            DockMsg::PomoToggle,
                        ),
                        action_btn("\u{e044}", "Skip", false, DockMsg::PomoSkip),
                        action_btn("\u{e5d5}", "Reset", false, DockMsg::PomoReset),
                    ]
                    .spacing(8),
                ]
                .spacing(10)
                .align_x(Alignment::Center)
                .into()
            }
        };

        enamel_popup_shell(
            394.0,
            column![header, body]
                .spacing(14)
                .align_x(Alignment::Center)
                .into(),
            accent_hi,
            primary_cont,
            deep,
            white,
            rim,
            shadow_col,
        )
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

#[allow(clippy::too_many_arguments)]
fn enamel_popup_shell<'a>(
    width: f32,
    content: Element<'a, DockMsg>,
    accent_hi: Color,
    primary_cont: Color,
    deep: Color,
    white: Color,
    rim: Color,
    shadow_col: Color,
) -> Element<'a, DockMsg> {
    let inner = container(content)
        .width(width)
        .padding([14, 16])
        .style(move |_| container::Style {
            background: Some(v_grad(mix(primary_cont, deep, 0.36), deep)),
            border: Border {
                color: Color { a: 0.45, ..accent_hi },
                width: 1.3,
                radius: 20.0.into(),
            },
            ..Default::default()
        });

    container(inner)
        .padding(3.5)
        .style(move |_| container::Style {
            background: Some(Background::Color(white)),
            border: Border {
                color: rim,
                width: 2.6,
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

pub fn format_mmss(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub fn format_sw(ms: u64) -> String {
    let tenths = (ms / 100) % 10;
    let secs = (ms / 1000) % 60;
    let mins = (ms / 60_000) % 60;
    let hrs = ms / 3_600_000;
    if hrs > 0 {
        format!("{hrs:02}:{mins:02}:{secs:02}.{tenths}")
    } else {
        format!("{mins:02}:{secs:02}.{tenths}")
    }
}

pub fn parse_cliphist_output(raw: &str) -> Vec<ClipEntry> {
    raw.lines()
        .filter_map(|line| {
            let (id, rest) = line.split_once('\t')?;
            let id = id.trim().to_string();
            let preview_raw = rest.trim();
            if id.is_empty() || preview_raw.is_empty() {
                return None;
            }
            let is_image = preview_raw.starts_with("[[ binary data");
            let preview = if is_image {
                preview_raw
                    .trim_start_matches("[[")
                    .trim_end_matches("]]")
                    .trim()
                    .to_string()
            } else {
                preview_raw.replace(['\r', '\n'], " ")
            };
            Some(ClipEntry {
                id,
                preview,
                is_image,
            })
        })
        .take(24)
        .collect()
}

pub fn load_cliphist_sync() -> Result<Vec<ClipEntry>, ()> {
    let out = Command::new("cliphist").arg("list").output().map_err(|_| ())?;
    if !out.status.success() {
        return Err(());
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    Ok(parse_cliphist_output(&raw))
}

pub fn copy_cliphist_entry(id: &str, is_image: bool) {
    if is_image {
        let _ = Command::new("sh")
            .args([
                "-c",
                "f=$(mktemp) && cliphist decode \"$1\" > \"$f\" && t=$(file -b --mime-type \"$f\" 2>/dev/null); \
                 case \"$t\" in image/*) ;; *) t=image/png;; esac; wl-copy --type \"$t\" < \"$f\"; rm -f \"$f\"",
                "sh",
                id,
            ])
            .spawn();
    } else {
        let _ = Command::new("sh")
            .args(["-c", "cliphist decode \"$1\" | wl-copy", "sh", id])
            .spawn();
    }
}

pub fn delete_cliphist_entry(id: &str) {
    let _ = Command::new("sh")
        .args(["-c", "printf '%s\\t\\n' \"$1\" | cliphist delete", "sh", id])
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cliphist_text_and_binary_entries() {
        let sample = "42\thello world\n41\t[[ binary data 120 KiB png 800x600 ]]\n";
        let list = parse_cliphist_output(sample);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "42");
        assert!(!list[0].is_image);
        assert_eq!(list[0].preview, "hello world");
        assert_eq!(list[1].id, "41");
        assert!(list[1].is_image);
        assert!(list[1].preview.contains("binary data"));
    }

    #[test]
    fn timer_countdown_and_pomodoro_advance() {
        let mut t = DockTimerState {
            timer_total_secs: 60,
            timer_left_ms: 2000,
            timer_running: true,
            ..Default::default()
        };
        assert!(t.advance(1000).is_none());
        assert_eq!(t.timer_left_ms, 1000);
        let done = t.advance(1000);
        assert!(done.is_some());
        assert!(!t.timer_running);

        t.pomo_left_ms = 500;
        t.pomo_running = true;
        let pomo_done = t.advance(500);
        assert!(pomo_done.is_some());
        assert_eq!(t.pomo_completed, 1);
        assert_eq!(t.pomo_phase, PomoPhase::ShortBreak);
    }
}
