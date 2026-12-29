use crate::anim::{PopupAnim, Spring1D};
use crate::config::{ActiveAppIcon, load_app_icon_handle, match_app_icon_path};
use crate::desktop_info::DesktopExtras;
use crate::sekai::{
    SekaiPalette, mix_col as mix, sekai_card, sekai_chip_pill, sekai_diamond, sekai_pill_btn,
    sekai_plate, sekai_segment_switch, sticker_text,
};
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, row, scrollable, stack, svg, text,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Point, Radians,
    Rectangle, Shadow, Size, Vector, mouse,
};
use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::time::{Duration, Instant};
use wibu_proto::{AppEntry, NiriSnapshot, ThemePalette};

/// Generous width & headroom for bottom mode so the inline media strip + tooltip + wave hover never clip.
pub const DOCK_BOTTOM_SZ: (u32, u32) = (1520, 152);
/// Vertical Side Dock surface: 92px pill input strip + 8px gap + 180px click-through tooltip headroom.
pub const DOCK_SIDE_SZ: (u32, u32) = (280, 920);
/// Full-screen click-outside area while a Dock popup (Clipboard / Timer) is visible.
pub const DOCK_POPUP_SZ: (u32, u32) = (1920, 1080);
pub const DOCK_HOT_STRIP_H: i32 = 6;
pub const DOCK_HOT_STRIP_W: i32 = 6;
/// Tight interactive width of the vertical side dock pill so apps past x=88 stay 100% clickable.
pub const DOCK_SIDE_PILL_W: i32 = 88;
/// Exclusive zone reserved in Niri when the Dock is explicitly pinned so tiled windows never sit under it.
pub const DOCK_SIDE_EXCLUSIVE_W: i32 = 88;
pub const DOCK_BOTTOM_EXCLUSIVE_H: i32 = 82;
const DOCK_HIDDEN_Y: f32 = 104.0;
const AUTO_HIDE_GRACE: Duration = Duration::from_millis(950);
/// Dock pill reveal/hide spring: snappy critical-damped glide (zero teleport on repeated hover).
const DOCK_Y_STIFFNESS: f32 = 290.0;
const DOCK_Y_DAMPING: f32 = 30.0;
/// Icon wave hover-lift spring per dock slot.
const DOCK_LIFT_STIFFNESS: f32 = 380.0;
const DOCK_LIFT_DAMPING: f32 = 28.0;

const BASE_KEY: f32 = 44.0;
const SLOT_W: f32 = 54.0;
const SLOT_H: f32 = 64.0;
const MAX_LIFT: f32 = 6.0;

const SIDE_BASE_KEY: f32 = 40.0;
const SIDE_SLOT_W: f32 = 60.0;
const SIDE_SLOT_H: f32 = 46.0;
const SIDE_MAX_LIFT: f32 = 5.0;
const SIDE_MAX_APPS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockPosition {
    #[default]
    Left,
    Right,
    Bottom,
}

impl DockPosition {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "right" => Self::Right,
            "bottom" => Self::Bottom,
            _ => Self::Left,
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub fn base_size(self) -> (u32, u32) {
        if self.is_vertical() {
            DOCK_SIDE_SZ
        } else {
            DOCK_BOTTOM_SZ
        }
    }
}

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
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesTab {
    QuickFiles,
    Shelf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickFolder {
    Downloads,
    Screenshots,
    Pictures,
    Videos,
    Music,
}

impl QuickFolder {
    pub const ALL: [Self; 5] = [
        Self::Downloads,
        Self::Screenshots,
        Self::Pictures,
        Self::Videos,
        Self::Music,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Downloads => "Downloads",
            Self::Screenshots => "Shots",
            Self::Pictures => "Pictures",
            Self::Videos => "Videos",
            Self::Music => "Music",
        }
    }

    pub fn dir_path(self) -> PathBuf {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        match self {
            Self::Downloads => home.join("Downloads"),
            Self::Screenshots => home.join("Pictures/Screenshots"),
            Self::Pictures => home.join("Pictures"),
            Self::Videos => home.join("Videos"),
            Self::Music => home.join("Music"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuickFileEntry {
    pub name: String,
    pub path: String,
    pub size_label: String,
    pub is_dir: bool,
    pub icon_cp: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShelfItem {
    pub id: u64,
    pub kind: String, // "file" | "link" | "note"
    pub label: String,
    pub payload: String,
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
                let dur_lbl = if self.timer_total_secs < 60 {
                    format!("{} detik", self.timer_total_secs)
                } else {
                    let m = self.timer_total_secs / 60;
                    let s = self.timer_total_secs % 60;
                    if s == 0 {
                        format!("{m} menit")
                    } else {
                        format!("{m} menit {s} detik")
                    }
                };
                finished = Some((
                    "Timer selesai!".into(),
                    format!("Hitung mundur {dur_lbl} telah berakhir."),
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
                let pomo_msg = (
                    format!("Pomodoro {} selesai!", prev.label()),
                    format!("Lanjut sesi berikutnya: {}.", self.pomo_phase.label()),
                );
                finished = Some(match finished {
                    Some((prev_t, prev_b)) => (
                        format!("{prev_t} · {}", pomo_msg.0),
                        format!("{prev_b} {}", pomo_msg.1),
                    ),
                    None => pomo_msg,
                });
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
    Noop,
    PointerEnter,
    PointerExit,
    HoverKey(Option<String>),
    ToolSearch,
    ToolFiles,
    ToolMcTablet,
    ToolPocketPhone,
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
    FilesSelectTab(FilesTab),
    FilesSelectFolder(QuickFolder),
    FilesOpenPath(String),
    FilesCopyUri(String),
    FilesPinToShelf { name: String, path: String },
    FilesOpenThunar,
    ShelfAddClipboard,
    ShelfCopyAllUri,
    ShelfCopyItem(String, String),
    ShelfOpenItem(String),
    ShelfRemove(u64),
    ShelfClear,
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

#[derive(Debug, Clone, Copy, Default)]
pub struct DockTickOutcome {
    pub sank_to_hidden: bool,
    pub popup_just_opened: Option<DockPopup>,
    pub popup_just_closed: bool,
}

pub struct DockState {
    pub position: DockPosition,
    pub pinned: bool,
    pub hovering: bool,
    pub hovered_key: Option<String>,
    pub hidden: bool,
    pub y_offset: f32,
    y_spring: Spring1D,
    pub eq_phase: f32,
    pub popup_anim: PopupAnim<DockPopup>,
    pub clip_entries: Vec<ClipEntry>,
    pub clip_missing: bool,
    pub timer: DockTimerState,
    pub files_tab: FilesTab,
    pub files_folder: QuickFolder,
    pub quick_files: Vec<QuickFileEntry>,
    pub shelf_items: Vec<ShelfItem>,
    shelf_next_id: u64,
    lift_springs: HashMap<String, Spring1D>,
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
            position: DockPosition::Left,
            pinned: false,
            hovering: false,
            hovered_key: None,
            hidden: true,
            y_offset: DOCK_HIDDEN_Y,
            y_spring: Spring1D::new(DOCK_HIDDEN_Y, DOCK_Y_STIFFNESS, DOCK_Y_DAMPING),
            eq_phase: 0.0,
            popup_anim: PopupAnim::new(0.30, 0.20, 0.14, 1.02),
            clip_entries: Vec::new(),
            clip_missing: false,
            timer: DockTimerState::default(),
            files_tab: FilesTab::QuickFiles,
            files_folder: QuickFolder::Downloads,
            quick_files: Vec::new(),
            shelf_items: load_shelf_items(),
            shelf_next_id: 1,
            lift_springs: HashMap::new(),
            leave_at: None,
            last_tick: Instant::now(),
            icon_cache: HashMap::new(),
            items: Vec::new(),
        }
    }

    pub fn visible_popup(&self) -> DockPopup {
        self.popup_anim.visible().unwrap_or(DockPopup::None)
    }

    pub fn active_popup(&self) -> DockPopup {
        self.popup_anim.highlighted().unwrap_or(DockPopup::None)
    }

    pub fn has_popup(&self) -> bool {
        self.popup_anim.is_active()
    }

    pub fn set_position(&mut self, pos: DockPosition) -> bool {
        if self.position == pos {
            return false;
        }
        self.position = pos;
        self.hovered_key = None;
        self.lift_springs.clear();
        true
    }

    pub fn surface_size(&self) -> (u32, u32) {
        if self.popup_anim.is_active() {
            DOCK_POPUP_SZ
        } else {
            self.position.base_size()
        }
    }

    /// Exact `(x, y, w, h)` bounding rectangle of the visible Dock pill inside its layer surface.
    /// Keeps every pixel above, below, and beside the pill 100% click-through!
    pub fn pill_rect(&self, has_media: bool) -> (i32, i32, i32, i32) {
        let (sw, sh) = self.position.base_size();
        let (sw_i, sh_i) = (sw as i32, sh as i32);
        match self.position {
            DockPosition::Left | DockPosition::Right => {
                let shown_apps = self.items.len().min(SIDE_MAX_APPS);
                let n_slots = 6 + shown_apps + 1;
                let n_divs = 1 + usize::from(shown_apps > 0) + usize::from(has_media);
                let n_children = n_slots + n_divs + usize::from(has_media);
                let spacing = n_children.saturating_sub(1) as f32 * 2.0;
                let media_h = if has_media { 82.0 } else { 0.0 };
                // 32px vertical chrome (outer/inner borders & padding) + 8px tiny corner/shadow cushion
                let pill_h = (32.0
                    + (n_slots as f32) * SIDE_SLOT_H
                    + (n_divs as f32) * 10.0
                    + media_h
                    + spacing
                    + 8.0)
                    .ceil()
                    .clamp(120.0, sh as f32) as i32;
                let y0 = ((sh_i - pill_h) / 2).max(0);
                let pw = DOCK_SIDE_PILL_W.min(sw_i);
                let x0 = if self.position == DockPosition::Left {
                    0
                } else {
                    (sw_i - pw).max(0)
                };
                (x0, y0, pw, pill_h)
            }
            DockPosition::Bottom => {
                let n_slots = 6 + self.items.len() + 1;
                let n_divs = 1 + usize::from(!self.items.is_empty()) + usize::from(has_media);
                let n_children = n_slots + n_divs + usize::from(has_media);
                let spacing = n_children.saturating_sub(1) as f32 * 4.0;
                let media_w = if has_media { 276.0 } else { 0.0 };
                let pill_w = (44.0
                    + (n_slots as f32) * SLOT_W
                    + (n_divs as f32) * 10.0
                    + media_w
                    + spacing
                    + 12.0)
                    .ceil()
                    .clamp(240.0, sw as f32) as i32;
                let x0 = ((sw_i - pill_w) / 2).max(0);
                let ph = 88.min(sh_i);
                let y0 = (sh_i - ph).max(0);
                (x0, y0, pill_w, ph)
            }
        }
    }

    /// Exact Wayland `wl_region` input rectangle for the current Dock state:
    /// - Popup open -> full popup surface (click-outside dismiss)
    /// - Hidden -> razor-thin 6px edge trigger bounded tightly to the pill span
    /// - Revealed -> exact visible pill bounds ONLY (above/below/beside pass clicks straight through!)
    pub fn desired_input_rect(&self, has_media: bool) -> (i32, i32, i32, i32) {
        if self.has_popup() {
            return (0, 0, DOCK_POPUP_SZ.0 as i32, DOCK_POPUP_SZ.1 as i32);
        }
        let (px, py, pw, ph) = self.pill_rect(has_media);
        if self.hidden {
            let (sw, sh) = self.position.base_size();
            match self.position {
                DockPosition::Left => (0, py, DOCK_HOT_STRIP_W, ph),
                DockPosition::Right => ((sw as i32 - DOCK_HOT_STRIP_W).max(0), py, DOCK_HOT_STRIP_W, ph),
                DockPosition::Bottom => (px, (sh as i32 - DOCK_HOT_STRIP_H).max(0), pw, DOCK_HOT_STRIP_H),
            }
        } else {
            (px, py, pw, ph)
        }
    }

    pub fn exclusive_zone(&self, visible: bool) -> i32 {
        if !visible || !self.pinned {
            return 0;
        }
        if self.position.is_vertical() {
            DOCK_SIDE_EXCLUSIVE_W
        } else {
            DOCK_BOTTOM_EXCLUSIVE_H
        }
    }

    pub fn set_popup(&mut self, next: DockPopup) {
        let now = Instant::now();
        if next == DockPopup::None {
            self.popup_anim.close(now);
            return;
        }
        let opened = self.popup_anim.toggle(next, now);
        if self.popup_anim.highlighted().is_some() {
            self.start_reveal();
            if opened == Some(DockPopup::Timer) || next == DockPopup::Timer {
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

    pub fn close_popup_smooth(&mut self) -> bool {
        self.popup_anim.close(Instant::now())
    }

    pub fn close_popup(&mut self) {
        self.popup_anim.close_instant();
    }

    pub fn clear_icon_cache(&mut self) {
        self.icon_cache.clear();
    }

    pub fn has_pending_hide(&self) -> bool {
        !self.pinned
            && !self.popup_anim.is_active()
            && !self.hovering
            && self.leave_at.is_some()
            && !self.hidden
    }

    pub fn has_active_animation(&self) -> bool {
        !self.y_spring.is_settled()
            || self.lift_springs.values().any(|s| !s.is_settled())
            || self.popup_anim.is_animating()
    }

    pub fn start_reveal(&mut self) {
        self.hidden = false;
        self.leave_at = None;
        if self.y_spring.target > 0.1 {
            self.y_spring.set_target(0.0);
            self.last_tick = Instant::now();
        }
    }

    /// Graceful session-login greeting: springs dock out briefly, then tucks back unless hovered/pinned.
    pub fn start_boot_peek(&mut self) {
        self.start_reveal();
        if !self.pinned {
            self.leave_at = Some(Instant::now() + Duration::from_millis(1400));
        }
    }

    pub fn start_hide(&mut self) {
        if self.pinned || self.popup_anim.is_active() {
            return;
        }
        if (self.y_spring.target - DOCK_HIDDEN_Y).abs() > 0.1 {
            self.y_spring.set_target(DOCK_HIDDEN_Y);
            self.last_tick = Instant::now();
        }
    }

    pub fn on_pointer_enter(&mut self) {
        self.hovering = true;
        self.leave_at = None;
        self.start_reveal();
    }

    pub fn on_pointer_exit(&mut self) {
        self.hovering = false;
        self.hovered_key = None;
        if !self.pinned && !self.popup_anim.is_active() {
            self.leave_at = Some(Instant::now());
        }
    }

    pub fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
        if self.pinned {
            self.start_reveal();
        } else if !self.hovering && !self.popup_anim.is_active() {
            self.leave_at = Some(Instant::now());
        }
    }

    fn ordered_keys(&self) -> Vec<String> {
        let mut keys = vec![
            "tool:search".to_string(),
            "tool:files".to_string(),
            "tool:mc".to_string(),
            "tool:pocket".to_string(),
            "tool:clipboard".to_string(),
            "tool:timer".to_string(),
        ];
        for it in &self.items {
            keys.push(it.key.clone());
        }
        keys.push("tool:pin".to_string());
        keys
    }

    /// Advances dock hover/reveal & popup transitions.
    pub fn step_animation(&mut self, now: Instant) -> DockTickOutcome {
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
        for (i, k) in keys.into_iter().enumerate() {
            let tgt = wave_target(i, target_idx);
            let spring = self
                .lift_springs
                .get(&k)
                .copied()
                .unwrap_or_else(|| Spring1D::new(tgt, DOCK_LIFT_STIFFNESS, DOCK_LIFT_DAMPING));
            let mut spring = spring;
            spring.set_target(tgt);
            if !spring.step(dt) && tgt == 0.0 {
                self.lift_springs.remove(&k);
                continue;
            }
            self.lift_springs.insert(k, spring);
        }

        let pop_res = self.popup_anim.tick(now);
        if pop_res.just_closed && !self.pinned && !self.hovering {
            self.leave_at = Some(now);
        }

        if !self.pinned
            && !self.popup_anim.is_active()
            && !self.hovering
            && !self.hidden
            && let Some(t_leave) = self.leave_at
            && now.saturating_duration_since(t_leave) >= AUTO_HIDE_GRACE
        {
            self.leave_at = None;
            self.start_hide();
        }

        let mut sank_to_hidden = false;
        // Velocity-preserving spring glide toward the reveal/hide target
        // (zero jump/teleport on repeated hover!)
        self.y_spring.step(dt);
        self.y_offset = self.y_spring.pos;
        if self.y_spring.is_settled()
            && self.y_spring.target >= DOCK_HIDDEN_Y - 0.5
            && !self.hidden
        {
            self.hidden = true;
            sank_to_hidden = true;
        }

        DockTickOutcome {
            sank_to_hidden,
            popup_just_opened: pop_res.just_opened,
            popup_just_closed: pop_res.just_closed,
        }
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
        if self.position.is_vertical() {
            self.view_vertical(palette, extras, album_art)
        } else {
            self.view_bottom(palette, extras, album_art)
        }
    }

    fn hovered_tooltip_label(&self, extras: &DesktopExtras) -> Option<String> {
        self.hovered_key.as_deref().and_then(|hk| match hk {
            "tool:search" => Some("Launcher".into()),
            "tool:files" => Some("Files".into()),
            "tool:mc" => Some("MC Tablet".into()),
            "tool:pocket" => Some("WibuPhone".into()),
            "tool:clipboard" => Some("Clipboard".into()),
            "tool:timer" => Some(
                self.timer
                    .active_short_status()
                    .map(|t| format!("Timer · {t}"))
                    .unwrap_or_else(|| "Timer & Pomodoro".into()),
            ),
            "tool:pin" => Some(if self.pinned { "Pinned" } else { "Auto-Hide" }.into()),
            "tool:media" => {
                let title = compact_name(extras.media_title.trim(), 20);
                if title.is_empty() {
                    None
                } else {
                    let sym = if extras.media_playing { "▶" } else { "⏸" };
                    Some(format!("{sym} {title}"))
                }
            }
            other => self.items.iter().find(|it| it.key == other).map(|it| {
                if it.window_ids.len() > 1 {
                    format!("{} ({})", compact_name(&it.label, 18), it.window_ids.len())
                } else {
                    compact_name(&it.label, 18)
                }
            }),
        })
    }

    fn side_tooltip_y_offset(&self, has_media: bool) -> f32 {
        let Some(hk) = self.hovered_key.as_deref() else {
            return 0.0;
        };
        let n_tools = 7usize;
        let shown_apps = self.items.len().min(SIDE_MAX_APPS);
        let step = SIDE_SLOT_H + 2.0; // 48px per tile
        let div_h = 10.0;
        let media_h = if has_media { 82.0 } else { 0.0 };

        let mut y = 0.0_f32;
        let mut target_y: Option<f32> = None;

        for (i, id) in [
            "tool:search",
            "tool:files",
            "tool:mc",
            "tool:pocket",
            "tool:clipboard",
            "tool:timer",
        ]
        .iter()
        .enumerate()
        {
            if *id == hk {
                target_y = Some(y + SIDE_SLOT_H * 0.5);
            }
            y += if i + 1 < n_tools { step } else { SIDE_SLOT_H };
        }
        if shown_apps > 0 {
            y += div_h;
            for (i, it) in self.items.iter().take(shown_apps).enumerate() {
                if it.key == hk {
                    target_y = Some(y + SIDE_SLOT_H * 0.5);
                }
                y += if i + 1 < shown_apps { step } else { SIDE_SLOT_H };
            }
        }
        y += div_h;
        if hk == "tool:pin" {
            target_y = Some(y + SIDE_SLOT_H * 0.5);
        }
        y += SIDE_SLOT_H;
        if has_media {
            y += div_h;
            if hk == "tool:media" {
                target_y = Some(y + media_h * 0.45);
            }
            y += media_h;
        }
        let center = y * 0.5;
        target_y.map(|ty| (ty - center).clamp(-390.0, 390.0)).unwrap_or(0.0)
    }

    fn view_vertical<'a>(
        &'a self,
        palette: &'a ThemePalette,
        extras: &'a DesktopExtras,
        album_art: Option<&'a iced::widget::image::Handle>,
    ) -> Element<'a, DockMsg> {
        let c = SekaiPalette::from_theme(palette);
        let is_left = self.position == DockPosition::Left;
        let mut bar_col = column![].spacing(2).align_x(Alignment::Center);

        bar_col = bar_col.push(self.tool_key_side(
            "tool:search",
            "\u{e8b6}",
            c.accent_mint,
            false,
            c,
            DockMsg::ToolSearch,
        ));
        bar_col = bar_col.push(self.tool_key_side(
            "tool:files",
            "\u{e2c7}",
            c.yellow,
            self.active_popup() == DockPopup::Files,
            c,
            DockMsg::ToolFiles,
        ));
        bar_col = bar_col.push(self.tool_key_side(
            "tool:mc",
            "\u{e875}",
            c.accent_alt,
            false,
            c,
            DockMsg::ToolMcTablet,
        ));
        bar_col = bar_col.push(self.tool_key_side(
            "tool:pocket",
            "\u{e32c}",
            c.lavender,
            false,
            c,
            DockMsg::ToolPocketPhone,
        ));
        let active_pop = self.active_popup();
        bar_col = bar_col.push(self.tool_key_side(
            "tool:clipboard",
            "\u{e14d}",
            c.pink,
            active_pop == DockPopup::Clipboard,
            c,
            DockMsg::ToolClipboard,
        ));
        bar_col = bar_col.push(self.tool_key_side(
            "tool:timer",
            "\u{e425}",
            c.green,
            active_pop == DockPopup::Timer || self.timer.any_running(),
            c,
            DockMsg::ToolTimer,
        ));

        if !self.items.is_empty() {
            bar_col = bar_col.push(side_divider(c.surface_divider));
        }

        for item in self.items.iter().take(SIDE_MAX_APPS) {
            let hovered = self.hovered_key.as_deref() == Some(item.key.as_str());
            let lift = self.lift_springs.get(&item.key).map_or(0.0, |s| s.pos);
            let running = !item.window_ids.is_empty();
            let count = item.window_ids.len();
            let key_clone = item.key.clone();
            let msg = DockMsg::ClickApp {
                window_ids: item.window_ids.clone(),
                launch_id: item.launch_id.clone(),
            };

            let icon_sz = 23.0 + lift * 2.5;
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
                .size(16.5 + lift * 1.3)
                .color(if item.is_focused { c.on_accent } else { c.ink })
                .into(),
            };

            let key_sz = SIDE_BASE_KEY + lift * 2.5;
            let inner_bg = if item.is_focused {
                v_grad(c.accent_mint, c.accent_cyan)
            } else if hovered {
                v_grad(mix(c.surface_hover, c.accent_cyan, 0.38), c.surface_hover)
            } else if running {
                v_grad(mix(c.surface_hover, c.accent_cyan, 0.18), c.chip_fill)
            } else {
                v_grad(mix(c.surface_hover, c.chip_fill, 0.35), c.chip_fill)
            };
            let ring_col = if item.is_focused || hovered {
                c.ring_white
            } else if running {
                Color { a: 0.88, ..c.ring_white }
            } else {
                Color { a: 0.78, ..c.ring_white }
            };

            let cap_face = container(icon_el)
                .width(key_sz - 4.0)
                .height(key_sz - 4.0)
                .center_x(key_sz - 4.0)
                .center_y(key_sz - 4.0)
                .style(move |_| container::Style {
                    background: Some(inner_bg),
                    border: Border {
                        color: ring_col,
                        width: 1.8,
                        radius: 11.0.into(),
                    },
                    ..Default::default()
                });

            let cap_inner = button(cap_face)
                .padding(1.6)
                .on_press(msg)
                .style(move |_, st| {
                    let pressed = matches!(st, button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(c.line)),
                        border: Border {
                            color: c.line,
                            width: 1.4,
                            radius: 13.0.into(),
                        },
                        shadow: Shadow {
                            color: c.line_shadow,
                            offset: Vector::new(
                                if is_left { 2.0 } else { -2.0 },
                                if pressed || item.is_focused { 1.0 } else { 2.8 },
                            ),
                            blur_radius: 0.0,
                        },
                        text_color: c.ink,
                        ..Default::default()
                    }
                });

            let cap_visual: Element<'a, DockMsg> = if count > 1 {
                let sheet = container(Space::new().width(key_sz - 6.0).height(key_sz - 6.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.accent_mint)),
                        border: Border {
                            color: c.line,
                            width: 1.4,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    });
                let offset_sheet = float(sheet).translate(move |_, _| {
                    Vector::new(if is_left { 3.0 } else { -3.0 }, -3.0)
                });
                iced::widget::stack![offset_sheet, cap_inner].into()
            } else {
                cap_inner.into()
            };

            let dot_el: Element<'a, DockMsg> = Canvas::new(RunDiamondCanvas {
                mode: if item.is_focused {
                    RunDotMode::Focused
                } else if running {
                    RunDotMode::Running
                } else {
                    RunDotMode::None
                },
                focused_col: c.accent_mint,
                running_col: c.green,
                rim: c.ring_white,
            })
            .width(Length::Fixed(10.0))
            .height(Length::Fixed(12.0))
            .into();

            let tile_row = if is_left {
                row![dot_el, cap_visual]
                    .spacing(2)
                    .align_y(Alignment::Center)
            } else {
                row![cap_visual, dot_el]
                    .spacing(2)
                    .align_y(Alignment::Center)
            };

            let lift_pad = (lift * SIDE_MAX_LIFT).max(0.0);
            let lifted = container(tile_row).padding(iced::Padding {
                top: 0.0,
                right: if is_left { 0.0 } else { lift_pad },
                bottom: 0.0,
                left: if is_left { lift_pad } else { 0.0 },
            });

            let slot = container(lifted)
                .width(SIDE_SLOT_W)
                .height(SIDE_SLOT_H)
                .align_x(if is_left {
                    iced::alignment::Horizontal::Left
                } else {
                    iced::alignment::Horizontal::Right
                })
                .align_y(iced::alignment::Vertical::Center);

            bar_col = bar_col.push(
                mouse_area(slot)
                    .on_enter(DockMsg::HoverKey(Some(key_clone)))
                    .on_exit(DockMsg::HoverKey(None)),
            );
        }

        bar_col = bar_col.push(side_divider(c.surface_divider));

        bar_col = bar_col.push(self.tool_key_side(
            "tool:pin",
            if self.pinned { "\u{f10d}" } else { "\u{f026}" },
            c.accent_mint,
            self.pinned,
            c,
            DockMsg::TogglePin,
        ));

        let has_media = !extras.media_title.trim().is_empty();
        if has_media {
            bar_col = bar_col.push(side_divider(c.surface_divider));
            bar_col = bar_col.push(self.side_media_strip(extras, album_art, c));
        }

        let pill_body = container(bar_col)
            .padding(iced::Padding {
                top: 10.0,
                right: if is_left { 5.0 } else { 4.0 },
                bottom: 10.0,
                left: if is_left { 4.0 } else { 5.0 },
            })
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface)),
                border: Border {
                    color: c.ring_white,
                    width: 2.2,
                    radius: 22.0.into(),
                },
                ..Default::default()
            });

        let pill = container(pill_body)
            .padding(2.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.8,
                    radius: 24.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(if is_left { 4.0 } else { -4.0 }, 4.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let vis_pop = self.visible_popup();
        let popup_el: Option<Element<'a, DockMsg>> = match vis_pop {
            DockPopup::None => None,
            DockPopup::Clipboard => Some(
                mouse_area(self.view_clipboard_popup(c))
                    .on_press(DockMsg::Noop)
                    .into(),
            ),
            DockPopup::Timer => Some(
                mouse_area(self.view_timer_popup(c))
                    .on_press(DockMsg::Noop)
                    .into(),
            ),
            DockPopup::Files => Some(
                mouse_area(self.view_files_shelf_popup(c))
                    .on_press(DockMsg::Noop)
                    .into(),
            ),
        };

        let companion: Element<'a, DockMsg> = if let Some(card) = popup_el {
            let slide = self.popup_anim.slide_y(44.0);
            let px = if is_left { -slide } else { slide };
            float(card).translate(move |_, _| Vector::new(px, 0.0)).into()
        } else if let Some(lbl) = self.hovered_tooltip_label(extras) {
            let tip_y = self.side_tooltip_y_offset(has_media);
            let chip = sekai_chip_pill(
                text(lbl).size(10.5).font(BOLD_FONT).color(c.ring_white).into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 11],
                c,
            );
            float(
                container(chip)
                    .width(Length::Fixed(176.0))
                    .align_x(if is_left {
                        iced::alignment::Horizontal::Left
                    } else {
                        iced::alignment::Horizontal::Right
                    }),
            )
            .translate(move |_, _| Vector::new(0.0, tip_y))
            .into()
        } else {
            Space::new().width(1.0).height(1.0).into()
        };

        let dx = if is_left { -self.y_offset } else { self.y_offset };
        let pill_wrapped: Element<'a, DockMsg> = if self.popup_anim.is_active() {
            mouse_area(pill)
                .on_press(DockMsg::Noop)
                .on_enter(DockMsg::PointerEnter)
                .on_exit(DockMsg::PointerExit)
                .into()
        } else {
            pill.into()
        };

        let dock_row = if is_left {
            row![pill_wrapped, companion]
                .spacing(8)
                .align_y(Alignment::Center)
        } else {
            row![companion, pill_wrapped]
                .spacing(8)
                .align_y(Alignment::Center)
        };

        let dock_wrap = float(
            container(dock_row)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(if is_left {
                    iced::alignment::Horizontal::Left
                } else {
                    iced::alignment::Horizontal::Right
                })
                .align_y(iced::alignment::Vertical::Center)
                .padding(iced::Padding {
                    top: 0.0,
                    right: if is_left { 0.0 } else { 6.0 },
                    bottom: 0.0,
                    left: if is_left { 6.0 } else { 0.0 },
                }),
        )
        .translate(move |_, _| Vector::new(dx, 0.0));

        if self.popup_anim.is_active() {
            let dim_a = 0.12 * self.popup_anim.progress.clamp(0.0, 1.0);
            let dismiss_bg = mouse_area(
                container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                        ..Default::default()
                    }
                }),
            )
            .on_press(DockMsg::ClosePopup)
            .on_right_press(DockMsg::ClosePopup);

            stack![dismiss_bg, dock_wrap]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            mouse_area(
                container(dock_wrap)
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .on_enter(DockMsg::PointerEnter)
            .on_exit(DockMsg::PointerExit)
            .into()
        }
    }

    fn tool_key_side<'a>(
        &'a self,
        id: &'static str,
        icon_cp: &'static str,
        accent: Color,
        active: bool,
        c: SekaiPalette,
        msg: DockMsg,
    ) -> Element<'a, DockMsg> {
        let is_left = self.position == DockPosition::Left;
        let hovered = self.hovered_key.as_deref() == Some(id);
        let lift = self.lift_springs.get(id).map_or(0.0, |s| s.pos);
        let key_sz = SIDE_BASE_KEY + lift * 2.5;
        let lit = active || hovered;

        let face = container(
            text(icon_cp)
                .font(MS_FONT)
                .size(19.5 + lift * 1.5)
                .color(if lit { c.on_accent } else { accent })
                .line_height(1.0)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .width(key_sz - 4.0)
        .height(key_sz - 4.0)
        .center_x(key_sz - 4.0)
        .center_y(key_sz - 4.0)
        .style(move |_| container::Style {
            background: Some(if lit {
                v_grad(mix(accent, c.ring_white, 0.28), accent)
            } else {
                v_grad(mix(c.surface_hover, c.chip_fill, 0.35), c.chip_fill)
            }),
            border: Border {
                color: if lit {
                    c.ring_white
                } else {
                    Color { a: 0.78, ..c.ring_white }
                },
                width: 1.8,
                radius: 11.0.into(),
            },
            ..Default::default()
        });

        let btn = button(face)
            .padding(1.6)
            .on_press(msg)
            .style(move |_, st| {
                let pressed = matches!(st, button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(c.line)),
                    border: Border {
                        color: c.line,
                        width: 1.4,
                        radius: 13.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(
                            if is_left { 2.0 } else { -2.0 },
                            if pressed || active { 1.0 } else { 2.8 },
                        ),
                        blur_radius: 0.0,
                    },
                    text_color: c.ink,
                    ..Default::default()
                }
            });

        let dot_el: Element<'a, DockMsg> = Canvas::new(RunDiamondCanvas {
            mode: if active {
                RunDotMode::Focused
            } else {
                RunDotMode::None
            },
            focused_col: accent,
            running_col: accent,
            rim: c.ring_white,
        })
        .width(Length::Fixed(10.0))
        .height(Length::Fixed(12.0))
        .into();

        let r = if is_left {
            row![dot_el, btn].spacing(2).align_y(Alignment::Center)
        } else {
            row![btn, dot_el].spacing(2).align_y(Alignment::Center)
        };
        let lift_pad = (lift * SIDE_MAX_LIFT).max(0.0);
        let lifted = container(r).padding(iced::Padding {
            top: 0.0,
            right: if is_left { 0.0 } else { lift_pad },
            bottom: 0.0,
            left: if is_left { lift_pad } else { 0.0 },
        });

        let slot = container(lifted)
            .width(SIDE_SLOT_W)
            .height(SIDE_SLOT_H)
            .align_x(if is_left {
                iced::alignment::Horizontal::Left
            } else {
                iced::alignment::Horizontal::Right
            })
            .align_y(iced::alignment::Vertical::Center);
        mouse_area(slot)
            .on_enter(DockMsg::HoverKey(Some(id.to_string())))
            .on_exit(DockMsg::HoverKey(None))
            .into()
    }

    fn side_media_strip<'a>(
        &'a self,
        extras: &'a DesktopExtras,
        album_art: Option<&'a iced::widget::image::Handle>,
        c: SekaiPalette,
    ) -> Element<'a, DockMsg> {
        let art_box: Element<'a, DockMsg> = if let Some(h) = album_art {
            container(
                container(
                    image((*h).clone())
                        .width(38.0)
                        .height(38.0)
                        .content_fit(ContentFit::Cover),
                )
                .width(38.0)
                .height(38.0)
                .clip(true)
                .style(|_| container::Style {
                    border: Border {
                        radius: 9.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            )
            .padding(1.6)
            .style(move |_| container::Style {
                background: Some(Background::Color(if extras.media_playing {
                    c.accent_mint
                } else {
                    c.ring_white
                })),
                border: Border {
                    color: c.line,
                    width: 1.4,
                    radius: 11.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            container(
                Canvas::new(MiniEqCanvas {
                    phase: self.eq_phase,
                    color: c.on_accent,
                })
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0)),
            )
            .width(41.0)
            .height(41.0)
            .center_x(41.0)
            .center_y(41.0)
            .style(move |_| container::Style {
                background: Some(v_grad(c.accent_mint, c.accent_cyan)),
                border: Border {
                    color: c.ring_white,
                    width: 1.6,
                    radius: 11.0.into(),
                },
                ..Default::default()
            })
            .into()
        };

        let badge = container(
            text(if extras.media_playing { "\u{e034}" } else { "\u{e037}" })
                .font(MS_FONT)
                .size(11.5)
                .color(c.on_accent)
                .line_height(1.0),
        )
        .width(18.0)
        .height(18.0)
        .center_x(18.0)
        .center_y(18.0)
        .style(move |_| container::Style {
            background: Some(v_grad(c.accent_mint, c.accent_cyan)),
            border: Border {
                color: c.ring_white,
                width: 1.3,
                radius: 9.0.into(),
            },
            ..Default::default()
        });

        let art_with_badge = stack![
            art_box,
            container(badge)
                .width(42.0)
                .height(42.0)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Bottom),
        ];

        let art_btn = button(art_with_badge)
            .padding(0)
            .on_press(DockMsg::MediaToggle)
            .style(|_, _| button::Style {
                background: None,
                ..Default::default()
            });

        let step_btn = |cp: &'static str, msg: DockMsg| -> Element<'a, DockMsg> {
            button(
                container(
                    text(cp)
                        .font(MS_FONT)
                        .size(13.5)
                        .color(c.ring_white)
                        .line_height(1.0),
                )
                .width(22.0)
                .height(20.0)
                .center_x(22.0)
                .center_y(20.0),
            )
            .padding(0)
            .on_press(msg)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov {
                        mix(c.surface_hover, c.accent_cyan, 0.35)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if hov {
                            c.ring_white
                        } else {
                            Color { a: 0.48, ..c.ring_white }
                        },
                        width: 1.2,
                        radius: 8.0.into(),
                    },
                    text_color: c.ink,
                    ..Default::default()
                }
            })
            .into()
        };

        let pod = container(
            column![
                art_btn,
                row![
                    step_btn("\u{e045}", DockMsg::MediaPrev),
                    step_btn("\u{e044}", DockMsg::MediaNext),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            ]
            .spacing(5)
            .align_x(Alignment::Center),
        )
        .width(Length::Fixed(54.0))
        .padding([6, 3])
        .align_x(iced::alignment::Horizontal::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface_hover)),
            border: Border {
                color: Color { a: 0.42, ..c.surface_divider },
                width: 1.3,
                radius: 14.0.into(),
            },
            ..Default::default()
        });

        mouse_area(
            container(pod)
                .width(SIDE_SLOT_W)
                .align_x(iced::alignment::Horizontal::Center),
        )
        .on_enter(DockMsg::HoverKey(Some("tool:media".into())))
        .on_exit(DockMsg::HoverKey(None))
        .into()
    }

    fn view_bottom<'a>(
        &'a self,
        palette: &'a ThemePalette,
        extras: &'a DesktopExtras,
        album_art: Option<&'a iced::widget::image::Handle>,
    ) -> Element<'a, DockMsg> {
        let c = SekaiPalette::from_theme(palette);
        let mut bar_row = row![].spacing(4).align_y(Alignment::Center);

        // Authentic SekaiPop double-outlined tactile Tool Keycaps (dark outer rim -> white ring -> dark enamel/accent + hard shadow!)
        bar_row = bar_row.push(self.tool_key(
            "tool:search",
            "\u{e8b6}",
            c.accent_mint,
            false,
            c,
            DockMsg::ToolSearch,
        ));
        bar_row = bar_row.push(self.tool_key(
            "tool:files",
            "\u{e2c7}",
            c.yellow,
            self.active_popup() == DockPopup::Files,
            c,
            DockMsg::ToolFiles,
        ));
        bar_row = bar_row.push(self.tool_key(
            "tool:mc",
            "\u{e875}",
            c.accent_alt,
            false,
            c,
            DockMsg::ToolMcTablet,
        ));
        bar_row = bar_row.push(self.tool_key(
            "tool:pocket",
            "\u{e32c}",
            c.lavender,
            false,
            c,
            DockMsg::ToolPocketPhone,
        ));
        let active_pop = self.active_popup();
        bar_row = bar_row.push(self.tool_key(
            "tool:clipboard",
            "\u{e14d}",
            c.pink,
            active_pop == DockPopup::Clipboard,
            c,
            DockMsg::ToolClipboard,
        ));
        bar_row = bar_row.push(self.tool_key(
            "tool:timer",
            "\u{e425}",
            c.green,
            active_pop == DockPopup::Timer || self.timer.any_running(),
            c,
            DockMsg::ToolTimer,
        ));

        if !self.items.is_empty() {
            bar_row = bar_row.push(divider(c.surface_divider));
        }

        for item in &self.items {
            let hovered = self.hovered_key.as_deref() == Some(item.key.as_str());
            let lift = self.lift_springs.get(&item.key).map_or(0.0, |s| s.pos);
            let running = !item.window_ids.is_empty();
            let count = item.window_ids.len();
            let key_clone = item.key.clone();
            let msg = DockMsg::ClickApp {
                window_ids: item.window_ids.clone(),
                launch_id: item.launch_id.clone(),
            };

            let icon_sz = 26.0 + lift * 3.0;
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
                .size(18.0 + lift * 1.5)
                .color(if item.is_focused { c.on_accent } else { c.ink })
                .into(),
            };

            let key_sz = BASE_KEY + lift * 3.0;
            let inner_bg = if item.is_focused {
                v_grad(c.accent_mint, c.accent_cyan)
            } else if hovered {
                v_grad(mix(c.surface_hover, c.accent_cyan, 0.38), c.surface_hover)
            } else if running {
                v_grad(mix(c.surface_hover, c.accent_cyan, 0.18), c.chip_fill)
            } else {
                v_grad(mix(c.surface_hover, c.chip_fill, 0.35), c.chip_fill)
            };
            let ring_col = if item.is_focused || hovered {
                c.ring_white
            } else if running {
                Color { a: 0.88, ..c.ring_white }
            } else {
                Color { a: 0.78, ..c.ring_white }
            };

            // Double-outlined SekaiPop App Keycap (outer dark rim -> white inner ring -> dark enamel/accent tile + shadow!)
            let cap_face = container(icon_el)
                .width(key_sz - 4.0)
                .height(key_sz - 4.0)
                .center_x(key_sz - 4.0)
                .center_y(key_sz - 4.0)
                .style(move |_| container::Style {
                    background: Some(inner_bg),
                    border: Border {
                        color: ring_col,
                        width: 1.9,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                });

            let cap_inner = button(cap_face)
                .padding(1.8)
                .on_press(msg)
                .style(move |_, st| {
                    let pressed = matches!(st, button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(c.line)),
                        border: Border {
                            color: c.line,
                            width: 1.5,
                            radius: 14.0.into(),
                        },
                        shadow: Shadow {
                            color: c.line_shadow,
                            offset: Vector::new(0.0, if pressed || item.is_focused { 1.0 } else { 3.5 }),
                            blur_radius: 0.0,
                        },
                        text_color: c.ink,
                        ..Default::default()
                    }
                });

            // Stacked peeking paper sheet behind multi-window apps
            let cap_visual: Element<'a, DockMsg> = if count > 1 {
                let sheet = container(Space::new().width(key_sz - 6.0).height(key_sz - 6.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.accent_mint)),
                        border: Border {
                            color: c.line,
                            width: 1.5,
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
                focused_col: c.accent_mint,
                running_col: c.green,
                rim: c.ring_white,
            })
            .width(Length::Fixed(14.0))
            .height(Length::Fixed(11.0))
            .into();

            let tile_col = column![cap_visual, dot_el]
                .spacing(2)
                .align_x(Alignment::Center);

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

        bar_row = bar_row.push(divider(c.surface_divider));

        bar_row = bar_row.push(self.tool_key(
            "tool:pin",
            if self.pinned { "\u{f10d}" } else { "\u{f026}" },
            c.accent_mint,
            self.pinned,
            c,
            DockMsg::TogglePin,
        ));

        // Inline Mini Media Player Capsule (SekaiPop dark-enamel + double-outlined controls!)
        if !extras.media_title.trim().is_empty() {
            bar_row = bar_row.push(divider(c.surface_divider));
            bar_row = bar_row.push(self.media_strip(extras, album_art, c));
        }

        // Signature SekaiPop Dark-Enamel Dock Capsule (outer dark outline -> crisp white inner ring -> deep dark enamel!)
        let pill_body = container(bar_row)
            .padding(iced::Padding {
                top: 2.0,
                right: 14.0,
                bottom: 5.0,
                left: 14.0,
            })
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface)),
                border: Border {
                    color: c.ring_white,
                    width: 2.2,
                    radius: 22.0.into(),
                },
                ..Default::default()
            });

        let pill = container(pill_body)
            .padding(2.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.8,
                    radius: 24.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 5.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        // Floating tooltip strip cleanly above the pill (FIXED 34px height when no popup -> zero vertical jump!)
        let hovered_label: Option<String> = self.hovered_tooltip_label(extras);

        let vis_pop = self.visible_popup();
        let popup_el: Option<Element<'a, DockMsg>> = match vis_pop {
            DockPopup::None => None,
            DockPopup::Clipboard => Some(
                mouse_area(self.view_clipboard_popup(c))
                    .on_press(DockMsg::Noop)
                    .into(),
            ),
            DockPopup::Timer => Some(
                mouse_area(self.view_timer_popup(c))
                    .on_press(DockMsg::Noop)
                    .into(),
            ),
            DockPopup::Files => Some(
                mouse_area(self.view_files_shelf_popup(c))
                    .on_press(DockMsg::Noop)
                    .into(),
            ),
        };

        let tip_strip: Element<'a, DockMsg> = if let Some(card) = popup_el {
            let py = self.popup_anim.slide_y(44.0);
            float(card).translate(move |_, _| Vector::new(0.0, py)).into()
        } else {
            let inner_tip: Element<'a, DockMsg> = if let Some(lbl) = hovered_label {
                sekai_chip_pill(
                    text(lbl).size(10.5).font(BOLD_FONT).color(c.ring_white).into(),
                    Background::Color(c.chip_fill),
                    12.0,
                    [3, 11],
                    c,
                )
            } else {
                Space::new().width(1.0).height(1.0).into()
            };
            container(inner_tip)
                .height(34.0)
                .align_y(iced::alignment::Vertical::Bottom)
                .into()
        };

        let dy = self.y_offset;
        let pill_wrapped: Element<'a, DockMsg> = if self.popup_anim.is_active() {
            mouse_area(pill)
                .on_press(DockMsg::Noop)
                .on_enter(DockMsg::PointerEnter)
                .on_exit(DockMsg::PointerExit)
                .into()
        } else {
            pill.into()
        };
        let dock_stack = column![tip_strip, pill_wrapped]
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
                    bottom: 6.0,
                    left: 0.0,
                }),
        )
        .translate(move |_, _| Vector::new(0.0, dy));

        if self.popup_anim.is_active() {
            let dim_a = 0.12 * self.popup_anim.progress.clamp(0.0, 1.0);
            let dismiss_bg = mouse_area(
                container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                        ..Default::default()
                    }
                }),
            )
            .on_press(DockMsg::ClosePopup)
            .on_right_press(DockMsg::ClosePopup);

            stack![dismiss_bg, dock_wrap]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            mouse_area(
                container(dock_wrap)
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .on_enter(DockMsg::PointerEnter)
            .on_exit(DockMsg::PointerExit)
            .into()
        }
    }

    fn tool_key<'a>(
        &'a self,
        id: &'static str,
        icon_cp: &'static str,
        accent: Color,
        active: bool,
        c: SekaiPalette,
        msg: DockMsg,
    ) -> Element<'a, DockMsg> {
        let hovered = self.hovered_key.as_deref() == Some(id);
        let lift = self.lift_springs.get(id).map_or(0.0, |s| s.pos);
        let key_sz = BASE_KEY + lift * 3.0;
        let lit = active || hovered;

        let face = container(
            text(icon_cp)
                .font(MS_FONT)
                .size(21.0 + lift * 1.8)
                .color(if lit { c.on_accent } else { accent })
                .line_height(1.0)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .width(key_sz - 4.0)
        .height(key_sz - 4.0)
        .center_x(key_sz - 4.0)
        .center_y(key_sz - 4.0)
        .style(move |_| container::Style {
            background: Some(if lit {
                v_grad(mix(accent, c.ring_white, 0.28), accent)
            } else {
                v_grad(mix(c.surface_hover, c.chip_fill, 0.35), c.chip_fill)
            }),
            border: Border {
                color: if lit {
                    c.ring_white
                } else {
                    Color { a: 0.78, ..c.ring_white }
                },
                width: 1.9,
                radius: 12.0.into(),
            },
            ..Default::default()
        });

        let btn = button(face)
            .padding(1.8)
            .on_press(msg)
            .style(move |_, st| {
                let pressed = matches!(st, button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(c.line)),
                    border: Border {
                        color: c.line,
                        width: 1.5,
                        radius: 14.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, if pressed || active { 1.0 } else { 3.5 }),
                        blur_radius: 0.0,
                    },
                    text_color: c.ink,
                    ..Default::default()
                }
            });

        let dot_el: Element<'a, DockMsg> = Canvas::new(RunDiamondCanvas {
            mode: if active {
                RunDotMode::Focused
            } else {
                RunDotMode::None
            },
            focused_col: accent,
            running_col: accent,
            rim: c.ring_white,
        })
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(11.0))
        .into();

        let col = column![btn, dot_el]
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

    fn media_strip<'a>(
        &'a self,
        extras: &'a DesktopExtras,
        album_art: Option<&'a iced::widget::image::Handle>,
        c: SekaiPalette,
    ) -> Element<'a, DockMsg> {
        let art_el: Element<'a, DockMsg> = if let Some(h) = album_art {
            container(
                container(
                    image((*h).clone())
                        .width(34.0)
                        .height(34.0)
                        .content_fit(ContentFit::Cover),
                )
                .width(34.0)
                .height(34.0)
                .clip(true)
                .style(|_| container::Style {
                    border: Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            )
            .padding(1.8)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.ring_white)),
                border: Border {
                    color: c.line,
                    width: 1.5,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            container(
                Canvas::new(MiniEqCanvas {
                    phase: self.eq_phase,
                    color: c.on_accent,
                })
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0)),
            )
            .width(36.0)
            .height(36.0)
            .center_x(36.0)
            .center_y(36.0)
            .style(move |_| container::Style {
                background: Some(v_grad(c.accent_mint, c.accent_cyan)),
                border: Border {
                    color: c.ring_white,
                    width: 1.6,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
            .into()
        };

        let title = compact_name(&extras.media_title, 18);
        let artist = if extras.media_artist.trim().is_empty() {
            if extras.media_playing { "Playing" } else { "Paused" }.to_string()
        } else {
            compact_name(&extras.media_artist, 18)
        };

        let mini_btn = |cp: &'static str, filled: bool, msg: DockMsg| -> Element<'a, DockMsg> {
            button(
                container(
                    text(cp)
                        .font(MS_FONT)
                        .size(if filled { 17.0 } else { 15.0 })
                        .color(if filled { c.on_accent } else { c.ring_white })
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
                        v_grad(if hov { c.ring_white } else { c.accent_mint }, c.accent_cyan)
                    } else if hov {
                        Background::Color(c.surface_hover)
                    } else {
                        Background::Color(c.chip_fill)
                    }),
                    border: Border {
                        color: if filled { c.ring_white } else { Color { a: 0.45, ..c.ring_white } },
                        width: 1.4,
                        radius: 10.0.into(),
                    },
                    text_color: c.ink,
                    ..Default::default()
                }
            })
            .into()
        };

        let strip_body = container(
            row![
                art_el,
                column![
                    text(title).size(11.0).font(BOLD_FONT).color(c.ink).line_height(1.05),
                    text(artist)
                        .size(9.5)
                        .font(MED_FONT)
                        .color(c.accent_mint)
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
            background: Some(Background::Color(c.surface_hover)),
            border: Border {
                color: Color { a: 0.40, ..c.surface_divider },
                width: 1.3,
                radius: 14.0.into(),
            },
            ..Default::default()
        });

        container(strip_body)
            .height(SLOT_H)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 9.0,
                left: 2.0,
            })
            .align_y(iced::alignment::Vertical::Bottom)
            .into()
    }

    fn view_clipboard_popup<'a>(&'a self, c: SekaiPalette) -> Element<'a, DockMsg> {
        let icon_btn = |cp: &'static str, msg: DockMsg| -> Element<'a, DockMsg> {
            container(sekai_pill_btn(
                text(cp).font(MS_FONT).size(16.0).color(c.ring_white).into(),
                Background::Color(c.chip_fill),
                11.0,
                [4, 4],
                c,
                msg,
            ))
            .width(34.0)
            .into()
        };

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                        text("CLIPBOARD HISTORY")
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.on_accent),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                    sticker_text(
                        format!("{} items", self.clip_entries.len()),
                        22.0,
                        138.0,
                        32.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(0),
                Space::new().width(Length::Fill),
                icon_btn("\u{e5d5}", DockMsg::ClipRefresh),
                icon_btn("\u{e5cd}", DockMsg::ClosePopup),
            ]
            .spacing(6)
            .padding([8, 12])
            .align_y(Alignment::Center)
            .into(),
            68.0,
            c.accent_mint,
            c.accent_cyan,
            16.0,
            c,
        );

        let mut list_col = column![].spacing(6);
        if self.clip_entries.is_empty() {
            let (title, hint) = if self.clip_missing {
                (
                    "Clipboard helper belum tersedia",
                    "Install cliphist & wl-clipboard untuk riwayat clipboard.",
                )
            } else {
                (
                    "Riwayat clipboard kosong",
                    "Salin teks atau gambar untuk muncul otomatis di sini.",
                )
            };
            list_col = list_col.push(
                container(
                    column![
                        text("\u{e14d}")
                            .font(MS_FONT)
                            .size(28.0)
                            .color(c.accent_mint),
                        text(title)
                            .size(12.5)
                            .font(BOLD_FONT)
                            .color(c.ink),
                        text(hint)
                            .size(10.8)
                            .font(MED_FONT)
                            .color(c.ink_sub),
                    ]
                    .spacing(5)
                    .align_x(Alignment::Center),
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
                        sekai_diamond(6.5, c.accent_mint, Color::TRANSPARENT),
                        text(badge_glyph)
                            .font(MS_FONT)
                            .size(15.0)
                            .color(c.accent_alt),
                        text(preview)
                            .size(12.0)
                            .font(MED_FONT)
                            .color(c.ink)
                            .width(Length::Fill),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .on_press(copy_msg)
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(Background::Color(if hov {
                            mix(c.surface_hover, c.accent_cyan, 0.28)
                        } else {
                            c.surface_hover
                        })),
                        border: Border {
                            color: if hov {
                                c.accent_mint
                            } else {
                                Color {
                                    a: 0.28,
                                    ..c.surface_divider
                                }
                            },
                            width: 1.2,
                            radius: 11.0.into(),
                        },
                        text_color: c.ink,
                        ..Default::default()
                    }
                });

                let del_btn = button(
                    container(text("\u{e5cd}").font(MS_FONT).size(14.0).color(c.ink_sub))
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
                            Color { a: 0.35, ..c.coral }
                        } else {
                            Color::TRANSPARENT
                        })),
                        border: Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        text_color: c.ink,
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

        sekai_card(column![header, list_col].spacing(10).into(), 422.0, 13, c)
    }

    pub fn refresh_quick_files(&mut self) {
        self.quick_files = scan_quick_folder(self.files_folder);
    }

    pub fn add_shelf_entry(&mut self, kind: &str, label: String, payload: String) {
        if payload.trim().is_empty() {
            return;
        }
        if self.shelf_items.iter().any(|s| s.payload == payload) {
            return;
        }
        let next = self
            .shelf_items
            .iter()
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            .max(self.shelf_next_id)
            + 1;
        self.shelf_next_id = next;
        self.shelf_items.insert(
            0,
            ShelfItem {
                id: next,
                kind: kind.to_string(),
                label,
                payload,
            },
        );
        self.shelf_items.truncate(24);
        save_shelf_items(&self.shelf_items);
    }

    pub fn remove_shelf_item(&mut self, id: u64) {
        self.shelf_items.retain(|s| s.id != id);
        save_shelf_items(&self.shelf_items);
    }

    pub fn clear_shelf(&mut self) {
        self.shelf_items.clear();
        save_shelf_items(&self.shelf_items);
    }

    fn view_files_shelf_popup<'a>(&'a self, c: SekaiPalette) -> Element<'a, DockMsg> {
        let thunar_btn = container(sekai_pill_btn(
            row![
                text("\u{e2c8}")
                    .font(MS_FONT)
                    .size(14.0)
                    .color(c.on_accent),
                text("Thunar")
                    .font(BOLD_FONT)
                    .size(9.5)
                    .color(c.on_accent)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            Background::Color(c.accent_mint),
            10.0,
            [4, 8],
            c,
            DockMsg::FilesOpenThunar,
        ))
        .width(Length::Shrink);

        let close_btn = container(sekai_pill_btn(
            text("\u{e5cd}")
                .font(MS_FONT)
                .size(15.0)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            11.0,
            [4, 4],
            c,
            DockMsg::ClosePopup,
        ))
        .width(34.0);

        let header = row![
            sekai_segment_switch(
                vec![
                    (
                        "Quick Files",
                        self.files_tab == FilesTab::QuickFiles,
                        DockMsg::FilesSelectTab(FilesTab::QuickFiles),
                    ),
                    (
                        "Wibu Shelf",
                        self.files_tab == FilesTab::Shelf,
                        DockMsg::FilesSelectTab(FilesTab::Shelf),
                    ),
                ],
                c,
            ),
            thunar_btn,
            close_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let body: Element<'a, DockMsg> = match self.files_tab {
            FilesTab::QuickFiles => {
                let mut frow = row![].spacing(5).width(Length::Fill);
                for f in QuickFolder::ALL {
                    let act = self.files_folder == f;
                    frow = frow.push(
                        button(
                            container(
                                text(f.label())
                                    .font(BOLD_FONT)
                                    .size(9.5)
                                    .color(if act { c.on_accent } else { c.ink }),
                            )
                            .width(Length::Fill)
                            .center_x(Length::Fill),
                        )
                        .width(Length::Fill)
                        .padding([5, 4])
                        .on_press(DockMsg::FilesSelectFolder(f))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if act {
                                    c.accent_mint
                                } else if hov {
                                    mix(c.surface_tile, c.accent_cyan, 0.24)
                                } else {
                                    c.surface_tile
                                })),
                                border: Border {
                                    color: if act { c.line } else { c.surface_divider },
                                    width: 1.1,
                                    radius: 8.0.into(),
                                },
                                ..Default::default()
                            }
                        }),
                    );
                }

                let mut list = column![].spacing(5).width(Length::Fill);
                if self.quick_files.is_empty() {
                    list = list.push(
                        container(
                            column![
                                text("\u{e2c8}")
                                    .font(MS_FONT)
                                    .size(24.0)
                                    .color(c.yellow),
                                text("Folder ini kosong atau belum ada file.")
                                    .font(MED_FONT)
                                    .size(11.0)
                                    .color(c.ink_sub),
                            ]
                            .spacing(5)
                            .align_x(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([22, 8])
                        .center_x(Length::Fill),
                    );
                } else {
                    for ent in &self.quick_files {
                        let open_p = ent.path.clone();
                        let uri_p = ent.path.clone();
                        let shelf_n = ent.name.clone();
                        let shelf_p = ent.path.clone();
                        let short_n: String = ent.name.chars().take(28).collect();
                        let open_btn = button(
                            row![
                                text(ent.icon_cp)
                                    .font(MS_FONT)
                                    .size(16.0)
                                    .color(if ent.is_dir { c.yellow } else { c.accent_mint }),
                                column![
                                    text(short_n).font(BOLD_FONT).size(11.0).color(c.ink),
                                    text(ent.size_label.as_str())
                                        .font(MED_FONT)
                                        .size(9.0)
                                        .color(c.ink_sub),
                                ]
                                .spacing(1)
                                .width(Length::Fill),
                            ]
                            .spacing(7)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([6, 8])
                        .on_press(DockMsg::FilesOpenPath(open_p))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    mix(c.surface_hover, c.accent_cyan, 0.22)
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: Color { a: 0.30, ..c.surface_divider },
                                    width: 1.0,
                                    radius: 9.0.into(),
                                },
                                ..Default::default()
                            }
                        });

                        let pin_btn = button(
                            text("\u{e145}")
                                .font(MS_FONT)
                                .size(15.0)
                                .color(c.accent_mint),
                        )
                        .padding([6, 7])
                        .on_press(DockMsg::FilesPinToShelf {
                            name: shelf_n,
                            path: shelf_p,
                        })
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(c.surface_tile)),
                            border: Border {
                                color: c.surface_divider,
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        });

                        let uri_btn = button(
                            text("\u{e14d}")
                                .font(MS_FONT)
                                .size(14.0)
                                .color(c.ink),
                        )
                        .padding([6, 7])
                        .on_press(DockMsg::FilesCopyUri(uri_p))
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(c.surface_tile)),
                            border: Border {
                                color: c.surface_divider,
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        });

                        list = list.push(
                            row![open_btn, pin_btn, uri_btn]
                                .spacing(4)
                                .align_y(Alignment::Center),
                        );
                    }
                }

                let scroll = scrollable(list)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .height(268.0)
                    .width(Length::Fill);

                column![
                    frow,
                    scroll,
                    text("Klik file: Buka · +: Simpan ke Shelf · Copy: Salin URI untuk paste ke Discord/Browser")
                        .font(MED_FONT)
                        .size(9.2)
                        .color(c.ink_sub),
                ]
                .spacing(8)
                .into()
            }
            FilesTab::Shelf => {
                let actions = row![
                    button(
                        row![
                            text("\u{e145}").font(MS_FONT).size(14.0).color(c.on_accent),
                            text("Dari Clipboard")
                                .font(BOLD_FONT)
                                .size(9.8)
                                .color(c.on_accent),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([5, 9])
                    .on_press(DockMsg::ShelfAddClipboard)
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(c.accent_mint)),
                        border: Border {
                            color: c.line,
                            width: 1.2,
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }),
                    button(
                        row![
                            text("\u{e14d}").font(MS_FONT).size(13.5).color(c.ink),
                            text("Copy All URI")
                                .font(BOLD_FONT)
                                .size(9.8)
                                .color(c.ink),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([5, 9])
                    .on_press(DockMsg::ShelfCopyAllUri)
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(c.surface_tile)),
                        border: Border {
                            color: c.surface_divider,
                            width: 1.0,
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }),
                    Space::new().width(Length::Fill),
                    button(
                        text("Clear")
                            .font(BOLD_FONT)
                            .size(9.8)
                            .color(c.coral),
                    )
                    .padding([5, 9])
                    .on_press(DockMsg::ShelfClear)
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(c.surface_tile)),
                        border: Border {
                            color: c.surface_divider,
                            width: 1.0,
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }),
                ]
                .spacing(6)
                .align_y(Alignment::Center);

                let mut list = column![].spacing(6).width(Length::Fill);
                if self.shelf_items.is_empty() {
                    list = list.push(
                        container(
                            column![
                                text("\u{e8f9}")
                                    .font(MS_FONT)
                                    .size(28.0)
                                    .color(c.accent_mint),
                                text("Wibu Shelf kosong — klik '+' di Quick Files atau 'Dari Clipboard'")
                                    .font(MED_FONT)
                                    .size(11.0)
                                    .color(c.ink_sub),
                            ]
                            .spacing(6)
                            .align_x(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([28, 12])
                        .center_x(Length::Fill),
                    );
                } else {
                    for it in &self.shelf_items {
                        let kind_col = match it.kind.as_str() {
                            "file" => c.accent_mint,
                            "link" => c.accent_cyan,
                            _ => c.lavender,
                        };
                        let open_p = it.payload.clone();
                        let copy_k = it.kind.clone();
                        let copy_p = it.payload.clone();
                        let id = it.id;
                        let short_lbl: String = it.label.chars().take(30).collect();

                        let card_row = row![
                            button(
                                row![
                                    container(
                                        text(it.kind.to_ascii_uppercase())
                                            .font(BOLD_FONT)
                                            .size(8.2)
                                            .color(c.on_accent),
                                    )
                                    .padding([2, 6])
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(kind_col)),
                                        border: Border {
                                            radius: 6.0.into(),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    }),
                                    text(short_lbl)
                                        .font(BOLD_FONT)
                                        .size(11.0)
                                        .color(c.ink),
                                ]
                                .spacing(7)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([7, 9])
                            .on_press(DockMsg::ShelfOpenItem(open_p))
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered);
                                button::Style {
                                    background: Some(Background::Color(if hov {
                                        mix(c.surface_hover, c.accent_cyan, 0.22)
                                    } else {
                                        c.surface_hover
                                    })),
                                    border: Border {
                                        color: Color { a: 0.30, ..c.surface_divider },
                                        width: 1.0,
                                        radius: 9.0.into(),
                                    },
                                    ..Default::default()
                                }
                            }),
                            button(
                                text("\u{e14d}")
                                    .font(MS_FONT)
                                    .size(14.0)
                                    .color(c.ink),
                            )
                            .padding([6, 7])
                            .on_press(DockMsg::ShelfCopyItem(copy_k, copy_p))
                            .style(move |_, _| button::Style {
                                background: Some(Background::Color(c.surface_tile)),
                                border: Border {
                                    color: c.surface_divider,
                                    width: 1.0,
                                    radius: 8.0.into(),
                                },
                                ..Default::default()
                            }),
                            button(
                                text("\u{e5cd}")
                                    .font(MS_FONT)
                                    .size(14.0)
                                    .color(c.coral),
                            )
                            .padding([6, 6])
                            .on_press(DockMsg::ShelfRemove(id))
                            .style(|_, _| button::Style::default()),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center);
                        list = list.push(card_row);
                    }
                }

                let scroll = scrollable(list)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .height(268.0)
                    .width(Length::Fill);

                column![
                    actions,
                    scroll,
                    text(format!(
                        "{} item tersimpan di Shelf · Copy All URI untuk drop banyak file sekaligus",
                        self.shelf_items.len()
                    ))
                    .font(MED_FONT)
                    .size(9.2)
                    .color(c.ink_sub),
                ]
                .spacing(8)
                .into()
            }
        };

        sekai_card(column![header, body].spacing(10).into(), 464.0, 13, c)
    }

    fn view_timer_popup<'a>(&'a self, c: SekaiPalette) -> Element<'a, DockMsg> {
        let close_btn = container(sekai_pill_btn(
            text("\u{e5cd}").font(MS_FONT).size(15.0).color(c.ring_white).into(),
            Background::Color(c.chip_fill),
            11.0,
            [4, 4],
            c,
            DockMsg::ClosePopup,
        ))
        .width(34.0);

        let header = row![
            sekai_segment_switch(
                vec![
                    ("Timer", self.timer.tab == TimerTab::Timer, DockMsg::TimerSelectTab(TimerTab::Timer)),
                    ("Stopwatch", self.timer.tab == TimerTab::Stopwatch, DockMsg::TimerSelectTab(TimerTab::Stopwatch)),
                    ("Pomodoro", self.timer.tab == TimerTab::Pomodoro, DockMsg::TimerSelectTab(TimerTab::Pomodoro)),
                ],
                c,
            ),
            close_btn,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let action_btn = |glyph: &'static str,
                          label: &'static str,
                          accent: bool,
                          msg: DockMsg|
         -> Element<'a, DockMsg> {
            sekai_pill_btn(
                row![
                    text(glyph)
                        .font(MS_FONT)
                        .size(17.0)
                        .color(if accent { c.on_accent } else { c.ring_white }),
                    text(label)
                        .size(13.0)
                        .font(BOLD_FONT)
                        .color(if accent { c.on_accent } else { c.ring_white }),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                if accent {
                    v_grad(c.accent_mint, c.accent_cyan)
                } else {
                    Background::Color(c.chip_fill)
                },
                14.0,
                [8, 14],
                c,
                msg,
            )
        };

        let body: Element<'a, DockMsg> = match self.timer.tab {
            TimerTab::Timer => {
                let readout = format_mmss(self.timer.timer_left_ms.div_ceil(1000));
                let plate = sekai_plate(
                    column![
                        text(if self.timer.timer_running { "COUNTDOWN ACTIVE" } else { "COUNTDOWN TIMER" })
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.on_accent),
                        sticker_text(
                            readout,
                            46.0,
                            320.0,
                            58.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Center,
                        ),
                    ]
                    .spacing(0)
                    .padding([8, 10])
                    .align_x(Alignment::Center)
                    .into(),
                    98.0,
                    c.accent_mint,
                    c.accent_cyan,
                    18.0,
                    c,
                );

                let mut presets = row![].spacing(5).align_y(Alignment::Center);
                for mins in [1_u64, 5, 10, 15, 25, 45] {
                    let sel = self.timer.timer_total_secs == mins * 60;
                    presets = presets.push(
                        button(
                            container(
                                text(format!("{mins}m"))
                                    .size(11.5)
                                    .font(BOLD_FONT)
                                    .color(if sel { c.on_accent } else { c.ink }),
                            )
                            .width(Length::Fill)
                            .center_x(Length::Fill),
                        )
                        .width(Length::Fill)
                        .padding([6, 4])
                        .on_press(DockMsg::TimerSetPreset(mins))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(if sel {
                                    v_grad(mix(c.green, c.ring_white, 0.25), c.green)
                                } else if hov {
                                    Background::Color(mix(c.surface_hover, c.accent_cyan, 0.22))
                                } else {
                                    Background::Color(c.surface_hover)
                                }),
                                border: Border {
                                    color: if sel { c.ring_white } else { c.line },
                                    width: 1.5,
                                    radius: 10.0.into(),
                                },
                                text_color: c.ink,
                                ..Default::default()
                            }
                        }),
                    );
                }

                column![
                    plate,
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
                .spacing(10)
                .align_x(Alignment::Center)
                .into()
            }
            TimerTab::Stopwatch => {
                let readout = format_sw(self.timer.sw_elapsed_ms);
                let plate = sekai_plate(
                    column![
                        text(if self.timer.sw_running { "RUNNING" } else { "STOPWATCH" })
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.on_accent),
                        sticker_text(
                            readout,
                            42.0,
                            320.0,
                            56.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Center,
                        ),
                    ]
                    .spacing(0)
                    .padding([8, 10])
                    .align_x(Alignment::Center)
                    .into(),
                    98.0,
                    mix(c.accent_alt, c.ring_white, 0.14),
                    c.accent_mint,
                    18.0,
                    c,
                );

                let mut col = column![
                    plate,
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
                .spacing(10)
                .align_x(Alignment::Center);

                if !self.timer.sw_laps.is_empty() {
                    let mut laps_row = row![].spacing(6).align_y(Alignment::Center);
                    let total = self.timer.sw_laps.len();
                    for (idx, ms) in self.timer.sw_laps.iter().rev().take(3).enumerate() {
                        let lap_num = total - idx;
                        laps_row = laps_row.push(sekai_chip_pill(
                            text(format!("#{lap_num} {}", format_sw(*ms)))
                                .size(11.0)
                                .font(BOLD_FONT)
                                .color(c.ring_white)
                                .into(),
                            Background::Color(c.chip_fill),
                            10.0,
                            [3, 9],
                            c,
                        ));
                    }
                    col = col.push(laps_row);
                }
                col.into()
            }
            TimerTab::Pomodoro => {
                let readout = format_mmss(self.timer.pomo_left_ms.div_ceil(1000));
                let (p_top, p_bot) = match self.timer.pomo_phase {
                    PomoPhase::Focus => (c.peach_top, c.peach_bot),
                    PomoPhase::ShortBreak => (mix(c.green, c.ring_white, 0.25), c.green),
                    PomoPhase::LongBreak => (mix(c.accent_alt, c.ring_white, 0.18), c.accent_alt),
                };
                let plate = sekai_plate(
                    column![
                        text(format!(
                            "{}  ·  {} SESI SELESAI",
                            self.timer.pomo_phase.label().to_ascii_uppercase(),
                            self.timer.pomo_completed
                        ))
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.on_accent),
                        sticker_text(
                            readout,
                            46.0,
                            320.0,
                            58.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Center,
                        ),
                    ]
                    .spacing(0)
                    .padding([8, 10])
                    .align_x(Alignment::Center)
                    .into(),
                    98.0,
                    p_top,
                    p_bot,
                    18.0,
                    c,
                );

                column![
                    plate,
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

        sekai_card(
            column![header, body]
                .spacing(12)
                .align_x(Alignment::Center)
                .into(),
            406.0,
            14,
            c,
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

fn side_divider<'a, M: 'a>(accent: Color) -> Element<'a, M> {
    container(
        container(Space::new().width(28.0).height(2.0)).style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.38, ..accent })),
            border: Border {
                radius: 2.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }),
    )
    .padding([4, 0])
    .width(SIDE_SLOT_W)
    .align_x(iced::alignment::Horizontal::Center)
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

fn v_grad(top: Color, bot: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        iced::gradient::Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, top)
            .add_stop(1.0, bot),
    ))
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

fn shelf_state_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("wibu-shell/shelf.json")
}

fn load_shelf_items() -> Vec<ShelfItem> {
    std::fs::read_to_string(shelf_state_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<ShelfItem>>(&raw).ok())
        .unwrap_or_default()
}

fn save_shelf_items(items: &[ShelfItem]) {
    #[cfg(not(test))]
    {
        let p = shelf_state_path();
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(items) {
            let _ = std::fs::write(p, json);
        }
    }
    #[cfg(test)]
    let _ = items;
}

fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn file_icon_cp(name: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return "\u{e2c7}";
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => "\u{e3f4}",
        "mp4" | "mkv" | "webm" | "mov" => "\u{e02c}",
        "mp3" | "flac" | "wav" | "ogg" | "m4a" | "opus" => "\u{e405}",
        "zip" | "tar" | "gz" | "xz" | "zst" | "7z" | "rar" => "\u{e149}",
        "pdf" | "md" | "txt" | "rs" | "py" | "toml" | "json" => "\u{e873}",
        _ => "\u{e24d}",
    }
}

pub fn scan_quick_folder(folder: QuickFolder) -> Vec<QuickFileEntry> {
    let dir = folder.dir_path();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut raw: Vec<(std::time::SystemTime, QuickFileEntry)> = Vec::new();
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = ent.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        let size_label = if is_dir {
            "Folder".into()
        } else {
            format_file_size(meta.len())
        };
        raw.push((
            mtime,
            QuickFileEntry {
                icon_cp: file_icon_cp(&name, is_dir),
                name,
                path: ent.path().to_string_lossy().to_string(),
                size_label,
                is_dir,
            },
        ));
    }
    raw.sort_by_key(|a| std::cmp::Reverse(a.0));
    raw.into_iter().take(16).map(|(_, e)| e).collect()
}

pub fn copy_file_uris(paths: &[String]) {
    if paths.is_empty() {
        return;
    }
    let uris = paths
        .iter()
        .map(|p| {
            if p.starts_with("file://") {
                p.clone()
            } else {
                format!("file://{p}")
            }
        })
        .collect::<Vec<_>>()
        .join("\r\n");
    if let Ok(mut ch) = Command::new("wl-copy")
        .args(["--type", "text/uri-list"])
        .stdin(std::process::Stdio::piped())
        .spawn()
    {
        if let Some(mut stdin) = ch.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(uris.as_bytes());
        }
        let _ = ch.wait();
    }
}

pub fn classify_clipboard_for_shelf(raw: &str) -> Option<(&'static str, String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(first) = trimmed.lines().find(|l| !l.trim().is_empty()) {
        let s = first.trim();
        if let Some(path) = s.strip_prefix("file://") {
            let name = std::path::Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string());
            return Some(("file", name, path.to_string()));
        }
        if s.starts_with('/') && std::path::Path::new(s).exists() {
            let name = std::path::Path::new(s)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| s.to_string());
            return Some(("file", name, s.to_string()));
        }
        if s.starts_with("http://") || s.starts_with("https://") {
            let label = s
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .chars()
                .take(36)
                .collect();
            return Some(("link", label, s.to_string()));
        }
        let label = s.chars().take(36).collect();
        return Some(("note", label, trimmed.to_string()));
    }
    None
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

    #[test]
    fn side_dock_position_sizes_and_tooltip_offsets() {
        assert_eq!(DockPosition::from_str_lossy("left"), DockPosition::Left);
        assert_eq!(DockPosition::from_str_lossy("RIGHT"), DockPosition::Right);
        assert_eq!(DockPosition::from_str_lossy("bottom"), DockPosition::Bottom);
        assert_eq!(DockPosition::from_str_lossy("unknown"), DockPosition::Left);

        let mut d = DockState::new();
        assert_eq!(d.position, DockPosition::Left);
        assert_eq!(d.surface_size(), DOCK_SIDE_SZ);
        d.hovered_key = Some("tool:search".into());
        let top_y = d.side_tooltip_y_offset(true);
        d.hovered_key = Some("tool:media".into());
        let bot_y = d.side_tooltip_y_offset(true);
        assert!(top_y < 0.0 && bot_y > 0.0 && top_y < bot_y);

        assert!(d.set_position(DockPosition::Bottom));
        assert_eq!(d.surface_size(), DOCK_BOTTOM_SZ);

        // Input rect must stay strictly bounded to pill height (never full 920px height)
        let mut s = DockState::new();
        let (hx, hy, hw, hh) = s.desired_input_rect(false);
        assert_eq!(hx, 0);
        assert_eq!(hw, DOCK_HOT_STRIP_W);
        assert!(hy > 100 && hh < DOCK_SIDE_SZ.1 as i32 - 200);
        s.start_reveal();
        let (rx, ry, rw, rh) = s.desired_input_rect(false);
        assert_eq!((rx, ry, rw, rh), (0, hy, DOCK_SIDE_PILL_W, hh));
        assert_eq!(s.exclusive_zone(true), 0);
        s.toggle_pin();
        assert_eq!(s.exclusive_zone(true), DOCK_SIDE_EXCLUSIVE_W);
    }

    #[test]
    fn shelf_classifies_uris_links_notes_and_crud() {
        let (k1, l1, p1) = classify_clipboard_for_shelf("file:///tmp/demo.png").unwrap();
        assert_eq!((k1, l1.as_str(), p1.as_str()), ("file", "demo.png", "/tmp/demo.png"));

        let (k2, _, p2) = classify_clipboard_for_shelf("https://github.com/Luxion-AI/wibu-shell").unwrap();
        assert_eq!(k2, "link");
        assert!(p2.contains("wibu-shell"));

        let (k3, _, _) = classify_clipboard_for_shelf("hello shelf note").unwrap();
        assert_eq!(k3, "note");

        let mut d = DockState::new();
        d.shelf_items.clear();
        d.add_shelf_entry("file", "demo.png".into(), "/tmp/demo.png".into());
        assert_eq!(d.shelf_items.len(), 1);
        let id = d.shelf_items[0].id;
        d.remove_shelf_item(id);
        assert!(d.shelf_items.is_empty());
    }
}
