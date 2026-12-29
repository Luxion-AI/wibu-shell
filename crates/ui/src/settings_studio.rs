//! Wibu Settings Studio — Visual Dark-Enamel SekaiPop Config Editor (`wibu-ctl ui settings`).
//! Edits `~/.config/wibu-shell/config.toml` directly via `wibud` with instant hot-reload
//! and 1-click dotfiles capture (`wibu-setup capture`).

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_keycap, sekai_pill_btn, sekai_plate, sekai_segment_switch, sticker_text,
};
use iced::widget::{
    Space, button, column, container, float, mouse_area, row, scrollable, stack, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Vector};
use std::time::{Duration, Instant};
use wibu_proto::{NiriOutputInfo, ShellConfig, SmartModeSnapshot, ThemePalette};

const OPEN_SECS: f32 = 0.28;
const CLOSE_SECS: f32 = 0.20;
const CARD_W: f32 = 590.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Display,
    Modes,
    Alerts,
    System,
}

#[derive(Debug, Clone)]
pub enum SettingsMsg {
    Noop,
    Close,
    SetTab(SettingsTab),
    SetSearch(String),
    SetDepth(String),
    SetOsdMs(u64),
    ToggleAutoBar,
    ToggleBarAutoHide,
    ToggleAutoDock,
    SetDockPosition(String),
    SetBarStyle(String),
    SetThemeMode(String),
    SetTransitionStyle(String),
    PreviewTransition,
    SetWindowShader(String),
    SyncBootTheme,
    ToggleUiSfx,
    TestUiSfx,
    ToggleIdleDim,
    ToggleAutoNightLight,
    ToggleReducedMotion,
    SetLockStyle(String),
    ToggleBarUpdates,
    ToggleBarKbLayout,
    ToggleUpdatesAur,
    ToggleClock24h,
    ToggleClockSec,
    ToggleClipAutoPaste,
    ToggleAutoCinema,
    ToggleAutoGame,
    TogglePowerLock,
    ToggleGameHudAuto,
    SetHudPreset(String),
    EnterHudMoveMode,
    ManualCinemaToggle,
    ManualGameToggle,
    ManualHudToggle,
    ToggleDesktopWidgets,
    ToggleDesktopAutoSuspend,
    OpenDesktopEdit,
    ToggleRgbSync,
    SetBatLowPct(u8),
    SetThermalWarnC(u8),
    ToggleBtToast,
    OpenDisplayStudio,
    RefreshOutputs,
    OpenWallpaperStudio,
    OpenEqPad,
    OpenSysMonitor,
    OpenColorPicker,
    OpenWelcomeTour,
    SelfUpdateWibu,
    CaptureDotfiles,
    ExportLookPack,
    ImportLookPack,
    ReloadNiri,
    RestartAudio,
}

pub struct SettingsStudioState {
    pub tab: SettingsTab,
    pub search: String,
    pub config: ShellConfig,
    pub outputs: Vec<NiriOutputInfo>,
    pub status_msg: Option<(String, Instant)>,
    pub boot_synced_tag: String,
    pub boot_sync_busy: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for SettingsStudioState {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsStudioState {
    pub fn new() -> Self {
        Self {
            tab: SettingsTab::Appearance,
            search: String::new(),
            config: ShellConfig::default(),
            outputs: Vec::new(),
            status_msg: None,
            boot_synced_tag: read_boot_synced_tag(),
            boot_sync_busy: false,
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn set_outputs(&mut self, outputs: Vec<NiriOutputInfo>) {
        self.outputs = outputs;
    }

    pub fn start_open(&mut self) {
        self.boot_synced_tag = read_boot_synced_tag();
        self.close_started = None;
        self.open_started = Some(Instant::now());
        self.progress = 0.0;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.open_started.is_some() && self.close_started.is_none() && self.progress == 0.0 {
            self.open_started = Some(now);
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
                return true;
            }
        }
        false
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_msg = Some((msg.into(), Instant::now()));
    }

    pub fn view<'a>(
        &'a self,
        palette: &ThemePalette,
        modes: &SmartModeSnapshot,
    ) -> Element<'a, SettingsMsg> {
        let c = SekaiPalette::from_theme(palette);
        let prog = self.progress.clamp(0.0, 1.06);
        let dim_a = 0.14 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 40.0;

        let close_btn = container(sekai_pill_btn(
            text("\u{e5cd}")
                .font(MS_FONT)
                .size(16.0)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            11.0,
            [4, 4],
            c,
            SettingsMsg::Close,
        ))
        .width(34.0);

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                        text("WIBU SETTINGS STUDIO")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        "Live Config",
                        22.0,
                        164.0,
                        32.0,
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
            72.0,
            c.accent_mint,
            c.accent_cyan,
            16.0,
            c,
        );

        let tabs = sekai_segment_switch(
            vec![
                (
                    "UI",
                    self.tab == SettingsTab::Appearance,
                    SettingsMsg::SetTab(SettingsTab::Appearance),
                ),
                (
                    "Display",
                    self.tab == SettingsTab::Display,
                    SettingsMsg::SetTab(SettingsTab::Display),
                ),
                (
                    "Modes",
                    self.tab == SettingsTab::Modes,
                    SettingsMsg::SetTab(SettingsTab::Modes),
                ),
                (
                    "Alerts",
                    self.tab == SettingsTab::Alerts,
                    SettingsMsg::SetTab(SettingsTab::Alerts),
                ),
                (
                    "System",
                    self.tab == SettingsTab::System,
                    SettingsMsg::SetTab(SettingsTab::System),
                ),
            ],
            c,
        );

        let body: Element<'a, SettingsMsg> = match self.tab {
            SettingsTab::Appearance => {
                let clear_btn: Element<'a, SettingsMsg> = if self.search.is_empty() {
                    Space::new().width(0.0).into()
                } else {
                    compact_choice_btn("Clear", false, c, SettingsMsg::SetSearch(String::new()))
                };
                let search_bar = container(
                    row![
                        text("\u{e8b6}")
                            .font(MS_FONT)
                            .size(15.0)
                            .color(c.ink_sub),
                        text_input("Filter settings (e.g. dock, clock, shader, sfx)…", &self.search)
                            .on_input(SettingsMsg::SetSearch)
                            .size(10.8)
                            .padding([4, 6])
                            .width(Length::Fill)
                            .style(move |_, _| text_input::Style {
                                background: Background::Color(Color::TRANSPARENT),
                                border: Border::default(),
                                icon: c.ink_sub,
                                placeholder: Color { a: 0.55, ..c.ink_sub },
                                value: c.ink,
                                selection: Color { a: 0.35, ..c.accent_cyan },
                            }),
                        clear_btn,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([3, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: c.surface_divider,
                        width: 1.1,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                });
                column![
                    search_bar,
                    scrollable(self.view_appearance(c))
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::hidden(),
                        ))
                        .height(Length::Fixed(484.0))
                        .width(Length::Fill),
                ]
                .spacing(6)
                .into()
            }
            SettingsTab::Display => self.view_display(c),
            SettingsTab::Modes => self.view_modes(c, modes),
            SettingsTab::Alerts => self.view_alerts(c),
            SettingsTab::System => self.view_system(c),
        };

        let active_status = self
            .status_msg
            .as_ref()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(4))
            .map(|(s, _)| s.as_str());
        let (hint, status_col) = match active_status {
            Some(s) => {
                let low = s.to_ascii_lowercase();
                let col = if low.contains("fail")
                    || low.contains("err")
                    || low.contains("gagal")
                    || low.contains("batal")
                {
                    c.coral
                } else if low.contains("syncing")
                    || low.contains("warn")
                    || low.contains("asking")
                    || low.contains("meminta")
                {
                    c.yellow
                } else {
                    c.green
                };
                (s, col)
            }
            None => ("Auto-saved to ~/.config/wibu-shell/config.toml", c.accent_cyan),
        };

        let footer = row![
            sekai_diamond(6.0, status_col, Color::TRANSPARENT),
            text(hint).font(MED_FONT).size(10.2).color(c.ink_sub),
            Space::new().width(Length::Fill),
            sekai_keycap("Esc", c),
            text("Close").font(MED_FONT).size(9.5).color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let card = sekai_card(
            column![header, tabs, body, footer].spacing(10).into(),
            CARD_W,
            14,
            c,
        );

        let dismiss_bg = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color {
                        a: dim_a.max(0.48),
                        ..c.line
                    })),
                    ..Default::default()
                }
            }),
        )
        .on_press(SettingsMsg::Close)
        .on_right_press(SettingsMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(SettingsMsg::Noop))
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

    fn view_appearance<'a>(&'a self, c: SekaiPalette) -> Element<'a, SettingsMsg> {
        let cfg = &self.config;
        let q = self.search.trim().to_ascii_lowercase();
        let matches = |title: &str, sub: &str| {
            q.is_empty()
                || title.to_ascii_lowercase().contains(&q)
                || sub.to_ascii_lowercase().contains(&q)
        };
        let cur_boot_tag = format!("{}:{}", cfg.theme_preset, cfg.theme_mode);
        let boot_in_sync = !self.boot_synced_tag.is_empty() && self.boot_synced_tag == cur_boot_tag;

        let mut theme_rows: Vec<Element<'a, SettingsMsg>> = Vec::new();
        let mut bar_rows: Vec<Element<'a, SettingsMsg>> = Vec::new();
        let mut feel_rows: Vec<Element<'a, SettingsMsg>> = Vec::new();

        if matches("Theme Brightness Mode", "Dark (Enamel), Darker (AMOLED), or Light (SekaiPop)") {
            theme_rows.push(setting_row(
                "Theme Brightness Mode",
                "Dark (Enamel), Darker (AMOLED), or Light (SekaiPop)",
                row![
                    choice_btn("Dark", cfg.theme_mode == "dark", c, SettingsMsg::SetThemeMode("dark".into())),
                    choice_btn("Darker", cfg.theme_mode == "darker", c, SettingsMsg::SetThemeMode("darker".into())),
                    choice_btn("Light", cfg.theme_mode == "light", c, SettingsMsg::SetThemeMode("light".into())),
                ]
                .spacing(5)
                .into(),
                c,
            ));
        }
        let boot_sub = if boot_in_sync {
            "Bootloader & Plymouth colors match your desktop theme"
        } else {
            "Desktop theme changed — click Sync Boot to update initramfs"
        };
        if matches("Sync Theme to Boot", boot_sub) {
            theme_rows.push(setting_row(
                "Sync Theme to Boot",
                boot_sub,
                row![
                    sekai_chip_pill(
                        text(if self.boot_sync_busy {
                            "SYNCING…"
                        } else if boot_in_sync {
                            "SYNCED"
                        } else {
                            "OUT OF SYNC"
                        })
                        .font(BOLD_FONT)
                        .size(8.8)
                        .color(c.on_accent)
                        .into(),
                        Background::Color(if boot_in_sync && !self.boot_sync_busy {
                            c.green
                        } else {
                            c.yellow
                        }),
                        8.0,
                        [3, 8],
                        c,
                    ),
                    compact_choice_btn(
                        "Sync Boot",
                        !boot_in_sync && !self.boot_sync_busy,
                        c,
                        SettingsMsg::SyncBootTheme,
                    ),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
                .into(),
                c,
            ));
        }
        if matches("Lock Screen Style", "Classic Gacha Card or 3-panel Calendar Poster") {
            theme_rows.push(setting_row(
                "Lock Screen Style",
                "Classic Gacha Card or 3-panel Calendar Poster",
                row![
                    choice_btn("Gacha", cfg.lock_style == "gacha", c, SettingsMsg::SetLockStyle("gacha".into())),
                    choice_btn("Calendar Poster", cfg.lock_style == "poster", c, SettingsMsg::SetLockStyle("poster".into())),
                ]
                .spacing(5)
                .into(),
                c,
            ));
        }
        if matches("Window Shader (Niri)", "144Hz GLSL effect when opening or closing windows") {
            theme_rows.push(setting_row(
                "Window Shader (Niri)",
                "144Hz GLSL effect when opening or closing windows",
                row![
                    compact_choice_btn("Enamel", cfg.window_shader == "enamel", c, SettingsMsg::SetWindowShader("enamel".into())),
                    compact_choice_btn("CRT", cfg.window_shader == "crt", c, SettingsMsg::SetWindowShader("crt".into())),
                    compact_choice_btn("Sticker", cfg.window_shader == "sticker", c, SettingsMsg::SetWindowShader("sticker".into())),
                    compact_choice_btn("Minimal", cfg.window_shader == "minimal", c, SettingsMsg::SetWindowShader("minimal".into())),
                ]
                .spacing(3)
                .into(),
                c,
            ));
        }
        if matches("Theme & Wallpaper Wipe", "144Hz screen transition when switching themes or wallpapers") {
            theme_rows.push(setting_row(
                "Theme & Wallpaper Wipe",
                "144Hz screen transition when switching themes or wallpapers",
                row![
                    compact_choice_btn("Iris", cfg.transition_style == "iris", c, SettingsMsg::SetTransitionStyle("iris".into())),
                    compact_choice_btn("Star", cfg.transition_style == "star", c, SettingsMsg::SetTransitionStyle("star".into())),
                    compact_choice_btn("Ring", cfg.transition_style == "ring", c, SettingsMsg::SetTransitionStyle("ring".into())),
                    compact_choice_btn("Blocks", cfg.transition_style == "blocks", c, SettingsMsg::SetTransitionStyle("blocks".into())),
                    compact_choice_btn("Off", cfg.transition_style == "none", c, SettingsMsg::SetTransitionStyle("none".into())),
                    compact_choice_btn("Test", true, c, SettingsMsg::PreviewTransition),
                ]
                .spacing(3)
                .into(),
                c,
            ));
        }
        if matches("Reduced Motion", "Instant open/close transitions with zero overshoot or wipe pulses") {
            theme_rows.push(toggle_row(
                "Reduced Motion",
                "Instant open/close transitions with zero overshoot or wipe pulses",
                cfg.reduced_motion,
                c,
                SettingsMsg::ToggleReducedMotion,
            ));
        }
        if matches("2.5D Phone Depth", "Chassis tilt style for ROG Phone 9 & Control Hub") {
            theme_rows.push(setting_row(
                "2.5D Phone Depth",
                "Chassis tilt style for ROG Phone 9 & Control Hub",
                row![
                    choice_btn("2.5D", cfg.depth_effect == "2.5d", c, SettingsMsg::SetDepth("2.5d".into())),
                    choice_btn("Minimal", cfg.depth_effect == "minimal", c, SettingsMsg::SetDepth("minimal".into())),
                    choice_btn("Flat", cfg.depth_effect == "flat", c, SettingsMsg::SetDepth("flat".into())),
                ]
                .spacing(5)
                .into(),
                c,
            ));
        }

        if matches("Show Top Bar at Login", "Open the Top Bar automatically when you sign in") {
            bar_rows.push(toggle_row(
                "Show Top Bar at Login",
                "Open the Top Bar automatically when you sign in",
                cfg.auto_show_bar,
                c,
                SettingsMsg::ToggleAutoBar,
            ));
        }
        if matches("Auto-Hide Top Bar", "Hide over desktop & fullscreen games (hover top edge to reveal)") {
            bar_rows.push(toggle_row(
                "Auto-Hide Top Bar",
                "Hide over desktop & fullscreen games (hover top edge to reveal)",
                cfg.bar_auto_hide,
                c,
                SettingsMsg::ToggleBarAutoHide,
            ));
        }
        if matches("Top Bar Style", "Switch between Float, Capsule, Straight, or Glass") {
            bar_rows.push(setting_row(
                "Top Bar Style",
                "Switch between Float, Capsule, Straight, or Glass",
                row![
                    choice_btn("Float", cfg.bar_style == "float", c, SettingsMsg::SetBarStyle("float".into())),
                    choice_btn("Capsule", cfg.bar_style == "capsule", c, SettingsMsg::SetBarStyle("capsule".into())),
                    choice_btn("Straight", cfg.bar_style == "straight", c, SettingsMsg::SetBarStyle("straight".into())),
                    choice_btn("Glass", cfg.bar_style == "transparent", c, SettingsMsg::SetBarStyle("transparent".into())),
                ]
                .spacing(4)
                .into(),
                c,
            ));
        }
        if matches("Show Dock at Login", "Enable the auto-hide launcher dock along the screen edge") {
            bar_rows.push(toggle_row(
                "Show Dock at Login",
                "Enable the auto-hide launcher dock along the screen edge",
                cfg.auto_show_dock,
                c,
                SettingsMsg::ToggleAutoDock,
            ));
        }
        if matches("Dock Position", "Pin the dock to the Left, Right, or Bottom edge") {
            bar_rows.push(setting_row(
                "Dock Position",
                "Pin the dock to the Left, Right, or Bottom edge",
                row![
                    choice_btn("Left", cfg.dock_position == "left", c, SettingsMsg::SetDockPosition("left".into())),
                    choice_btn("Right", cfg.dock_position == "right", c, SettingsMsg::SetDockPosition("right".into())),
                    choice_btn("Bottom", cfg.dock_position == "bottom", c, SettingsMsg::SetDockPosition("bottom".into())),
                ]
                .spacing(5)
                .into(),
                c,
            ));
        }
        if matches("Updates & Keyboard Badges", "Show Arch/AUR update count and active keyboard layout") {
            bar_rows.push(setting_row(
                "Updates & Keyboard Badges",
                "Show Arch/AUR update count and active keyboard layout",
                row![
                    choice_btn(if cfg.bar_show_updates { "UPD ON" } else { "UPD OFF" }, cfg.bar_show_updates, c, SettingsMsg::ToggleBarUpdates),
                    choice_btn(if cfg.updates_check_aur { "AUR" } else { "NO AUR" }, cfg.updates_check_aur, c, SettingsMsg::ToggleUpdatesAur),
                    choice_btn(if cfg.bar_show_kb_layout { "KB ON" } else { "KB AUTO" }, cfg.bar_show_kb_layout, c, SettingsMsg::ToggleBarKbLayout),
                ]
                .spacing(4)
                .into(),
                c,
            ));
        }
        if matches("Clock Format", "Choose 24-hour or 12-hour time and toggle seconds") {
            bar_rows.push(setting_row(
                "Clock Format",
                "Choose 24-hour or 12-hour time and toggle seconds",
                row![
                    choice_btn("24H", cfg.clock_24h, c, SettingsMsg::ToggleClock24h),
                    choice_btn("12H", !cfg.clock_24h, c, SettingsMsg::ToggleClock24h),
                    choice_btn(if cfg.clock_seconds { "Sec ON" } else { "Sec OFF" }, cfg.clock_seconds, c, SettingsMsg::ToggleClockSec),
                ]
                .spacing(5)
                .into(),
                c,
            ));
        }

        if matches("Tactile Enamel SFX", "Soft click sounds for themes, wallpapers, captures & charger") {
            feel_rows.push(setting_row(
                "Tactile Enamel SFX",
                "Soft click sounds for themes, wallpapers, captures & charger",
                row![
                    compact_choice_btn(
                        if cfg.ui_sfx_enabled { "ON" } else { "OFF" },
                        cfg.ui_sfx_enabled,
                        c,
                        SettingsMsg::ToggleUiSfx,
                    ),
                    compact_choice_btn("Test", false, c, SettingsMsg::TestUiSfx),
                ]
                .spacing(4)
                .into(),
                c,
            ));
        }
        if matches("Idle Auto-Dim (3 min)", "Dim both displays when idle (skipped in Cinema & Game Mode)") {
            feel_rows.push(toggle_row(
                "Idle Auto-Dim (3 min)",
                "Dim both displays when idle (skipped in Cinema & Game Mode)",
                cfg.idle_dim_enabled,
                c,
                SettingsMsg::ToggleIdleDim,
            ));
        }
        if matches("Auto Night Light (19:00–06:00)", "Warm screens to 4000K automatically at night via gamma LUT") {
            feel_rows.push(toggle_row(
                "Auto Night Light (19:00–06:00)",
                "Warm screens to 4000K automatically at night via gamma LUT",
                cfg.auto_night_light,
                c,
                SettingsMsg::ToggleAutoNightLight,
            ));
        }
        if matches("OSD Duration", "How long volume & brightness popups stay visible") {
            feel_rows.push(setting_row(
                "OSD Duration",
                "How long volume & brightness popups stay visible",
                row![
                    choice_btn("1.0s", cfg.osd_timeout_ms == 1000, c, SettingsMsg::SetOsdMs(1000)),
                    choice_btn("1.6s", cfg.osd_timeout_ms == 1600, c, SettingsMsg::SetOsdMs(1600)),
                    choice_btn("2.5s", cfg.osd_timeout_ms == 2500, c, SettingsMsg::SetOsdMs(2500)),
                ]
                .spacing(5)
                .into(),
                c,
            ));
        }
        if matches("Clipboard Auto-Paste", "Paste immediately (Ctrl+V) when picking an item in Mod+V") {
            feel_rows.push(toggle_row(
                "Clipboard Auto-Paste",
                "Paste immediately (Ctrl+V) when picking an item in Mod+V",
                cfg.clip_auto_paste,
                c,
                SettingsMsg::ToggleClipAutoPaste,
            ));
        }

        let has_match = !theme_rows.is_empty() || !bar_rows.is_empty() || !feel_rows.is_empty();
        let mut list = column![].spacing(5);
        if !theme_rows.is_empty() {
            list = list.push(section_hdr("Theme & Motion", c));
            for r in theme_rows {
                list = list.push(r);
            }
        }
        if !bar_rows.is_empty() {
            list = list.push(section_hdr("Top Bar & Dock", c));
            for r in bar_rows {
                list = list.push(r);
            }
        }
        if !feel_rows.is_empty() {
            list = list.push(section_hdr("Behavior & Feedback", c));
            for r in feel_rows {
                list = list.push(r);
            }
        }
        if !has_match {
            list = list.push(
                container(
                    text(format!("No settings match \"{q}\""))
                        .font(MED_FONT)
                        .size(11.0)
                        .color(c.ink_sub),
                )
                .width(Length::Fill)
                .padding([28, 12])
                .center_x(Length::Fill),
            );
        }
        list.into()
    }

    fn view_modes<'a>(
        &'a self,
        c: SekaiPalette,
        modes: &SmartModeSnapshot,
    ) -> Element<'a, SettingsMsg> {
        let cfg = &self.config;
        let status_card = container(
            row![
                sekai_diamond(
                    8.0,
                    if modes.game_active {
                        c.coral
                    } else if modes.cinema_active {
                        c.yellow
                    } else {
                        c.accent_mint
                    },
                    Color::TRANSPARENT,
                ),
                column![
                    text(if modes.game_active {
                        "GAME MODE ACTIVE"
                    } else if modes.cinema_active {
                        "CINEMA MODE ACTIVE"
                    } else {
                        "NORMAL MODE (STANDBY)"
                    })
                    .font(BOLD_FONT)
                    .size(11.5)
                    .color(c.ink),
                    text(if modes.detected_app.is_empty() {
                        "Watching Niri for fullscreen video or games".to_string()
                    } else {
                        format!("Detected: {}", modes.detected_app)
                    })
                    .font(MED_FONT)
                    .size(10.0)
                    .color(c.ink_sub),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface_tile)),
            border: Border {
                color: c.accent_mint,
                width: 1.3,
                radius: 12.0.into(),
            },
            ..Default::default()
        });

        let auto_cin = toggle_row(
            "Auto Cinema Mode",
            "Turn on Caffeine + DND during fullscreen video playback",
            cfg.auto_cinema,
            c,
            SettingsMsg::ToggleAutoCinema,
        );
        let auto_gam = toggle_row(
            "Auto Game Mode",
            "Enable DND & Game HUD on launch (keeps your power, fan & watt limits)",
            cfg.auto_game,
            c,
            SettingsMsg::ToggleAutoGame,
        );
        let power_lock_row = toggle_row(
            "Manual Power Lock",
            "Keep Scenes & automations from changing power, fan, or PL1/PL2 limits",
            cfg.power_lock,
            c,
            SettingsMsg::TogglePowerLock,
        );
        let hud_auto = toggle_row(
            "Show Mini HUD in Games",
            "Click-through CPU/GPU/Watt capsule while gaming",
            cfg.game_hud_on_game,
            c,
            SettingsMsg::ToggleGameHudAuto,
        );
        let p_tl = crate::game_hud::hud_preset_pos("tl").unwrap_or((16, 66));
        let p_tc = crate::game_hud::hud_preset_pos("tc").unwrap_or((702, 66));
        let p_tr = crate::game_hud::hud_preset_pos("tr").unwrap_or((1388, 66));
        let p_bl = crate::game_hud::hud_preset_pos("bl").unwrap_or((16, 1020));
        let p_br = crate::game_hud::hud_preset_pos("br").unwrap_or((1388, 1020));
        let hud_pos_row = setting_row(
            "Game HUD Position",
            "Pick a corner preset or click Move to drag freely",
            row![
                choice_btn("TL", cfg.hud_x == p_tl.0 && cfg.hud_y == p_tl.1, c, SettingsMsg::SetHudPreset("tl".into())),
                choice_btn("TC", cfg.hud_x == p_tc.0 && cfg.hud_y == p_tc.1, c, SettingsMsg::SetHudPreset("tc".into())),
                choice_btn("TR", cfg.hud_x == p_tr.0 && cfg.hud_y == p_tr.1, c, SettingsMsg::SetHudPreset("tr".into())),
                choice_btn("BL", cfg.hud_x == p_bl.0 && cfg.hud_y == p_bl.1, c, SettingsMsg::SetHudPreset("bl".into())),
                choice_btn("BR", cfg.hud_x < 0 || (cfg.hud_x == p_br.0 && cfg.hud_y == p_br.1), c, SettingsMsg::SetHudPreset("br".into())),
                choice_btn("Move", false, c, SettingsMsg::EnterHudMoveMode),
            ]
            .spacing(4)
            .into(),
            c,
        );

        let manual_row = setting_row(
            "Manual Mode Override",
            "Toggle Cinema, Game, or Mini HUD right now",
            row![
                choice_btn("Cinema", modes.cinema_active, c, SettingsMsg::ManualCinemaToggle),
                choice_btn("Game", modes.game_active, c, SettingsMsg::ManualGameToggle),
                choice_btn("HUD", modes.hud_visible, c, SettingsMsg::ManualHudToggle),
            ]
            .spacing(5)
            .into(),
            c,
        );

        let desktop_row = setting_row(
            "Desktop Widgets",
            "Keycap clock, To-Do, Notes, Profile, Lyrics & audio visualizer",
            row![
                choice_btn(
                    if cfg.desktop_widgets_enabled { "ON" } else { "OFF" },
                    cfg.desktop_widgets_enabled,
                    c,
                    SettingsMsg::ToggleDesktopWidgets,
                ),
                choice_btn(
                    if cfg.desktop_auto_suspend {
                        "Auto-Hide"
                    } else {
                        "Always On"
                    },
                    cfg.desktop_auto_suspend,
                    c,
                    SettingsMsg::ToggleDesktopAutoSuspend,
                ),
                choice_btn("Edit", true, c, SettingsMsg::OpenDesktopEdit),
            ]
            .spacing(5)
            .into(),
            c,
        );

        column![status_card, auto_cin, auto_gam, power_lock_row, hud_auto, hud_pos_row, manual_row, desktop_row]
            .spacing(7)
            .into()
    }

    fn view_alerts<'a>(&'a self, c: SekaiPalette) -> Element<'a, SettingsMsg> {
        let cfg = &self.config;
        let wall_row = setting_row(
            "Wallpaper & Matugen Studio",
            "Pick wallpapers, color scheme & contrast visually",
            choice_btn("Open Studio", true, c, SettingsMsg::OpenWallpaperStudio),
            c,
        );
        let rgb_row = toggle_row(
            "Wallpaper-Synced Keyboard RGB",
            "Match your TUXEDO keyboard backlight to the active wallpaper",
            cfg.rgb_sync_wallpaper,
            c,
            SettingsMsg::ToggleRgbSync,
        );
        let bat_row = setting_row(
            "Low Battery Alert",
            "Show a reminder toast while discharging below this level",
            row![
                choice_btn("15%", cfg.battery_low_pct == 15, c, SettingsMsg::SetBatLowPct(15)),
                choice_btn("20%", cfg.battery_low_pct == 20, c, SettingsMsg::SetBatLowPct(20)),
                choice_btn("25%", cfg.battery_low_pct == 25, c, SettingsMsg::SetBatLowPct(25)),
            ]
            .spacing(5)
            .into(),
            c,
        );
        let therm_row = setting_row(
            "CPU Temperature Alert",
            "Notify if CPU temperature stays high",
            row![
                choice_btn("85°C", cfg.thermal_warn_c == 85, c, SettingsMsg::SetThermalWarnC(85)),
                choice_btn("90°C", cfg.thermal_warn_c == 90, c, SettingsMsg::SetThermalWarnC(90)),
                choice_btn("92°C", cfg.thermal_warn_c == 92, c, SettingsMsg::SetThermalWarnC(92)),
            ]
            .spacing(5)
            .into(),
            c,
        );
        let bt_row = toggle_row(
            "Bluetooth Connect Toast",
            "Show headset name & battery percentage when paired audio connects",
            cfg.bt_connect_toast,
            c,
            SettingsMsg::ToggleBtToast,
        );

        column![wall_row, rgb_row, bat_row, therm_row, bt_row]
            .spacing(7)
            .into()
    }

    fn view_system<'a>(&'a self, c: SekaiPalette) -> Element<'a, SettingsMsg> {
        let self_upd = setting_row(
            "Update Wibu-Shell",
            "Pull latest commits from GitHub, rebuild & restart services",
            choice_btn("Update & Rebuild", true, c, SettingsMsg::SelfUpdateWibu),
            c,
        );
        let eq_pad = setting_row(
            "Wibu Pad & Quick Tools",
            "Wibu Pad (Mod+Alt+Q), Task Monitor (Mod+Shift+Esc), Picker (Mod+Alt+P)",
            row![
                choice_btn("Wibu Pad", true, c, SettingsMsg::OpenEqPad),
                choice_btn("Monitor", false, c, SettingsMsg::OpenSysMonitor),
                choice_btn("Picker", false, c, SettingsMsg::OpenColorPicker),
                choice_btn("Tour", false, c, SettingsMsg::OpenWelcomeTour),
            ]
            .spacing(5)
            .into(),
            c,
        );
        let lookpack = setting_row(
            "Look Packs (Theme + Wallpaper)",
            "Export or import shareable packs in ~/Pictures/Wibu-LookPack-*",
            row![
                choice_btn("Export Pack", true, c, SettingsMsg::ExportLookPack),
                choice_btn("Import Latest", false, c, SettingsMsg::ImportLookPack),
            ]
            .spacing(5)
            .into(),
            c,
        );
        let cap = setting_row(
            "Backup Dotfiles to Repo",
            "Run `wibu-setup capture` to save your latest configs",
            choice_btn("Capture", true, c, SettingsMsg::CaptureDotfiles),
            c,
        );
        let niri = setting_row(
            "Reload Niri Config",
            "Apply changes in ~/.config/niri without signing out",
            choice_btn("Reload", false, c, SettingsMsg::ReloadNiri),
            c,
        );
        let aud = setting_row(
            "Restart Audio Stack",
            "Reload PipeWire & WirePlumber if audio gets stuck",
            choice_btn("Restart", false, c, SettingsMsg::RestartAudio),
            c,
        );
        column![self_upd, eq_pad, lookpack, cap, niri, aud].spacing(8).into()
    }

    fn view_display<'a>(&'a self, c: SekaiPalette) -> Element<'a, SettingsMsg> {
        let mut cards = column![].spacing(7);

        if self.outputs.is_empty() {
            cards = cards.push(
                container(
                    row![
                        text("\u{e32a}")
                            .font(MS_FONT)
                            .size(22.0)
                            .color(c.accent_mint),
                        text("Loading connected displays from Niri…")
                            .font(MED_FONT)
                            .size(11.0)
                            .color(c.ink_sub),
                        Space::new().width(Length::Fill),
                        choice_btn("Refresh", false, c, SettingsMsg::RefreshOutputs),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([14, 14])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: c.surface_divider,
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }),
            );
        } else {
            cards = cards.push(
                row![
                    section_hdr("Connected Displays", c),
                    Space::new().width(Length::Fill),
                    compact_choice_btn("Refresh", false, c, SettingsMsg::RefreshOutputs),
                ]
                .align_y(Alignment::Center),
            );
            for o in &self.outputs {
                let active_mode = o
                    .current_mode
                    .and_then(|i| o.modes.get(i))
                    .or_else(|| o.modes.iter().find(|m| m.is_preferred))
                    .or_else(|| o.modes.first());
                let hz_lbl = active_mode
                    .map(|m| format!("{:.0} Hz", (m.refresh_mhz as f64 / 1000.0).round()))
                    .unwrap_or_else(|| "Auto".into());
                let vrr_lbl = if o.vrr_enabled {
                    "VRR ON"
                } else if o.vrr_supported {
                    "VRR READY"
                } else {
                    "FIXED HZ"
                };
                let subtitle = format!(
                    "{}×{} · {} · Scale {:.2}× · Light {}% · {}K · ({}, {})",
                    o.logical_w, o.logical_h, hz_lbl, o.scale, o.brightness, o.temp_k, o.x, o.y
                );
                cards = cards.push(
                    container(
                        row![
                            text(if o.name.starts_with("eDP") {
                                "\u{e31e}"
                            } else {
                                "\u{e333}"
                            })
                            .font(MS_FONT)
                            .size(20.0)
                            .color(c.accent_cyan),
                            column![
                                text(format!("{} · {} {}", o.name, o.make, o.model))
                                    .font(BOLD_FONT)
                                    .size(11.4)
                                    .color(c.ink),
                                text(subtitle)
                                    .font(MED_FONT)
                                    .size(9.8)
                                    .color(c.ink_sub),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            sekai_chip_pill(
                                text(vrr_lbl)
                                    .font(BOLD_FONT)
                                    .size(8.8)
                                    .color(if o.vrr_enabled {
                                        c.on_accent
                                    } else {
                                        c.ink_sub
                                    })
                                    .into(),
                                Background::Color(if o.vrr_enabled {
                                    c.green
                                } else {
                                    c.surface_tile
                                }),
                                10.0,
                                [3, 8],
                                c,
                            ),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([10, 13])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(mix_col(
                            c.surface_hover,
                            c.accent_cyan,
                            0.08,
                        ))),
                        border: Border {
                            color: c.surface_divider,
                            width: 1.0,
                            radius: 12.0.into(),
                        },
                        ..Default::default()
                    }),
                );
            }
        }

        cards = cards.push(
            container(
                row![
                    column![
                        text("Visual Display Studio")
                            .font(BOLD_FONT)
                            .size(11.8)
                            .color(c.ink),
                        text("Drag monitors, adjust per-screen brightness & warmth, VRR, scale, and hotplug profiles in one place.")
                            .font(MED_FONT)
                            .size(9.8)
                            .color(c.ink_sub),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    choice_btn(
                        "Open Display Studio (Mod+Shift+D)",
                        true,
                        c,
                        SettingsMsg::OpenDisplayStudio,
                    ),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([12, 14])
            .style(move |_| container::Style {
                background: Some(Background::Color(mix_col(
                    c.surface_tile,
                    c.accent_mint,
                    0.10,
                ))),
                border: Border {
                    color: c.surface_divider,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..Default::default()
            }),
        );

        cards.into()
    }
}

fn setting_row<'a>(
    title: &'a str,
    subtitle: &'a str,
    control: Element<'a, SettingsMsg>,
    c: SekaiPalette,
) -> Element<'a, SettingsMsg> {
    container(
        row![
            column![
                text(title).font(BOLD_FONT).size(12.0).color(c.ink),
                text(subtitle).font(MED_FONT).size(10.0).color(c.ink_sub),
            ]
            .spacing(2)
            .width(Length::Fill),
            control,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([9, 12])
    .style(move |_| container::Style {
        background: Some(Background::Color(c.surface_hover)),
        border: Border {
            color: c.line,
            width: 1.4,
            radius: 12.0.into(),
        },
        shadow: Shadow {
            color: c.line_shadow,
            offset: Vector::new(0.0, 2.0),
            blur_radius: 0.0,
        },
        ..Default::default()
    })
    .into()
}

fn toggle_row<'a>(
    title: &'a str,
    subtitle: &'a str,
    on: bool,
    c: SekaiPalette,
    msg: SettingsMsg,
) -> Element<'a, SettingsMsg> {
    let btn = button(
        text(if on { "ON" } else { "OFF" })
            .font(BOLD_FONT)
            .size(10.5)
            .color(if on { c.on_accent } else { c.ink_sub }),
    )
    .padding([5, 14])
    .on_press(msg)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if on {
                if hov {
                    mix_col(c.green, c.ring_white, 0.14)
                } else {
                    c.green
                }
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.20)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if on { c.ring_white } else { c.line },
                width: if on { 1.6 } else { 1.3 },
                radius: 10.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 1.8),
                blur_radius: 0.0,
            },
            ..Default::default()
        }
    });
    setting_row(title, subtitle, btn.into(), c)
}

fn section_hdr<'a>(title: &'a str, c: SekaiPalette) -> Element<'a, SettingsMsg> {
    container(
        row![
            sekai_diamond(6.5, c.accent_mint, Color::TRANSPARENT),
            text(title)
                .font(BOLD_FONT)
                .size(11.0)
                .color(c.accent_mint),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding(Padding {
        top: 6.0,
        right: 2.0,
        bottom: 1.0,
        left: 4.0,
    })
    .into()
}

fn compact_choice_btn<'a>(
    label: &'a str,
    active: bool,
    c: SekaiPalette,
    msg: SettingsMsg,
) -> Element<'a, SettingsMsg> {
    button(
        text(label)
            .font(BOLD_FONT)
            .size(9.5)
            .color(if active { c.on_accent } else { c.ink }),
    )
    .padding([4, 7])
    .on_press(msg)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if active {
                c.accent_mint
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.24)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if active { c.line } else { c.surface_divider },
                width: if active { 1.3 } else { 1.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn read_boot_synced_tag() -> String {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        });
    std::fs::read_to_string(base.join("wibu-shell/boot-synced.tag"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn choice_btn<'a>(
    label: &'a str,
    active: bool,
    c: SekaiPalette,
    msg: SettingsMsg,
) -> Element<'a, SettingsMsg> {
    choice_btn_owned(label.to_string(), active, c, msg)
}

fn choice_btn_owned<'a>(
    label: String,
    active: bool,
    c: SekaiPalette,
    msg: SettingsMsg,
) -> Element<'a, SettingsMsg> {
    button(
        text(label)
            .font(BOLD_FONT)
            .size(10.0)
            .color(if active { c.on_accent } else { c.ink }),
    )
    .padding([5, 10])
    .on_press(msg)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if active {
                c.accent_mint
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.24)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if active { c.line } else { c.surface_divider },
                width: if active { 1.4 } else { 1.0 },
                radius: 9.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}
