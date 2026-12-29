//! SekaiPop Arcade Sticker Wheel: dual-mode radial quick-menu featuring:
//! - **Tools mode (8 slices, `Mod+X`)**: Snip, OCR, Picker, Walls, Hub, EQ Pad, Clips, Lock
//! - **Themes mode (12 slices, `Mod+Shift+X` or `Tab`)**: Instant radial quick-access across
//!   all 12 SekaiPop/Wibu-Shell color themes + clickable center hub to cycle Dark / Darker / Light
//!   + one-click Matugen Wallpaper Auto
//! - Double-ring outer arcade bumper + 48 micro-tick dial marks & boundary diamonds
//! - Radial halftone `DotField` across the dark-enamel backing disc
//! - Double-outlined enamel wedges with slanted glossy bands on the active slice
//! - Animated `Spring1D` rotating compass reticle needle pointing at the selected sector
//! - Center enamel medallion showcasing the active badge/swatch, title, subtitle & interactive pill

use crate::anim::Spring1D;
use crate::sekai::{BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_keycap};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Fill, Frame, Path, Stroke};
use iced::widget::{Space, button, column, container, mouse_area, row, stack, text};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Length, Point, Rectangle, Shadow, Size,
    Vector,
};
use std::time::Instant;
use wibu_proto::ThemePalette;

const WHEEL_SIZE: f32 = 620.0;
const TOOLS_SECTORS: usize = 8;
const THEMES_SECTORS: usize = 12;
const MAX_SECTORS: usize = 12;
const TAU: f32 = std::f32::consts::TAU;
const FRAC_PI_2: f32 = std::f32::consts::FRAC_PI_2;
const WEDGE_INNER: f32 = 96.0;
const WEDGE_OUTER: f32 = 240.0;
const HUB_RADIUS: f32 = 84.0;
const HUB_DEAD_RADIUS: f32 = 86.0;
const WHEEL_DEAD_RADIUS: f32 = 288.0;
const POP_OFFSET: f32 = 15.0;
const ARC_STEPS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WheelMode {
    Tools,
    Themes,
    Scenes,
}

#[derive(Debug, Clone, Copy)]
pub struct SceneWheelItem {
    pub id: &'static str,
    pub short_label: &'static str,
    pub full_label: &'static str,
    pub tagline: &'static str,
    pub icon: &'static str,
    pub accent_a: Color,
    pub accent_b: Color,
}

/// 4 pure shell/hardware Scene Presets (NO auto-launching apps!).
pub const SCENE_ITEMS: [SceneWheelItem; 4] = [
    SceneWheelItem {
        id: "coding",
        short_label: "CODE",
        full_label: "Coding Focus",
        tagline: "Blueprint · Balanced · CRT",
        icon: "\u{e86f}",
        accent_a: rgb8(0x8e, 0xc5, 0xff),
        accent_b: rgb8(0x63, 0xa4, 0xff),
    },
    SceneWheelItem {
        id: "gaming-chill",
        short_label: "CHILL",
        full_label: "Gaming Chill",
        tagline: "Quiet Fan · HUD · DND",
        icon: "\u{e338}",
        accent_a: rgb8(0x7f, 0xe9, 0xa8),
        accent_b: rgb8(0x52, 0xc7, 0xb8),
    },
    SceneWheelItem {
        id: "gaming-overlord",
        short_label: "OVERLORD",
        full_label: "Gaming Overlord",
        tagline: "Max Power · Max Fan · Minimal",
        icon: "\u{e9e4}",
        accent_a: rgb8(0xff, 0x7a, 0x59),
        accent_b: rgb8(0xff, 0xc4, 0x4d),
    },
    SceneWheelItem {
        id: "chill",
        short_label: "COZY",
        full_label: "Chill Mode",
        tagline: "Espresso · 3600K · Silent",
        icon: "\u{eb45}",
        accent_a: rgb8(0xe0, 0xb0, 0x84),
        accent_b: rgb8(0xf0, 0xcf, 0xa8),
    },
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WheelHit {
    #[default]
    None,
    Hub,
    Sector(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WheelAction {
    Snip,
    Ocr,
    Picker,
    Wallpapers,
    ControlHub,
    EqPad,
    Clipboard,
    Lock,
}

impl WheelAction {
    pub const ALL: [Self; TOOLS_SECTORS] = [
        Self::Snip,
        Self::Ocr,
        Self::Picker,
        Self::Wallpapers,
        Self::ControlHub,
        Self::EqPad,
        Self::Clipboard,
        Self::Lock,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Snip => "Snip",
            Self::Ocr => "OCR",
            Self::Picker => "Picker",
            Self::Wallpapers => "Walls",
            Self::ControlHub => "Hub",
            Self::EqPad => "EQ Pad",
            Self::Clipboard => "Clips",
            Self::Lock => "Lock",
        }
    }

    pub const fn full_label(self) -> &'static str {
        match self {
            Self::Snip => "Snip Region",
            Self::Ocr => "OCR Text",
            Self::Picker => "Color Picker",
            Self::Wallpapers => "Wallpapers",
            Self::ControlHub => "Armoury Hub",
            Self::EqPad => "EQ Pad",
            Self::Clipboard => "Clipboard",
            Self::Lock => "Lock Screen",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Snip => "Capture screen area",
            Self::Ocr => "Extract text live",
            Self::Picker => "Zoom pixel loupe",
            Self::Wallpapers => "Walls & Matugen",
            Self::ControlHub => "System controls",
            Self::EqPad => "ROG Audio DSP",
            Self::Clipboard => "History & pins",
            Self::Lock => "Secure session",
        }
    }

    /// Codepoints verified present in `MaterialSymbolsRounded` (`MS_FONT`).
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Snip => "\u{e3b0}",
            Self::Ocr => "\u{e412}",
            Self::Picker => "\u{e3b8}",
            Self::Wallpapers => "\u{e3f4}",
            Self::ControlHub => "\u{e429}",
            Self::EqPad => "\u{e01d}",
            Self::Clipboard => "\u{e14f}",
            Self::Lock => "\u{e897}",
        }
    }

    pub const fn key_digit(self) -> &'static str {
        match self {
            Self::Snip => "1",
            Self::Ocr => "2",
            Self::Picker => "3",
            Self::Wallpapers => "4",
            Self::ControlHub => "5",
            Self::EqPad => "6",
            Self::Clipboard => "7",
            Self::Lock => "8",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemeWheelPreset {
    pub id: &'static str,
    pub short_label: &'static str,
    pub full_label: &'static str,
    pub tagline: &'static str,
    pub accent_a: Color,
    pub accent_b: Color,
    pub deep: Color,
}

const fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

/// 12 built-in SekaiPop / Wibu-Shell theme presets (1:1 parity with `ThemeBridge.qml` & `theming.rs`).
pub const THEME_PRESETS: [ThemeWheelPreset; THEMES_SECTORS] = [
    ThemeWheelPreset {
        id: "titanium",
        short_label: "TITAN",
        full_label: "Titanium",
        tagline: "Galaxy Enamel",
        accent_a: rgb8(0xb8, 0xd0, 0xeb),
        accent_b: rgb8(0x7e, 0xb6, 0xf7),
        deep: rgb8(0x18, 0x1d, 0x26),
    },
    ThemeWheelPreset {
        id: "vs",
        short_label: "VS",
        full_label: "Virtual Singer",
        tagline: "Miku Mint",
        accent_a: rgb8(0x04, 0xfe, 0xee),
        accent_b: rgb8(0x00, 0xff, 0xcb),
        deep: rgb8(0x23, 0x22, 0x35),
    },
    ThemeWheelPreset {
        id: "leoneed",
        short_label: "L/N",
        full_label: "Leo/need",
        tagline: "Starlight Blue",
        accent_a: rgb8(0x8e, 0xa3, 0xff),
        accent_b: rgb8(0x9f, 0xd8, 0xff),
        deep: rgb8(0x18, 0x1e, 0x3f),
    },
    ThemeWheelPreset {
        id: "mmj",
        short_label: "MMJ",
        full_label: "More More Jump",
        tagline: "Clover Mint",
        accent_a: rgb8(0xa4, 0xee, 0x55),
        accent_b: rgb8(0x7f, 0xe9, 0xa8),
        deep: rgb8(0x22, 0x3c, 0x1b),
    },
    ThemeWheelPreset {
        id: "vbs",
        short_label: "VBS",
        full_label: "Vivid BAD",
        tagline: "Street Crimson",
        accent_a: rgb8(0xff, 0x5c, 0x9a),
        accent_b: rgb8(0xff, 0x96, 0xc0),
        deep: rgb8(0x43, 0x14, 0x2c),
    },
    ThemeWheelPreset {
        id: "wxs",
        short_label: "WxS",
        full_label: "Wonderlands",
        tagline: "Carnival Gold",
        accent_a: rgb8(0xff, 0xa5, 0x1f),
        accent_b: rgb8(0xff, 0xd5, 0x4a),
        deep: rgb8(0x4b, 0x2a, 0x0c),
    },
    ThemeWheelPreset {
        id: "nightcord",
        short_label: "N25",
        full_label: "Nightcord 25",
        tagline: "Indigo 25:00",
        accent_a: rgb8(0xc0, 0x8c, 0xf2),
        accent_b: rgb8(0xe2, 0xb5, 0xff),
        deep: rgb8(0x2b, 0x1a, 0x3d),
    },
    ThemeWheelPreset {
        id: "catppuccin",
        short_label: "CATP",
        full_label: "Catppuccin",
        tagline: "Mocha Mauve",
        accent_a: rgb8(0xcb, 0xa6, 0xf7),
        accent_b: rgb8(0x89, 0xb4, 0xfa),
        deep: rgb8(0x18, 0x18, 0x25),
    },
    ThemeWheelPreset {
        id: "tokyo",
        short_label: "TOKYO",
        full_label: "Tokyo Night",
        tagline: "Storm Cyan",
        accent_a: rgb8(0x7d, 0xcf, 0xff),
        accent_b: rgb8(0x7a, 0xa2, 0xf7),
        deep: rgb8(0x1a, 0x1b, 0x26),
    },
    ThemeWheelPreset {
        id: "sakura",
        short_label: "SAKURA",
        full_label: "Sakura",
        tagline: "Blossom Rose",
        accent_a: rgb8(0xff, 0xb7, 0xd5),
        accent_b: rgb8(0xff, 0x85, 0xb3),
        deep: rgb8(0x24, 0x14, 0x1d),
    },
    ThemeWheelPreset {
        id: "rose",
        short_label: "ROSÉ",
        full_label: "Rosé Pine",
        tagline: "Velvet Dawn",
        accent_a: rgb8(0xeb, 0xbc, 0xba),
        accent_b: rgb8(0x9c, 0xcf, 0xd8),
        deep: rgb8(0x19, 0x17, 0x24),
    },
    ThemeWheelPreset {
        id: "mono",
        short_label: "MONO",
        full_label: "Monochrome",
        tagline: "Noir Minimal",
        accent_a: rgb8(0xf0, 0xf0, 0xf0),
        accent_b: rgb8(0xbd, 0xbd, 0xbd),
        deep: rgb8(0x1a, 0x1a, 0x1a),
    },
];

/// Page 2 of Theme Wheel: 6 curated SekaiPop Atelier themes (generous wide wedges).
pub const ATELIER_PRESETS: [ThemeWheelPreset; 6] = [
    ThemeWheelPreset {
        id: "matcha",
        short_label: "MATCHA",
        full_label: "Matcha Milk",
        tagline: "Sage Cream",
        accent_a: rgb8(0x9e, 0xd9, 0xa4),
        accent_b: rgb8(0xd8, 0xe8, 0xb8),
        deep: rgb8(0x1c, 0x24, 0x1d),
    },
    ThemeWheelPreset {
        id: "nord",
        short_label: "NORD",
        full_label: "Nordic Frost",
        tagline: "Glacier Slate",
        accent_a: rgb8(0x88, 0xc0, 0xd0),
        accent_b: rgb8(0x81, 0xa1, 0xc1),
        deep: rgb8(0x1d, 0x22, 0x2b),
    },
    ThemeWheelPreset {
        id: "espresso",
        short_label: "MOCHA",
        full_label: "Mocha Latte",
        tagline: "Caramel Roast",
        accent_a: rgb8(0xe0, 0xb0, 0x84),
        accent_b: rgb8(0xf0, 0xcf, 0xa8),
        deep: rgb8(0x23, 0x1a, 0x15),
    },
    ThemeWheelPreset {
        id: "gruvbox",
        short_label: "AMBER",
        full_label: "Retro Amber",
        tagline: "Warm Arcade",
        accent_a: rgb8(0xfa, 0xbd, 0x2f),
        accent_b: rgb8(0xb8, 0xbb, 0x26),
        deep: rgb8(0x22, 0x1e, 0x1a),
    },
    ThemeWheelPreset {
        id: "blueprint",
        short_label: "DRAFT",
        full_label: "Drafting Ink",
        tagline: "Cobalt Print",
        accent_a: rgb8(0x8e, 0xc5, 0xff),
        accent_b: rgb8(0xe2, 0xf0, 0xff),
        deep: rgb8(0x14, 0x20, 0x38),
    },
    ThemeWheelPreset {
        id: "sunset",
        short_label: "DUSK",
        full_label: "Dusk Arcade",
        tagline: "Peach Horizon",
        accent_a: rgb8(0xff, 0x9a, 0x76),
        accent_b: rgb8(0xff, 0xd1, 0x8a),
        deep: rgb8(0x24, 0x16, 0x1e),
    },
];

pub fn themes_for_page(page: u8) -> &'static [ThemeWheelPreset] {
    if page == 1 {
        &ATELIER_PRESETS
    } else {
        &THEME_PRESETS
    }
}

fn theme_page_and_index(id: &str) -> Option<(u8, usize)> {
    if let Some(i) = THEME_PRESETS.iter().position(|p| p.id.eq_ignore_ascii_case(id)) {
        return Some((0, i));
    }
    if let Some(i) = ATELIER_PRESETS.iter().position(|p| p.id.eq_ignore_ascii_case(id)) {
        return Some((1, i));
    }
    None
}

#[derive(Debug, Clone, Copy)]
pub enum WheelMsg {
    Hover(WheelHit),
    Cancel,
    SwitchMode(WheelMode),
    ToggleThemePage,
    Activate(WheelAction),
    ActivateTheme(&'static str),
    ApplyScene(&'static str),
    CycleThemeMode,
}

pub struct RadialWheelState {
    pub mode: WheelMode,
    pub theme_page: u8,
    pub selected: Option<usize>,
    pub hub_hovered: bool,
    closing: bool,
    open_spring: Spring1D,
    slice_pops: [Spring1D; MAX_SECTORS],
    needle_spring: Spring1D,
    last_tick: Option<Instant>,
    last_hover_sfx: Option<Instant>,
}

impl Default for RadialWheelState {
    fn default() -> Self {
        Self::new()
    }
}

fn angle_per(count: usize) -> f32 {
    TAU / count.max(1) as f32
}

fn sector_mid_angle(idx: usize, count: usize) -> f32 {
    -FRAC_PI_2 + angle_per(count) * (idx as f32 + 0.5)
}

fn shortest_angle_target(current: f32, target: f32) -> f32 {
    let diff = (target - current + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
    current + diff
}

impl RadialWheelState {
    pub fn new() -> Self {
        let init_angle = sector_mid_angle(0, TOOLS_SECTORS);
        Self {
            mode: WheelMode::Tools,
            theme_page: 0,
            selected: Some(0),
            hub_hovered: false,
            closing: false,
            open_spring: Spring1D::new(0.0, 320.0, 24.0),
            slice_pops: [Spring1D::new(0.0, 420.0, 27.0); MAX_SECTORS],
            needle_spring: Spring1D::new(init_angle, 440.0, 28.0),
            last_tick: None,
            last_hover_sfx: None,
        }
    }

    pub fn active_theme_slice(&self) -> &'static [ThemeWheelPreset] {
        themes_for_page(self.theme_page)
    }

    pub fn sector_count(&self) -> usize {
        match self.mode {
            WheelMode::Tools => TOOLS_SECTORS,
            WheelMode::Themes => self.active_theme_slice().len(),
            WheelMode::Scenes => SCENE_ITEMS.len(),
        }
    }

    #[cfg(test)]
    pub fn start_open(&mut self) {
        self.start_open_mode(WheelMode::Tools, "");
    }

    pub fn start_open_mode(&mut self, mode: WheelMode, active_preset: &str) {
        self.mode = mode;
        self.closing = false;
        self.hub_hovered = false;
        let init_idx = match mode {
            WheelMode::Tools | WheelMode::Scenes => 0,
            WheelMode::Themes => {
                if let Some((pg, idx)) = theme_page_and_index(active_preset) {
                    self.theme_page = pg;
                    idx
                } else {
                    self.theme_page = 0;
                    0
                }
            }
        };
        let count = self.sector_count();
        self.selected = Some(init_idx);
        self.last_tick = None;
        self.open_spring.stiffness = 320.0;
        self.open_spring.damping = 23.0;
        self.open_spring.snap(0.0);
        self.open_spring.set_target(1.0);
        self.needle_spring.snap(sector_mid_angle(init_idx, count));
        for (i, sp) in self.slice_pops.iter_mut().enumerate() {
            sp.snap(0.0);
            sp.set_target(if i == init_idx { 1.0 } else { 0.0 });
        }
    }

    pub fn set_mode(&mut self, mode: WheelMode, active_preset: &str) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.hub_hovered = false;
        let next_idx = match mode {
            WheelMode::Tools | WheelMode::Scenes => 0,
            WheelMode::Themes => {
                if let Some((pg, idx)) = theme_page_and_index(active_preset) {
                    self.theme_page = pg;
                    idx
                } else {
                    0
                }
            }
        };
        let count = self.sector_count();
        self.selected = Some(next_idx);
        for (i, sp) in self.slice_pops.iter_mut().enumerate() {
            sp.snap(0.0);
            sp.set_target(if i == next_idx { 1.0 } else { 0.0 });
        }
        let tgt = shortest_angle_target(
            self.needle_spring.pos,
            sector_mid_angle(next_idx, count),
        );
        self.needle_spring.set_target(tgt);
    }

    pub fn toggle_theme_page(&mut self, active_preset: &str) {
        self.theme_page = if self.theme_page == 0 { 1 } else { 0 };
        self.hub_hovered = false;
        let list = self.active_theme_slice();
        let next_idx = list
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case(active_preset))
            .unwrap_or(0);
        let count = list.len();
        self.selected = Some(next_idx);
        for (i, sp) in self.slice_pops.iter_mut().enumerate() {
            sp.snap(0.0);
            sp.set_target(if i == next_idx { 1.0 } else { 0.0 });
        }
        let tgt = shortest_angle_target(
            self.needle_spring.pos,
            sector_mid_angle(next_idx, count),
        );
        self.needle_spring.set_target(tgt);
    }

    pub fn toggle_mode(&mut self, active_preset: &str) {
        let next = match self.mode {
            WheelMode::Tools => WheelMode::Themes,
            WheelMode::Themes => WheelMode::Scenes,
            WheelMode::Scenes => WheelMode::Tools,
        };
        self.set_mode(next, active_preset);
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        self.last_tick = Some(now);
    }

    pub fn start_close(&mut self) {
        self.closing = true;
        self.open_spring.stiffness = 420.0;
        self.open_spring.damping = 38.0;
        self.open_spring.set_target(0.0);
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn has_active_anim(&self) -> bool {
        !self.open_spring.is_settled()
            || !self.needle_spring.is_settled()
            || self.slice_pops.iter().any(|s| !s.is_settled())
    }

    /// Advances all springs. Returns `true` when a close animation finished.
    pub fn step_anim(&mut self, now: Instant) -> bool {
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.016)
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);
        let moving_open = self.open_spring.step(dt);
        let _ = self.needle_spring.step(dt);
        let count = self.sector_count();
        for (i, sp) in self.slice_pops.iter_mut().enumerate() {
            let active = i < count && self.selected == Some(i) && !self.hub_hovered;
            sp.set_target(if active { 1.0 } else { 0.0 });
            let _ = sp.step(dt);
        }
        self.closing && (!moving_open || self.open_spring.pos <= 0.02)
    }

    pub fn step_sel(&mut self, delta: i32) {
        let count = self.sector_count();
        let cur = self.selected.unwrap_or(0) as i32;
        let next = (cur + delta).rem_euclid(count as i32) as usize;
        self.hub_hovered = false;
        self.selected = Some(next);
        self.sync_slice_targets();
    }

    pub fn select_index(&mut self, idx: usize) {
        if idx < self.sector_count() {
            self.hub_hovered = false;
            self.selected = Some(idx);
            self.sync_slice_targets();
        }
    }

    /// Returns `true` when hover moved to a new target and the 45ms SFX debounce allows a tick.
    pub fn set_hover(&mut self, hit: WheelHit) -> bool {
        let prev = (self.selected, self.hub_hovered);
        match hit {
            WheelHit::Sector(i) => self.select_index(i),
            WheelHit::Hub => {
                self.hub_hovered = self.mode == WheelMode::Themes;
                self.sync_slice_targets();
            }
            WheelHit::None => {
                if self.hub_hovered {
                    self.hub_hovered = false;
                    self.sync_slice_targets();
                }
            }
        }
        let changed = (self.selected, self.hub_hovered) != prev;
        if changed && !matches!(hit, WheelHit::None) {
            let now = Instant::now();
            if self
                .last_hover_sfx
                .is_none_or(|t| now.duration_since(t).as_millis() >= 45)
            {
                self.last_hover_sfx = Some(now);
                return true;
            }
        }
        false
    }

    fn sync_slice_targets(&mut self) {
        let count = self.sector_count();
        for (i, sp) in self.slice_pops.iter_mut().enumerate() {
            let active = i < count && self.selected == Some(i) && !self.hub_hovered;
            sp.set_target(if active { 1.0 } else { 0.0 });
        }
        if let Some(i) = self.selected
            && i < count
        {
            let tgt = shortest_angle_target(
                self.needle_spring.pos,
                sector_mid_angle(i, count),
            );
            self.needle_spring.set_target(tgt);
        }
    }

    pub fn selected_action(&self) -> Option<WheelAction> {
        if self.mode != WheelMode::Tools {
            return None;
        }
        self.selected.and_then(|i| WheelAction::ALL.get(i).copied())
    }

    pub fn selected_theme(&self) -> Option<&'static ThemeWheelPreset> {
        if self.mode != WheelMode::Themes {
            return None;
        }
        self.selected.and_then(|i| self.active_theme_slice().get(i))
    }

    pub fn selected_scene(&self) -> Option<&'static SceneWheelItem> {
        if self.mode != WheelMode::Scenes {
            return None;
        }
        self.selected.and_then(|i| SCENE_ITEMS.get(i))
    }

    /// Sector under a wheel-space cursor for the default 8-sector layout, clockwise from top (`-PI/2`).
    #[cfg(test)]
    pub fn sector_from_cursor(p: Point) -> Option<usize> {
        match Self::hit_from_cursor(p, TOOLS_SECTORS) {
            WheelHit::Sector(i) => Some(i),
            _ => None,
        }
    }

    /// Full hit test under a wheel-space cursor for `count` sectors (hub, sector, or none).
    pub fn hit_from_cursor(p: Point, count: usize) -> WheelHit {
        let c = WHEEL_SIZE * 0.5;
        let dx = p.x - c;
        let dy = p.y - c;
        let dist = dx.hypot(dy);
        if dist <= HUB_RADIUS {
            return WheelHit::Hub;
        }
        if !(HUB_DEAD_RADIUS..=WHEEL_DEAD_RADIUS).contains(&dist) {
            return WheelHit::None;
        }
        let theta = dy.atan2(dx) + FRAC_PI_2;
        let sector = (theta / angle_per(count))
            .rem_euclid(count as f32)
            .floor() as usize;
        WheelHit::Sector(sector % count)
    }

    pub fn view<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, WheelMsg> {
        let c = SekaiPalette::from_theme(palette);
        let chip_ink = c.ring_white;
        let p = self.open_spring.pos.clamp(0.0, 1.15);
        let scrim_a = (0.54 * p.min(1.0)).clamp(0.0, 0.58);
        let is_themes = self.mode == WheelMode::Themes;
        let active_preset_idx = theme_page_and_index(&palette.theme_preset)
            .filter(|(pg, _)| *pg == self.theme_page)
            .map(|(_, idx)| idx);
        let is_matugen = palette.theme_preset.eq_ignore_ascii_case("matugen");

        // Top mode switcher bar: [Tools | Themes] + Tab keycap (+ Matugen pill in Themes mode)
        let mode_pill_btn = |icon: &'static str, label: &'static str, active: bool, msg: WheelMsg| {
            button(
                row![
                    text(icon)
                        .font(MS_FONT)
                        .size(15.0)
                        .color(if active { c.on_accent } else { c.accent_mint }),
                    text(label)
                        .font(BOLD_FONT)
                        .size(11.5)
                        .color(if active { c.on_accent } else { chip_ink }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 13])
            .on_press(msg)
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered);
                let bg = if active {
                    c.accent_mint
                } else if hovered {
                    mix_col(c.chip_fill, c.ring_white, 0.14)
                } else {
                    c.chip_fill
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: if active { c.on_accent } else { chip_ink },
                    border: Border {
                        color: if active { c.line } else { c.ring_white },
                        width: if active { 1.6 } else { 1.2 },
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }
            })
        };

        let mut top_row = row![
            mode_pill_btn(
                "\u{e5c3}",
                "Tools",
                self.mode == WheelMode::Tools,
                WheelMsg::SwitchMode(WheelMode::Tools),
            ),
            mode_pill_btn(
                "\u{e40a}",
                "Themes",
                is_themes,
                WheelMsg::SwitchMode(WheelMode::Themes),
            ),
            mode_pill_btn(
                "\u{e8b8}",
                "Scenes",
                self.mode == WheelMode::Scenes,
                WheelMsg::SwitchMode(WheelMode::Scenes),
            ),
            Space::new().width(4),
            sekai_keycap("Tab", c),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if is_themes {
            let page_lbl = if self.theme_page == 0 {
                "1/2 · Classics"
            } else {
                "2/2 · Atelier"
            };
            top_row = top_row
                .push(Space::new().width(6))
                .push(mode_pill_btn(
                    "\u{e8d4}",
                    page_lbl,
                    self.theme_page == 1,
                    WheelMsg::ToggleThemePage,
                ))
                .push(sekai_keycap("P", c))
                .push(Space::new().width(4))
                .push(mode_pill_btn(
                    "\u{e3f4}",
                    "Matugen",
                    is_matugen,
                    WheelMsg::ActivateTheme("matugen"),
                ))
                .push(sekai_keycap("A", c));
        }

        let top_bar = container(top_row)
            .padding([7, 12])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface)),
                border: Border {
                    color: c.ring_white,
                    width: 2.0,
                    radius: 15.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let wheel = Canvas::new(WheelCanvas {
            c,
            chip_ink,
            mode: self.mode,
            theme_page: self.theme_page,
            theme_mode: palette.theme_mode.clone(),
            active_preset_idx,
            open_p: p,
            selected: self.selected,
            hub_hovered: self.hub_hovered,
            pops: self.slice_pops.map(|s| s.pos),
            needle_angle: self.needle_spring.pos,
        })
        .width(Length::Fixed(WHEEL_SIZE))
        .height(Length::Fixed(WHEEL_SIZE));

        let hint_row = match self.mode {
            WheelMode::Themes => row![
                sekai_keycap("Click", c),
                text("apply").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Center", c),
                text("dark/light").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("←→", c),
                text("move").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("P", c),
                text("page").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("M", c),
                text("mode").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Esc", c),
                text("close").font(MED_FONT).size(10.5).color(c.ink_sub),
            ],
            WheelMode::Scenes => row![
                sekai_keycap("1–4", c),
                text("apply").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("←→", c),
                text("move").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Tab", c),
                text("mode").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Enter", c),
                text("set").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Esc", c),
                text("close").font(MED_FONT).size(10.5).color(c.ink_sub),
            ],
            WheelMode::Tools => row![
                sekai_keycap("1–8", c),
                text("run").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("↑↓←→", c),
                text("move").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Tab", c),
                text("mode").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Enter", c),
                text("open").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Esc", c),
                text("close").font(MED_FONT).size(10.5).color(c.ink_sub),
            ],
        };

        let hint = container(hint_row.spacing(5).align_y(Alignment::Center))
            .padding([8, 16])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface)),
                border: Border {
                    color: c.ring_white,
                    width: 2.0,
                    radius: 15.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 4.0),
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
                        a: scrim_a,
                        ..c.line
                    })),
                    ..Default::default()
                }),
        )
        .on_press(WheelMsg::Cancel)
        .on_right_press(WheelMsg::Cancel);

        let content = container(
            column![
                top_bar,
                Space::new().height(6),
                wheel,
                Space::new().height(6),
                hint,
            ]
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill);

        stack![backdrop, content]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

fn wedge_path(center: Point, idx: usize, count: usize, gap: f32, inner: f32, outer: f32) -> Path {
    let ap = angle_per(count);
    let start = -FRAC_PI_2 + ap * (idx as f32) + gap * 0.5;
    let end = start + ap - gap;
    let pt = |a: f32, r: f32| Point::new(center.x + a.cos() * r, center.y + a.sin() * r);
    Path::new(|b| {
        b.move_to(pt(start, outer));
        for s in 1..=ARC_STEPS {
            let t = s as f32 / ARC_STEPS as f32;
            b.line_to(pt(start + (end - start) * t, outer));
        }
        for s in (0..=ARC_STEPS).rev() {
            let t = s as f32 / ARC_STEPS as f32;
            b.line_to(pt(start + (end - start) * t, inner));
        }
        b.close();
    })
}

fn arc_stroke_path(center: Point, radius: f32, start: f32, end: f32) -> Path {
    Path::new(|b| {
        for s in 0..=14 {
            let t = s as f32 / 14.0;
            let a = start + (end - start) * t;
            let p = Point::new(center.x + a.cos() * radius, center.y + a.sin() * radius);
            if s == 0 {
                b.move_to(p);
            } else {
                b.line_to(p);
            }
        }
    })
}

fn diamond_path(center: Point, r: f32) -> Path {
    Path::new(|b| {
        b.move_to(Point::new(center.x, center.y - r));
        b.line_to(Point::new(center.x + r, center.y));
        b.line_to(Point::new(center.x, center.y + r));
        b.line_to(Point::new(center.x - r, center.y));
        b.close();
    })
}

fn half_circle_path(center: Point, r: f32, start_angle: f32, end_angle: f32) -> Path {
    Path::new(|b| {
        for s in 0..=16 {
            let t = s as f32 / 16.0;
            let a = start_angle + (end_angle - start_angle) * t;
            let p = Point::new(center.x + a.cos() * r, center.y + a.sin() * r);
            if s == 0 {
                b.move_to(p);
            } else {
                b.line_to(p);
            }
        }
        b.close();
    })
}

fn draw_centered_text(
    frame: &mut Frame,
    content: String,
    position: Point,
    size: f32,
    font: iced::Font,
    color: Color,
) {
    frame.fill_text(canvas::Text {
        content,
        position,
        color,
        size: size.into(),
        font,
        align_x: Alignment::Center.into(),
        align_y: iced::alignment::Vertical::Center,
        ..Default::default()
    });
}

/// Draw chunky sticker-style outlined text inside Canvas (dark halo + crisp foreground).
fn draw_sticker_label(
    frame: &mut Frame,
    content: String,
    position: Point,
    size: f32,
    font: iced::Font,
    fg: Color,
    outline: Color,
) {
    for (ox, oy) in [(-1.3, 0.0), (1.3, 0.0), (0.0, -1.3), (0.0, 1.3), (0.0, 1.8)] {
        draw_centered_text(
            frame,
            content.clone(),
            Point::new(position.x + ox, position.y + oy),
            size,
            font,
            outline,
        );
    }
    draw_centered_text(frame, content, position, size, font, fg);
}

struct WheelCanvas {
    c: SekaiPalette,
    chip_ink: Color,
    mode: WheelMode,
    theme_page: u8,
    theme_mode: String,
    active_preset_idx: Option<usize>,
    open_p: f32,
    selected: Option<usize>,
    hub_hovered: bool,
    pops: [f32; MAX_SECTORS],
    needle_angle: f32,
}

impl WheelCanvas {
    fn sector_count(&self) -> usize {
        match self.mode {
            WheelMode::Tools => TOOLS_SECTORS,
            WheelMode::Themes => themes_for_page(self.theme_page).len(),
            WheelMode::Scenes => SCENE_ITEMS.len(),
        }
    }
}

impl canvas::Program<WheelMsg> for WheelCanvas {
    type State = WheelHit;

    fn update(
        &self,
        last_hover: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<WheelMsg>> {
        let count = self.sector_count();
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let next = cursor
                    .position_in(bounds)
                    .map(|pt| RadialWheelState::hit_from_cursor(pt, count))
                    .unwrap_or(WheelHit::None);
                if next != *last_hover {
                    *last_hover = next;
                    return Some(canvas::Action::publish(WheelMsg::Hover(next)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let hit = cursor
                    .position_in(bounds)
                    .map(|pt| RadialWheelState::hit_from_cursor(pt, count))
                    .unwrap_or(WheelHit::None);
                let msg = match (self.mode, hit) {
                    (WheelMode::Tools, WheelHit::Sector(i)) => {
                        WheelAction::ALL.get(i).copied().map_or(WheelMsg::Cancel, WheelMsg::Activate)
                    }
                    (WheelMode::Themes, WheelHit::Sector(i)) => {
                        themes_for_page(self.theme_page)
                            .get(i)
                            .map_or(WheelMsg::Cancel, |p| WheelMsg::ActivateTheme(p.id))
                    }
                    (WheelMode::Scenes, WheelHit::Sector(i)) => {
                        SCENE_ITEMS
                            .get(i)
                            .map_or(WheelMsg::Cancel, |s| WheelMsg::ApplyScene(s.id))
                    }
                    (WheelMode::Themes, WheelHit::Hub) => WheelMsg::CycleThemeMode,
                    _ => WheelMsg::Cancel,
                };
                Some(canvas::Action::publish(msg).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                Some(canvas::Action::publish(WheelMsg::Cancel).and_capture())
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let count = self.sector_count();
        match cursor
            .position_in(bounds)
            .map(|pt| RadialWheelState::hit_from_cursor(pt, count))
            .unwrap_or(WheelHit::None)
        {
            WheelHit::Sector(_) => mouse::Interaction::Pointer,
            WheelHit::Hub if self.mode == WheelMode::Themes => mouse::Interaction::Pointer,
            _ => mouse::Interaction::Idle,
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = self.c;
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let scale = (0.72 + 0.28 * self.open_p).max(0.1);
        let inner = WEDGE_INNER * scale;
        let outer = WEDGE_OUTER * scale;
        let count = self.sector_count();
        let ap = angle_per(count);
        let gap = if self.mode == WheelMode::Themes { 0.036 } else { 0.042 };

        // 1. Double-ring outer arcade bumper + recessed enamel dial track.
        let bumper_r = (WEDGE_OUTER + 30.0) * scale;
        let ring_r = (WEDGE_OUTER + 23.0) * scale;
        let dial_r = (WEDGE_OUTER + 15.0) * scale;
        frame.fill(
            &Path::circle(Point::new(center.x + 4.0, center.y + 8.0), bumper_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(center, bumper_r), c.surface_hover);
        frame.stroke(
            &Path::circle(center, bumper_r),
            Stroke::default().with_color(c.line).with_width(3.6),
        );
        frame.stroke(
            &Path::circle(center, bumper_r - 3.6),
            Stroke::default().with_color(c.ring_white).with_width(2.0),
        );
        frame.fill(&Path::circle(center, dial_r), c.surface);
        frame.stroke(
            &Path::circle(center, dial_r),
            Stroke::default()
                .with_color(Color {
                    a: 0.45,
                    ..c.surface_divider
                })
                .with_width(1.4),
        );

        // 2. Radial halftone DotField across the backing track (SekaiPop DNA).
        let dot_rings = [110.0, 136.0, 162.0, 188.0, 214.0, 246.0];
        for (ri, &rr) in dot_rings.iter().enumerate() {
            let r = rr * scale;
            let dot_count = 24 + ri * 8;
            let a = (0.14 - ri as f32 * 0.015).max(0.05);
            let dot_col = Color { a, ..c.ring_white };
            let phase = if ri % 2 == 1 {
                TAU / (dot_count as f32 * 2.0)
            } else {
                0.0
            };
            for k in 0..dot_count {
                let ang = phase + TAU * (k as f32 / dot_count as f32);
                let pt = Point::new(center.x + ang.cos() * r, center.y + ang.sin() * r);
                frame.fill(&Path::circle(pt, 1.45 * scale), dot_col);
            }
        }

        // 3. 48 radial micro-tick dial marks + sector boundary diamonds.
        let boundary_step = 48usize / count;
        for t in 0usize..48 {
            let ang = -FRAC_PI_2 + TAU * (t as f32 / 48.0);
            let is_boundary = t.is_multiple_of(boundary_step);
            if is_boundary {
                let dp = Point::new(
                    center.x + ang.cos() * (ring_r + 0.5 * scale),
                    center.y + ang.sin() * (ring_r + 0.5 * scale),
                );
                frame.fill(&diamond_path(dp, 3.5 * scale), c.ring_white);
            } else {
                let r0 = ring_r - 1.0 * scale;
                let r1 = bumper_r - 6.8 * scale;
                let tick = Path::line(
                    Point::new(center.x + ang.cos() * r0, center.y + ang.sin() * r0),
                    Point::new(center.x + ang.cos() * r1, center.y + ang.sin() * r1),
                );
                frame.stroke(
                    &tick,
                    Stroke::default()
                        .with_color(Color {
                            a: 0.42,
                            ..c.surface_divider
                        })
                        .with_width(1.2 * scale),
                );
            }
        }

        match self.mode {
            WheelMode::Tools => {
                self.draw_tools_wedges_and_hub(&mut frame, center, scale, inner, outer, ap, gap);
            }
            WheelMode::Themes => {
                self.draw_themes_wedges_and_hub(&mut frame, center, scale, inner, outer, ap, gap);
            }
            WheelMode::Scenes => {
                self.draw_scenes_wedges_and_hub(&mut frame, center, scale, inner, outer, ap, gap);
            }
        }

        vec![frame.into_geometry()]
    }
}

impl WheelCanvas {
    #[allow(clippy::too_many_arguments)]
    fn draw_scenes_wedges_and_hub(
        &self,
        frame: &mut Frame,
        center: Point,
        scale: f32,
        inner: f32,
        outer: f32,
        _ap: f32,
        gap: f32,
    ) {
        let c = self.c;
        for (i, sc) in SCENE_ITEMS.iter().enumerate() {
            let selected = self.selected == Some(i) && !self.hub_hovered;
            let pop = self.pops[i].max(0.0);
            let mid = sector_mid_angle(i, SCENE_ITEMS.len());
            let off = POP_OFFSET * pop * scale;
            let popped = Point::new(center.x + mid.cos() * off, center.y + mid.sin() * off);

            let wedge = wedge_path(popped, i, SCENE_ITEMS.len(), gap, inner, outer);
            let sh = wedge_path(
                Point::new(popped.x + 1.5, popped.y + 4.0 * scale),
                i,
                SCENE_ITEMS.len(),
                gap,
                inner,
                outer,
            );
            frame.fill(&sh, c.line_shadow);

            let top_pt = Point::new(popped.x + mid.cos() * outer, popped.y + mid.sin() * outer);
            let bot_pt = Point::new(popped.x + mid.cos() * inner, popped.y + mid.sin() * inner);
            let fill_style = if selected {
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(sc.accent_a, c.ring_white, 0.20))
                    .add_stop(0.55, sc.accent_a)
                    .add_stop(1.0, sc.accent_b);
                Fill::from(canvas::Gradient::Linear(grad))
            } else {
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(c.surface_hover, sc.accent_a, 0.16))
                    .add_stop(1.0, c.surface);
                Fill::from(canvas::Gradient::Linear(grad))
            };
            frame.fill(&wedge, fill_style);
            frame.stroke(
                &wedge,
                Stroke::default().with_color(c.line).with_width(2.4 * scale),
            );
            frame.stroke(
                &wedge_path(
                    popped,
                    i,
                    SCENE_ITEMS.len(),
                    gap,
                    inner + 2.4 * scale,
                    outer - 2.4 * scale,
                ),
                Stroke::default()
                    .with_color(if selected {
                        c.ring_white
                    } else {
                        Color {
                            a: 0.45,
                            ..c.ring_white
                        }
                    })
                    .with_width(if selected { 1.8 * scale } else { 1.1 * scale }),
            );

            let icon_dist = inner + (outer - inner) * 0.42;
            let icon_pt = Point::new(
                popped.x + mid.cos() * icon_dist,
                popped.y + mid.sin() * icon_dist,
            );
            let lbl_dist = inner + (outer - inner) * 0.68;
            let lbl_pt = Point::new(
                popped.x + mid.cos() * lbl_dist,
                popped.y + mid.sin() * lbl_dist,
            );
            draw_centered_text(
                frame,
                sc.icon.to_string(),
                icon_pt,
                34.0 * scale,
                MS_FONT,
                if selected { c.on_accent } else { sc.accent_a },
            );
            if selected {
                draw_sticker_label(
                    frame,
                    sc.short_label.to_string(),
                    lbl_pt,
                    12.5 * scale,
                    BOLD_FONT,
                    c.ring_white,
                    c.line,
                );
            } else {
                draw_centered_text(
                    frame,
                    sc.short_label.to_string(),
                    lbl_pt,
                    11.5 * scale,
                    BOLD_FONT,
                    c.ink,
                );
            }
        }

        let active_idx = self.selected.unwrap_or(0).min(SCENE_ITEMS.len() - 1);
        let active_sc = &SCENE_ITEMS[active_idx];
        self.draw_needle(frame, center, scale, active_sc.accent_a);

        let hub_r = HUB_RADIUS * scale;
        frame.fill(
            &Path::circle(Point::new(center.x + 2.5, center.y + 5.5), hub_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(center, hub_r), c.surface);
        frame.stroke(
            &Path::circle(center, hub_r),
            Stroke::default().with_color(c.line).with_width(3.2),
        );
        frame.stroke(
            &Path::circle(center, hub_r - 3.6),
            Stroke::default().with_color(active_sc.accent_a).with_width(2.0),
        );
        draw_centered_text(
            frame,
            active_sc.icon.to_string(),
            Point::new(center.x, center.y - 26.0 * scale),
            26.0 * scale,
            MS_FONT,
            active_sc.accent_a,
        );
        draw_centered_text(
            frame,
            active_sc.full_label.to_string(),
            Point::new(center.x, center.y + 4.0 * scale),
            12.8 * scale,
            BOLD_FONT,
            c.ink,
        );
        draw_centered_text(
            frame,
            active_sc.tagline.to_string(),
            Point::new(center.x, center.y + 22.0 * scale),
            8.4 * scale,
            MED_FONT,
            c.ink_sub,
        );
        draw_centered_text(
            frame,
            "No apps launched".to_string(),
            Point::new(center.x, center.y + 37.0 * scale),
            7.8 * scale,
            MED_FONT,
            Color { a: 0.72, ..c.ink_sub },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tools_wedges_and_hub(
        &self,
        frame: &mut Frame,
        center: Point,
        scale: f32,
        inner: f32,
        outer: f32,
        ap: f32,
        gap: f32,
    ) {
        let c = self.c;
        let slice_accents = [
            c.accent_mint,
            c.yellow,
            c.pink,
            c.accent_cyan,
            c.accent_alt,
            c.green,
            c.lavender,
            c.coral,
        ];

        for i in 0..TOOLS_SECTORS {
            let action = WheelAction::ALL[i];
            let selected = self.selected == Some(i);
            let pop = self.pops[i].max(0.0);
            let mid = sector_mid_angle(i, TOOLS_SECTORS);
            let start = -FRAC_PI_2 + ap * (i as f32) + gap * 0.5;
            let end = start + ap - gap;
            let off = POP_OFFSET * pop * scale;
            let popped = Point::new(center.x + mid.cos() * off, center.y + mid.sin() * off);

            let wedge = wedge_path(popped, i, TOOLS_SECTORS, gap, inner, outer);
            let accent = slice_accents[i];

            let sh_off = if pop > 0.04 { 5.5 } else { 3.0 };
            let sh = wedge_path(
                Point::new(popped.x + 2.0, popped.y + sh_off),
                i,
                TOOLS_SECTORS,
                gap,
                inner,
                outer,
            );
            frame.fill(&sh, c.line_shadow);

            let top_pt = Point::new(popped.x + mid.cos() * outer, popped.y + mid.sin() * outer);
            let bot_pt = Point::new(popped.x + mid.cos() * inner, popped.y + mid.sin() * inner);
            let fill_style = if selected {
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(accent, c.ring_white, 0.24))
                    .add_stop(1.0, accent);
                Fill::from(canvas::Gradient::Linear(grad))
            } else {
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(c.surface_hover, c.surface, 0.3))
                    .add_stop(1.0, c.surface);
                Fill::from(canvas::Gradient::Linear(grad))
            };
            frame.fill(&wedge, fill_style);

            if selected {
                let band_a = start + (end - start) * 0.22;
                let band_b = start + (end - start) * 0.42;
                let glossy = Path::new(|b| {
                    b.move_to(Point::new(
                        popped.x + band_a.cos() * (inner + 4.0 * scale),
                        popped.y + band_a.sin() * (inner + 4.0 * scale),
                    ));
                    b.line_to(Point::new(
                        popped.x + band_b.cos() * (outer - 4.0 * scale),
                        popped.y + band_b.sin() * (outer - 4.0 * scale),
                    ));
                    let band_c = band_b + 0.08;
                    b.line_to(Point::new(
                        popped.x + band_c.cos() * (outer - 4.0 * scale),
                        popped.y + band_c.sin() * (outer - 4.0 * scale),
                    ));
                    let band_d = band_a + 0.08;
                    b.line_to(Point::new(
                        popped.x + band_d.cos() * (inner + 4.0 * scale),
                        popped.y + band_d.sin() * (inner + 4.0 * scale),
                    ));
                    b.close();
                });
                frame.fill(
                    &glossy,
                    Color {
                        a: 0.24,
                        ..c.ring_white
                    },
                );
            } else {
                let spec_arc = arc_stroke_path(
                    popped,
                    outer - 5.0 * scale,
                    start + 0.05,
                    end - 0.05,
                );
                frame.stroke(
                    &spec_arc,
                    Stroke::default()
                        .with_color(Color { a: 0.55, ..accent })
                        .with_width(3.0 * scale),
                );
            }

            frame.stroke(
                &wedge,
                Stroke::default()
                    .with_color(c.line)
                    .with_width(if selected { 3.0 } else { 2.0 }),
            );
            let inner_rim = wedge_path(popped, i, TOOLS_SECTORS, gap, inner + 2.6, outer - 2.6);
            frame.stroke(
                &inner_rim,
                Stroke::default()
                    .with_color(if selected {
                        c.ring_white
                    } else {
                        Color {
                            a: 0.32,
                            ..c.ring_white
                        }
                    })
                    .with_width(if selected { 1.9 } else { 1.0 }),
            );

            let label_r = (inner + outer) * 0.5;
            let icon_pt = Point::new(
                popped.x + mid.cos() * (label_r - 17.0 * scale),
                popped.y + mid.sin() * (label_r - 17.0 * scale),
            );
            let txt_pt = Point::new(
                popped.x + mid.cos() * (label_r + 17.0 * scale),
                popped.y + mid.sin() * (label_r + 17.0 * scale),
            );
            let digit_pt = Point::new(
                popped.x + mid.cos() * (outer - 22.0 * scale),
                popped.y + mid.sin() * (outer - 22.0 * scale),
            );

            if selected {
                draw_centered_text(
                    frame,
                    action.icon().to_string(),
                    Point::new(icon_pt.x, icon_pt.y + 1.4),
                    26.0 * scale,
                    MS_FONT,
                    Color { a: 0.35, ..c.line },
                );
                draw_centered_text(
                    frame,
                    action.icon().to_string(),
                    icon_pt,
                    26.0 * scale,
                    MS_FONT,
                    c.on_accent,
                );
                draw_sticker_label(
                    frame,
                    action.label().to_string(),
                    txt_pt,
                    11.2 * scale,
                    BOLD_FONT,
                    c.ring_white,
                    c.line,
                );
            } else {
                draw_centered_text(
                    frame,
                    action.icon().to_string(),
                    icon_pt,
                    23.5 * scale,
                    MS_FONT,
                    mix_col(c.ink, accent, 0.28),
                );
                draw_centered_text(
                    frame,
                    action.label().to_string(),
                    txt_pt,
                    10.6 * scale,
                    BOLD_FONT,
                    c.ink_sub,
                );
            }

            let chip_sz = Size::new(20.0 * scale, 16.0 * scale);
            let chip_pos = Point::new(
                digit_pt.x - chip_sz.width * 0.5,
                digit_pt.y - chip_sz.height * 0.5,
            );
            let chip_rect = Path::rounded_rectangle(chip_pos, chip_sz, 6.0.into());
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(chip_pos.x, chip_pos.y + 1.8),
                    chip_sz,
                    6.0.into(),
                ),
                c.line_shadow,
            );
            frame.fill(&chip_rect, if selected { c.line } else { c.chip_fill });
            frame.stroke(
                &chip_rect,
                Stroke::default()
                    .with_color(if selected {
                        c.ring_white
                    } else {
                        Color { a: 0.65, ..accent }
                    })
                    .with_width(1.3),
            );
            draw_centered_text(
                frame,
                action.key_digit().to_string(),
                digit_pt,
                9.2 * scale,
                BOLD_FONT,
                self.chip_ink,
            );
        }

        // Compass reticle needle
        let active_idx = self.selected.unwrap_or(0).min(TOOLS_SECTORS - 1);
        let active_accent = slice_accents[active_idx];
        self.draw_needle(frame, center, scale, active_accent);

        // Center double-ring enamel medallion hub
        let hub_r = HUB_RADIUS * scale;
        frame.fill(
            &Path::circle(Point::new(center.x + 2.5, center.y + 5.5), hub_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(center, hub_r), c.surface);
        frame.stroke(
            &Path::circle(center, hub_r),
            Stroke::default().with_color(c.line).with_width(3.2),
        );
        frame.stroke(
            &Path::circle(center, hub_r - 3.6),
            Stroke::default().with_color(c.ring_white).with_width(2.0),
        );

        let (hub_icon, hub_title, hub_sub, hub_key) =
            match self.selected.and_then(|i| WheelAction::ALL.get(i)) {
                Some(act) => (act.icon(), act.full_label(), act.subtitle(), act.key_digit()),
                None => ("\u{e5c3}", "Quick Wheel", "Pick an action", "1–8"),
            };

        let badge_c = Point::new(center.x, center.y - 32.0 * scale);
        let badge_r = 21.0 * scale;
        frame.fill(
            &Path::circle(Point::new(badge_c.x, badge_c.y + 2.2), badge_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(badge_c, badge_r), active_accent);
        frame.stroke(
            &Path::circle(badge_c, badge_r),
            Stroke::default().with_color(c.ring_white).with_width(1.8),
        );
        draw_centered_text(
            frame,
            hub_icon.to_string(),
            badge_c,
            21.0 * scale,
            MS_FONT,
            c.on_accent,
        );

        draw_centered_text(
            frame,
            hub_title.to_string(),
            Point::new(center.x, center.y + 4.0 * scale),
            13.6 * scale,
            BOLD_FONT,
            c.ink,
        );
        draw_centered_text(
            frame,
            hub_sub.to_string(),
            Point::new(center.x, center.y + 22.0 * scale),
            9.2 * scale,
            MED_FONT,
            c.ink_sub,
        );

        let kc_sz = Size::new(28.0 * scale, 17.0 * scale);
        let kc_pos = Point::new(center.x - kc_sz.width * 0.5, center.y + 38.0 * scale);
        let kc_path = Path::rounded_rectangle(kc_pos, kc_sz, 6.0.into());
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(kc_pos.x, kc_pos.y + 2.0),
                kc_sz,
                6.0.into(),
            ),
            c.line_shadow,
        );
        frame.fill(&kc_path, c.chip_fill);
        frame.stroke(
            &kc_path,
            Stroke::default().with_color(c.ring_white).with_width(1.2),
        );
        draw_centered_text(
            frame,
            hub_key.to_string(),
            Point::new(center.x, kc_pos.y + kc_sz.height * 0.5),
            9.5 * scale,
            BOLD_FONT,
            self.chip_ink,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_themes_wedges_and_hub(
        &self,
        frame: &mut Frame,
        center: Point,
        scale: f32,
        inner: f32,
        outer: f32,
        ap: f32,
        gap: f32,
    ) {
        let c = self.c;
        let presets = themes_for_page(self.theme_page);
        let p_count = presets.len();

        for (i, preset) in presets.iter().enumerate() {
            let selected = self.selected == Some(i) && !self.hub_hovered;
            let is_applied = self.active_preset_idx == Some(i);
            let pop = self.pops[i].max(0.0);
            let mid = sector_mid_angle(i, p_count);
            let start = -FRAC_PI_2 + ap * (i as f32) + gap * 0.5;
            let end = start + ap - gap;
            let off = POP_OFFSET * pop * scale;
            let popped = Point::new(center.x + mid.cos() * off, center.y + mid.sin() * off);

            let wedge = wedge_path(popped, i, p_count, gap, inner, outer);

            // Hard offset shadow
            let sh_off = if pop > 0.04 { 5.5 } else { 3.0 };
            let sh = wedge_path(
                Point::new(popped.x + 2.0, popped.y + sh_off),
                i,
                p_count,
                gap,
                inner,
                outer,
            );
            frame.fill(&sh, c.line_shadow);

            // Wedge body gradient
            let top_pt = Point::new(popped.x + mid.cos() * outer, popped.y + mid.sin() * outer);
            let bot_pt = Point::new(popped.x + mid.cos() * inner, popped.y + mid.sin() * inner);
            let fill_style = if selected {
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(preset.accent_a, c.ring_white, 0.24))
                    .add_stop(0.55, preset.accent_a)
                    .add_stop(1.0, preset.accent_b);
                Fill::from(canvas::Gradient::Linear(grad))
            } else {
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(c.surface_hover, preset.deep, 0.18))
                    .add_stop(1.0, c.surface);
                Fill::from(canvas::Gradient::Linear(grad))
            };
            frame.fill(&wedge, fill_style);

            // Glossy band on active slice, or dual-color rim arc on inactive slice
            if selected {
                let band_a = start + (end - start) * 0.18;
                let band_b = start + (end - start) * 0.44;
                let glossy = Path::new(|b| {
                    b.move_to(Point::new(
                        popped.x + band_a.cos() * (inner + 3.0 * scale),
                        popped.y + band_a.sin() * (inner + 3.0 * scale),
                    ));
                    b.line_to(Point::new(
                        popped.x + band_b.cos() * (outer - 3.0 * scale),
                        popped.y + band_b.sin() * (outer - 3.0 * scale),
                    ));
                    let band_c = band_b + 0.08;
                    b.line_to(Point::new(
                        popped.x + band_c.cos() * (outer - 3.0 * scale),
                        popped.y + band_c.sin() * (outer - 3.0 * scale),
                    ));
                    let band_d = band_a + 0.08;
                    b.line_to(Point::new(
                        popped.x + band_d.cos() * (inner + 3.0 * scale),
                        popped.y + band_d.sin() * (inner + 3.0 * scale),
                    ));
                    b.close();
                });
                frame.fill(
                    &glossy,
                    Color {
                        a: 0.26,
                        ..c.ring_white
                    },
                );
            } else {
                let mid_arc = (start + end) * 0.5;
                let arc_a = arc_stroke_path(popped, outer - 5.2 * scale, start + 0.035, mid_arc);
                frame.stroke(
                    &arc_a,
                    Stroke::default()
                        .with_color(Color {
                            a: 0.85,
                            ..preset.accent_a
                        })
                        .with_width(3.6 * scale),
                );
                let arc_b = arc_stroke_path(popped, outer - 5.2 * scale, mid_arc, end - 0.035);
                frame.stroke(
                    &arc_b,
                    Stroke::default()
                        .with_color(Color {
                            a: 0.85,
                            ..preset.accent_b
                        })
                        .with_width(3.6 * scale),
                );
            }

            // Double-ring wedge border
            frame.stroke(
                &wedge,
                Stroke::default()
                    .with_color(c.line)
                    .with_width(if selected { 3.0 } else { 2.0 }),
            );
            let inner_rim = wedge_path(popped, i, p_count, gap, inner + 2.4, outer - 2.4);
            frame.stroke(
                &inner_rim,
                Stroke::default()
                    .with_color(if selected {
                        c.ring_white
                    } else {
                        Color {
                            a: 0.30,
                            ..c.ring_white
                        }
                    })
                    .with_width(if selected { 1.8 } else { 1.0 }),
            );

            // Dual-tone color-gem swatch token (inner-mid bisector)
            let gem_r = (if selected { 13.5 } else { 11.8 }) * scale;
            let gem_dist = inner + (outer - inner) * 0.36;
            let gem_pt = Point::new(
                popped.x + mid.cos() * gem_dist,
                popped.y + mid.sin() * gem_dist,
            );
            frame.fill(
                &Path::circle(Point::new(gem_pt.x, gem_pt.y + 2.0 * scale), gem_r + 1.4 * scale),
                c.line_shadow,
            );
            // Full circle filled with accent_a, lower-right diagonal half filled with accent_b
            frame.fill(&Path::circle(gem_pt, gem_r), preset.accent_a);
            let half_b = half_circle_path(
                gem_pt,
                gem_r,
                -std::f32::consts::FRAC_PI_4,
                std::f32::consts::PI * 0.75,
            );
            frame.fill(&half_b, preset.accent_b);
            // Tiny glossy glint
            frame.fill(
                &Path::circle(
                    Point::new(gem_pt.x - gem_r * 0.34, gem_pt.y - gem_r * 0.34),
                    gem_r * 0.22,
                ),
                Color {
                    a: 0.55,
                    ..c.ring_white
                },
            );
            frame.stroke(
                &Path::circle(gem_pt, gem_r),
                Stroke::default().with_color(c.line).with_width(2.0 * scale),
            );
            frame.stroke(
                &Path::circle(gem_pt, gem_r - 1.5 * scale),
                Stroke::default()
                    .with_color(if selected {
                        c.ring_white
                    } else {
                        Color {
                            a: 0.80,
                            ..c.ring_white
                        }
                    })
                    .with_width(1.3 * scale),
            );

            // Short label (outer-mid bisector)
            let lbl_dist = inner + (outer - inner) * 0.72;
            let lbl_pt = Point::new(
                popped.x + mid.cos() * lbl_dist,
                popped.y + mid.sin() * lbl_dist,
            );
            if selected {
                draw_sticker_label(
                    frame,
                    preset.short_label.to_string(),
                    lbl_pt,
                    10.8 * scale,
                    BOLD_FONT,
                    c.ring_white,
                    c.line,
                );
            } else {
                draw_centered_text(
                    frame,
                    preset.short_label.to_string(),
                    lbl_pt,
                    9.8 * scale,
                    BOLD_FONT,
                    c.ink,
                );
            }

            // Diamond indicator near outer rim for the currently active OS theme
            if is_applied {
                let mk_dist = outer - 12.5 * scale;
                let mk_pt = Point::new(
                    popped.x + mid.cos() * mk_dist,
                    popped.y + mid.sin() * mk_dist,
                );
                let dm = diamond_path(mk_pt, 3.6 * scale);
                frame.fill(&dm, if selected { c.ring_white } else { preset.accent_a });
                frame.stroke(
                    &dm,
                    Stroke::default().with_color(c.line).with_width(1.2 * scale),
                );
            }
        }

        // Compass reticle needle
        let active_idx = self.selected.unwrap_or(0).min(p_count.saturating_sub(1));
        let active_preset = presets[active_idx];
        self.draw_needle(frame, center, scale, active_preset.accent_a);

        // Center double-ring enamel medallion hub (clickable Dark / Darker / Light switcher!)
        let hub_r = HUB_RADIUS * scale;
        frame.fill(
            &Path::circle(Point::new(center.x + 2.5, center.y + 5.5), hub_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(center, hub_r), c.surface);
        frame.stroke(
            &Path::circle(center, hub_r),
            Stroke::default().with_color(c.line).with_width(3.2),
        );
        frame.stroke(
            &Path::circle(center, hub_r - 3.6),
            Stroke::default()
                .with_color(if self.hub_hovered {
                    active_preset.accent_a
                } else {
                    c.ring_white
                })
                .with_width(2.1),
        );

        // Top of Hub: 3-dot palette swatch badge
        let sw_sz = Size::new(64.0 * scale, 24.0 * scale);
        let sw_pos = Point::new(center.x - sw_sz.width * 0.5, center.y - 48.0 * scale);
        let sw_rect = Path::rounded_rectangle(sw_pos, sw_sz, (12.0 * scale).into());
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(sw_pos.x, sw_pos.y + 2.0 * scale),
                sw_sz,
                (12.0 * scale).into(),
            ),
            c.line_shadow,
        );
        frame.fill(&sw_rect, c.chip_fill);
        frame.stroke(
            &sw_rect,
            Stroke::default().with_color(c.ring_white).with_width(1.4),
        );
        let swatch_cols = [active_preset.accent_a, active_preset.accent_b, active_preset.deep];
        for (si, col) in swatch_cols.iter().enumerate() {
            let sx = center.x + (si as f32 - 1.0) * (17.5 * scale);
            let sy = sw_pos.y + sw_sz.height * 0.5;
            frame.fill(&Path::circle(Point::new(sx, sy), 6.2 * scale), *col);
            frame.stroke(
                &Path::circle(Point::new(sx, sy), 6.2 * scale),
                Stroke::default().with_color(c.ring_white).with_width(1.2),
            );
        }

        // Hub Title + Tagline
        draw_centered_text(
            frame,
            active_preset.full_label.to_string(),
            Point::new(center.x, center.y - 4.0 * scale),
            13.6 * scale,
            BOLD_FONT,
            c.ink,
        );
        draw_centered_text(
            frame,
            active_preset.tagline.to_string(),
            Point::new(center.x, center.y + 14.0 * scale),
            9.4 * scale,
            MED_FONT,
            c.ink_sub,
        );

        // Bottom of Hub: Clickable Dark / Darker / Light Mode Pill
        let mp_sz = Size::new(86.0 * scale, 23.0 * scale);
        let mp_pos = Point::new(center.x - mp_sz.width * 0.5, center.y + 32.0 * scale);
        let mp_rect = Path::rounded_rectangle(mp_pos, mp_sz, (9.0 * scale).into());
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(mp_pos.x, mp_pos.y + 2.0 * scale),
                mp_sz,
                (9.0 * scale).into(),
            ),
            c.line_shadow,
        );
        frame.fill(
            &mp_rect,
            if self.hub_hovered {
                active_preset.accent_a
            } else {
                c.chip_fill
            },
        );
        frame.stroke(
            &mp_rect,
            Stroke::default().with_color(c.ring_white).with_width(1.4),
        );

        let (mode_icon, mode_lbl) = match self.theme_mode.as_str() {
            "light" => ("\u{e518}", "LIGHT"),
            "darker" => ("\u{eb37}", "DARKER"),
            _ => ("\u{e51c}", "DARK"),
        };
        let mode_fg = if self.hub_hovered {
            c.on_accent
        } else {
            self.chip_ink
        };
        draw_centered_text(
            frame,
            mode_icon.to_string(),
            Point::new(center.x - 24.0 * scale, mp_pos.y + mp_sz.height * 0.5),
            12.5 * scale,
            MS_FONT,
            if self.hub_hovered { c.on_accent } else { active_preset.accent_a },
        );
        draw_centered_text(
            frame,
            mode_lbl.to_string(),
            Point::new(center.x + 8.0 * scale, mp_pos.y + mp_sz.height * 0.5),
            9.6 * scale,
            BOLD_FONT,
            mode_fg,
        );
    }

    fn draw_needle(&self, frame: &mut Frame, center: Point, scale: f32, active_accent: Color) {
        let c = self.c;
        let hub_r = HUB_RADIUS * scale;
        let na = self.needle_angle;
        let perp = na + FRAC_PI_2;
        let tip = Point::new(
            center.x + na.cos() * (hub_r + 14.0 * scale),
            center.y + na.sin() * (hub_r + 14.0 * scale),
        );
        let base_l = Point::new(
            center.x + na.cos() * (hub_r - 2.0 * scale) + perp.cos() * 9.5 * scale,
            center.y + na.sin() * (hub_r - 2.0 * scale) + perp.sin() * 9.5 * scale,
        );
        let base_r = Point::new(
            center.x + na.cos() * (hub_r - 2.0 * scale) - perp.cos() * 9.5 * scale,
            center.y + na.sin() * (hub_r - 2.0 * scale) - perp.sin() * 9.5 * scale,
        );
        let needle = Path::new(|b| {
            b.move_to(tip);
            b.line_to(base_l);
            b.line_to(base_r);
            b.close();
        });
        frame.fill(&needle, active_accent);
        frame.stroke(
            &needle,
            Stroke::default().with_color(c.line).with_width(2.0),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sector_from_cursor_maps_clockwise_from_top() {
        let c = WHEEL_SIZE * 0.5;
        let r = (WEDGE_INNER + WEDGE_OUTER) * 0.5;
        assert_eq!(RadialWheelState::sector_from_cursor(Point::new(c, c)), None);
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c + 400.0, c)),
            None
        );
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c + 8.0, c - r)),
            Some(0)
        );
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c + r, c + 8.0)),
            Some(2)
        );
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c - 8.0, c + r)),
            Some(4)
        );
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c - r, c - 8.0)),
            Some(6)
        );
    }

    #[test]
    fn themes_mode_maps_12_sectors_and_hub_hit() {
        let c = WHEEL_SIZE * 0.5;
        let r = (WEDGE_INNER + WEDGE_OUTER) * 0.5;
        assert_eq!(
            RadialWheelState::hit_from_cursor(Point::new(c, c), THEMES_SECTORS),
            WheelHit::Hub
        );
        assert_eq!(
            RadialWheelState::hit_from_cursor(Point::new(c + 400.0, c), THEMES_SECTORS),
            WheelHit::None
        );
        assert_eq!(
            RadialWheelState::hit_from_cursor(Point::new(c + 8.0, c - r), THEMES_SECTORS),
            WheelHit::Sector(0)
        );
        assert_eq!(
            RadialWheelState::hit_from_cursor(Point::new(c + r, c + 8.0), THEMES_SECTORS),
            WheelHit::Sector(3)
        );
        assert_eq!(
            RadialWheelState::hit_from_cursor(Point::new(c - 8.0, c + r), THEMES_SECTORS),
            WheelHit::Sector(6)
        );
        assert_eq!(
            RadialWheelState::hit_from_cursor(Point::new(c - r, c - 8.0), THEMES_SECTORS),
            WheelHit::Sector(9)
        );
    }

    #[test]
    fn wheel_spring_opens_cycles_and_closes() {
        let mut st = RadialWheelState::new();
        let t0 = Instant::now();
        st.start_open();
        st.notify_surface_ready(t0);
        assert!(!st.is_closing());
        assert_eq!(st.selected_action(), Some(WheelAction::Snip));

        st.step_sel(-1);
        assert_eq!(st.selected, Some(7));
        assert_eq!(st.selected_action(), Some(WheelAction::Lock));
        st.step_sel(2);
        assert_eq!(st.selected, Some(1));

        // Flip to Themes mode and verify 12-sector wrap & pre-selection
        st.set_mode(WheelMode::Themes, "sakura");
        assert_eq!(st.mode, WheelMode::Themes);
        assert_eq!(st.selected_theme().map(|p| p.id), Some("sakura"));
        st.step_sel(3);
        assert_eq!(st.selected_theme().map(|p| p.id), Some("titanium"));

        // Flip to Page 2 Atelier themes (6 presets)
        st.toggle_theme_page("nord");
        assert_eq!(st.theme_page, 1);
        assert_eq!(st.sector_count(), 6);
        assert_eq!(st.selected_theme().map(|p| p.id), Some("nord"));
        st.step_sel(1);
        assert_eq!(st.selected_theme().map(|p| p.id), Some("espresso"));

        // Flip to Scenes mode (4 wide quadrants, zero app launching)
        st.set_mode(WheelMode::Scenes, "nord");
        assert_eq!(st.mode, WheelMode::Scenes);
        assert_eq!(st.sector_count(), 4);
        assert_eq!(st.selected_scene().map(|s| s.id), Some("coding"));
        st.step_sel(2);
        assert_eq!(st.selected_scene().map(|s| s.id), Some("gaming-overlord"));

        for i in 1..=60 {
            let _ = st.step_anim(t0 + Duration::from_millis(i * 16));
        }
        assert!(st.open_spring.pos > 0.95);

        st.start_close();
        assert!(st.is_closing());
        let mut closed = false;
        for i in 61..=140 {
            if st.step_anim(t0 + Duration::from_millis(i * 16)) {
                closed = true;
                break;
            }
        }
        assert!(closed);
    }
}
