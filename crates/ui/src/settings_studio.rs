//! Wibu Settings Studio — Visual Dark-Enamel SekaiPop Config Editor (`wibu-ctl ui settings`).
//! Edits `~/.config/wibu-shell/config.toml` directly via `wibud` with instant hot-reload
//! and 1-click dotfiles capture (`wibu-setup capture`).

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_pill_btn, sekai_plate, sekai_segment_switch, sticker_text,
};
use iced::widget::{Space, button, column, container, float, mouse_area, row, stack, text};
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
    SetLockStyle(String),
    ToggleBarUpdates,
    ToggleBarKbLayout,
    ToggleUpdatesAur,
    ToggleClock24h,
    ToggleClockSec,
    ToggleClipAutoPaste,
    ToggleAutoCinema,
    ToggleAutoGame,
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
    RefreshOutputs,
    SelectOutput(usize),
    SetDisplayMode(String),
    SetDisplayScale(f64),
    SetDisplayTransform(String),
    SetDisplayVrr(String),
    NudgeDisplayPos(i32, i32),
    ApplyDisplay(bool),
    OpenWallpaperStudio,
    OpenEqPad,
    OpenSysMonitor,
    OpenColorPicker,
    OpenWelcomeTour,
    SelfUpdateWibu,
    CaptureDotfiles,
    ReloadNiri,
    RestartAudio,
}

#[derive(Debug, Clone, Default)]
pub struct DisplayDraft {
    pub mode: Option<String>,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub transform: String,
    pub vrr: String,
}

pub struct SettingsStudioState {
    pub tab: SettingsTab,
    pub config: ShellConfig,
    pub outputs: Vec<NiriOutputInfo>,
    pub selected_output: usize,
    pub display_draft: DisplayDraft,
    pub status_msg: Option<(String, Instant)>,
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
            config: ShellConfig::default(),
            outputs: Vec::new(),
            selected_output: 0,
            display_draft: DisplayDraft {
                mode: None,
                scale: 1.0,
                x: 0,
                y: 0,
                transform: "Normal".into(),
                vrr: "off".into(),
            },
            status_msg: None,
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn set_outputs(&mut self, outputs: Vec<NiriOutputInfo>) {
        self.outputs = outputs;
        if self.selected_output >= self.outputs.len() {
            self.selected_output = 0;
        }
        self.sync_draft_from_selected();
    }

    pub fn sync_draft_from_selected(&mut self) {
        if let Some(o) = self.outputs.get(self.selected_output) {
            let mode = o.current_mode.and_then(|idx| o.modes.get(idx)).map(|m| {
                format!(
                    "{}x{}@{:.3}",
                    m.width,
                    m.height,
                    (m.refresh_mhz as f64) / 1000.0
                )
            });
            self.display_draft = DisplayDraft {
                mode,
                scale: o.scale,
                x: o.x,
                y: o.y,
                transform: o.transform.clone(),
                vrr: if o.vrr_enabled {
                    "on".into()
                } else {
                    "off".into()
                },
            };
        }
    }

    pub fn start_open(&mut self) {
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
            SettingsTab::Appearance => self.view_appearance(c),
            SettingsTab::Display => self.view_display(c),
            SettingsTab::Modes => self.view_modes(c, modes),
            SettingsTab::Alerts => self.view_alerts(c),
            SettingsTab::System => self.view_system(c),
        };

        let hint = self
            .status_msg
            .as_ref()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(4))
            .map(|(s, _)| s.as_str())
            .unwrap_or("Tersimpan otomatis ke ~/.config/wibu-shell/config.toml · Esc: Tutup");

        let footer = row![
            sekai_diamond(6.0, c.accent_cyan, Color::TRANSPARENT),
            text(hint).font(MED_FONT).size(10.5).color(c.ink_sub),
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
        let theme_mode_row = setting_row(
            "Mode Luminansi Tema",
            "Dark (Enamel), Darker (AMOLED), atau Light (SekaiPop)",
            row![
                choice_btn("Dark", cfg.theme_mode == "dark", c, SettingsMsg::SetThemeMode("dark".into())),
                choice_btn("Darker", cfg.theme_mode == "darker", c, SettingsMsg::SetThemeMode("darker".into())),
                choice_btn("Light", cfg.theme_mode == "light", c, SettingsMsg::SetThemeMode("light".into())),
            ]
            .spacing(5)
            .into(),
            c,
        );
        let depth_row = setting_row(
            "Gaya 2.5D Phone",
            "Sudut chassis ROG Phone 9 & Control Hub",
            row![
                choice_btn("2.5D", cfg.depth_effect == "2.5d", c, SettingsMsg::SetDepth("2.5d".into())),
                choice_btn("Minimal", cfg.depth_effect == "minimal", c, SettingsMsg::SetDepth("minimal".into())),
                choice_btn("Flat", cfg.depth_effect == "flat", c, SettingsMsg::SetDepth("flat".into())),
            ]
            .spacing(5)
            .into(),
            c,
        );

        let osd_row = setting_row(
            "Durasi OSD",
            "Lama tampil pil volume / brightness",
            row![
                choice_btn("1.0s", cfg.osd_timeout_ms == 1000, c, SettingsMsg::SetOsdMs(1000)),
                choice_btn("1.6s", cfg.osd_timeout_ms == 1600, c, SettingsMsg::SetOsdMs(1600)),
                choice_btn("2.5s", cfg.osd_timeout_ms == 2500, c, SettingsMsg::SetOsdMs(2500)),
            ]
            .spacing(5)
            .into(),
            c,
        );

        let bar_row = toggle_row(
            "Tampilkan Top Bar saat Boot",
            "Aktifkan Top Bar otomatis saat login",
            cfg.auto_show_bar,
            c,
            SettingsMsg::ToggleAutoBar,
        );
        let bar_autohide_row = toggle_row(
            "Auto-Hide Top Bar",
            "Sembunyi di desktop & fullscreen game (muncul saat kursor ke tepi atas)",
            cfg.bar_auto_hide,
            c,
            SettingsMsg::ToggleBarAutoHide,
        );
        let dock_row = toggle_row(
            "Tampilkan Dock saat Boot",
            "Auto-hide Dock di tepi layar",
            cfg.auto_show_dock,
            c,
            SettingsMsg::ToggleAutoDock,
        );
        let dock_pos_row = setting_row(
            "Posisi Dock",
            "Tempel di tepi kiri, kanan, atau bawah layar",
            row![
                choice_btn("Kiri", cfg.dock_position == "left", c, SettingsMsg::SetDockPosition("left".into())),
                choice_btn("Kanan", cfg.dock_position == "right", c, SettingsMsg::SetDockPosition("right".into())),
                choice_btn("Bawah", cfg.dock_position == "bottom", c, SettingsMsg::SetDockPosition("bottom".into())),
            ]
            .spacing(5)
            .into(),
            c,
        );
        let bar_style_row = setting_row(
            "Gaya Top Bar",
            "Tampilan Top Bar: Float, Capsule, Straight, Transparan",
            row![
                choice_btn("Float", cfg.bar_style == "float", c, SettingsMsg::SetBarStyle("float".into())),
                choice_btn("Capsule", cfg.bar_style == "capsule", c, SettingsMsg::SetBarStyle("capsule".into())),
                choice_btn("Straight", cfg.bar_style == "straight", c, SettingsMsg::SetBarStyle("straight".into())),
                choice_btn("Glass", cfg.bar_style == "transparent", c, SettingsMsg::SetBarStyle("transparent".into())),
            ]
            .spacing(4)
            .into(),
            c,
        );
        let upd_row = setting_row(
            "Badge Update & Layout Top Bar",
            "Arch/AUR updates & indikator keyboard layout (otomatis jika >1 layout)",
            row![
                choice_btn(if cfg.bar_show_updates { "UPD ON" } else { "UPD OFF" }, cfg.bar_show_updates, c, SettingsMsg::ToggleBarUpdates),
                choice_btn(if cfg.updates_check_aur { "AUR" } else { "NO AUR" }, cfg.updates_check_aur, c, SettingsMsg::ToggleUpdatesAur),
                choice_btn(if cfg.bar_show_kb_layout { "KB ON" } else { "KB AUTO" }, cfg.bar_show_kb_layout, c, SettingsMsg::ToggleBarKbLayout),
            ]
            .spacing(4)
            .into(),
            c,
        );
        let clk_row = setting_row(
            "Format Jam Top Bar",
            "24-jam / 12-jam & tampilkan detik",
            row![
                choice_btn("24H", cfg.clock_24h, c, SettingsMsg::ToggleClock24h),
                choice_btn("12H", !cfg.clock_24h, c, SettingsMsg::ToggleClock24h),
                choice_btn(if cfg.clock_seconds { "Detik ON" } else { "Detik OFF" }, cfg.clock_seconds, c, SettingsMsg::ToggleClockSec),
            ]
            .spacing(5)
            .into(),
            c,
        );
        let clip_row = toggle_row(
            "Clipboard Auto-Paste Default",
            "Klik item di Mod+V langsung mengirim Ctrl+V",
            cfg.clip_auto_paste,
            c,
            SettingsMsg::ToggleClipAutoPaste,
        );

        let trans_row = setting_row(
            "Animasi Transisi Wallpaper & Tema",
            "Gaya wipe 144Hz saat ganti wallpaper atau unit tema",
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
        );
        let lock_row = setting_row(
            "Gaya Lockscreen (wibu-lock 2.0)",
            "Gacha Card klasik atau Calendar Poster 3-panel + kalender mini",
            row![
                choice_btn("Gacha", cfg.lock_style == "gacha", c, SettingsMsg::SetLockStyle("gacha".into())),
                choice_btn("Calendar Poster", cfg.lock_style == "poster", c, SettingsMsg::SetLockStyle("poster".into())),
            ]
            .spacing(5)
            .into(),
            c,
        );

        column![
            section_hdr("Theme & Motion", c),
            theme_mode_row,
            lock_row,
            trans_row,
            depth_row,
            section_hdr("Top Bar & Dock", c),
            bar_row,
            bar_autohide_row,
            bar_style_row,
            dock_row,
            dock_pos_row,
            upd_row,
            clk_row,
            section_hdr("Behavior", c),
            osd_row,
            clip_row,
        ]
        .spacing(5)
        .into()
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
                        "GAME MODE AKTIF"
                    } else if modes.cinema_active {
                        "CINEMA / ANIME MODE AKTIF"
                    } else {
                        "MODE NORMAL (STANDBY)"
                    })
                    .font(BOLD_FONT)
                    .size(11.5)
                    .color(c.ink),
                    text(if modes.detected_app.is_empty() {
                        "Menunggu jendela fullscreen / game dari Niri EventStream".to_string()
                    } else {
                        format!("Terdeteksi: {}", modes.detected_app)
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
            background: Some(Background::Color(c.chip_fill)),
            border: Border {
                color: c.accent_mint,
                width: 1.3,
                radius: 12.0.into(),
            },
            ..Default::default()
        });

        let auto_cin = toggle_row(
            "Auto Cinema / Anime Mode",
            "Otomatis Caffeine + DND saat browser/video fullscreen",
            cfg.auto_cinema,
            c,
            SettingsMsg::ToggleAutoCinema,
        );
        let auto_gam = toggle_row(
            "Auto Game Mode",
            "Otomatis Power Boost + Fan Boost + DND saat buka game",
            cfg.auto_game,
            c,
            SettingsMsg::ToggleAutoGame,
        );
        let hud_auto = toggle_row(
            "Tampilkan Mini HUD saat Game",
            "Kapsul suhu CPU/GPU/Watt click-through (default kanan-bawah)",
            cfg.game_hud_on_game,
            c,
            SettingsMsg::ToggleGameHudAuto,
        );
        let hud_pos_row = setting_row(
            "Posisi Pill Game HUD",
            "Pilih sudut cepat atau klik Geser untuk drag bebas di layar",
            row![
                choice_btn("TL", cfg.hud_x == 16 && cfg.hud_y == 66, c, SettingsMsg::SetHudPreset("tl".into())),
                choice_btn("TC", cfg.hud_x == 740 && cfg.hud_y == 66, c, SettingsMsg::SetHudPreset("tc".into())),
                choice_btn("TR", cfg.hud_x == 1464 && cfg.hud_y == 66, c, SettingsMsg::SetHudPreset("tr".into())),
                choice_btn("BL", cfg.hud_x == 16 && cfg.hud_y == 1020, c, SettingsMsg::SetHudPreset("bl".into())),
                choice_btn("BR", cfg.hud_x < 0 || (cfg.hud_x == 1464 && cfg.hud_y == 1020), c, SettingsMsg::SetHudPreset("br".into())),
                choice_btn("Geser", false, c, SettingsMsg::EnterHudMoveMode),
            ]
            .spacing(4)
            .into(),
            c,
        );

        let manual_row = setting_row(
            "Override Manual Sekarang",
            "Aktifkan / matikan mode secara instan",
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
            "Desktop Scrapbook Widgets",
            "Jam keycap, To-Do, Notes, Profile, Lyrics & FFT Visualizer di wallpaper",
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

        column![status_card, auto_cin, auto_gam, hud_auto, hud_pos_row, manual_row, desktop_row]
            .spacing(7)
            .into()
    }

    fn view_alerts<'a>(&'a self, c: SekaiPalette) -> Element<'a, SettingsMsg> {
        let cfg = &self.config;
        let wall_row = setting_row(
            "Wallpaper & Matugen Studio",
            "Ganti wallpaper, skema warna & contrast secara visual",
            choice_btn("Buka Studio", true, c, SettingsMsg::OpenWallpaperStudio),
            c,
        );
        let rgb_row = toggle_row(
            "Wallpaper-Synced RGB Keyboard",
            "Cocokkan lampu keyboard TUXEDO dengan warna utama wallpaper",
            cfg.rgb_sync_wallpaper,
            c,
            SettingsMsg::ToggleRgbSync,
        );
        let bat_row = setting_row(
            "Peringatan Baterai Lemah",
            "Kirim toast pengingat mode Saver saat discharging",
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
            "Batas Peringatan Suhu CPU",
            "Notifikasi bila suhu bertahan tinggi",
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
            "Toast Bluetooth Tersambung",
            "Tampilkan nama & % baterai TWS saat baru terhubung",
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
            "Update Wibu-Shell (Luxion-AI/wibu-shell)",
            "Tarik commit terbaru dari GitHub, rebuild & restart service",
            choice_btn("Update & Rebuild", true, c, SettingsMsg::SelfUpdateWibu),
            c,
        );
        let eq_pad = setting_row(
            "ROG Ally Wibu Pad & Utilitas Cepat",
            "Buka Wibu Pad (Mod+Alt+Q), Task Monitor (Mod+Shift+Esc), Color Picker (Mod+Alt+P)",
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
        let cap = setting_row(
            "Backup Dotfiles ke Repo",
            "Jalankan `wibu-setup capture` untuk tarik config terbaru",
            choice_btn("Capture", true, c, SettingsMsg::CaptureDotfiles),
            c,
        );
        let niri = setting_row(
            "Reload Konfigurasi Niri",
            "Terapkan perubahan ~/.config/niri tanpa logout",
            choice_btn("Reload", false, c, SettingsMsg::ReloadNiri),
            c,
        );
        let aud = setting_row(
            "Restart Audio Stack",
            "Muat ulang PipeWire & WirePlumber bila audio macet",
            choice_btn("Restart", false, c, SettingsMsg::RestartAudio),
            c,
        );
        column![self_upd, eq_pad, cap, niri, aud].spacing(8).into()
    }

    fn view_display<'a>(&'a self, c: SekaiPalette) -> Element<'a, SettingsMsg> {
        if self.outputs.is_empty() {
            return container(
                column![
                    text("\u{e32a}")
                        .font(MS_FONT)
                        .size(30.0)
                        .color(c.accent_mint),
                    text("Memuat daftar monitor Niri (`niri msg -j outputs`)…")
                        .font(MED_FONT)
                        .size(11.5)
                        .color(c.ink_sub),
                    choice_btn("Muat Ulang Monitor", true, c, SettingsMsg::RefreshOutputs),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([32, 12])
            .center_x(Length::Fill)
            .into();
        }

        // Output switcher pills + mini geometry summary
        let mut out_row = row![].spacing(6).align_y(Alignment::Center);
        for (idx, o) in self.outputs.iter().enumerate() {
            let act = idx == self.selected_output;
            out_row = out_row.push(choice_btn(&o.name, act, c, SettingsMsg::SelectOutput(idx)));
        }
        out_row = out_row
            .push(Space::new().width(Length::Fill))
            .push(choice_btn("Refresh", false, c, SettingsMsg::RefreshOutputs));

        let cur = &self.outputs[self.selected_output.min(self.outputs.len() - 1)];
        let d = &self.display_draft;

        let info_banner = container(
            row![
                column![
                    text(format!("{} · {} {}", cur.name, cur.make, cur.model))
                        .font(BOLD_FONT)
                        .size(11.5)
                        .color(c.ink),
                    text(format!(
                        "Logis {}×{} · Posisi ({}, {}) · Scale {:.2}× · {}",
                        cur.logical_w, cur.logical_h, d.x, d.y, d.scale, d.transform
                    ))
                    .font(MED_FONT)
                    .size(9.8)
                    .color(c.ink_sub),
                ]
                .spacing(2)
                .width(Length::Fill),
                sekai_chip_pill(
                    text(if cur.vrr_supported { "VRR READY" } else { "FIXED HZ" })
                        .font(BOLD_FONT)
                        .size(9.0)
                        .color(if cur.vrr_supported { c.on_accent } else { c.ink_sub })
                        .into(),
                    Background::Color(if cur.vrr_supported {
                        c.green
                    } else {
                        c.surface_tile
                    }),
                    10.0,
                    [4, 9],
                    c,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 12])
        .style(move |_| container::Style {
            background: Some(Background::Color(mix_col(c.surface_hover, c.accent_cyan, 0.12))),
            border: Border {
                color: c.surface_divider,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        });

        // Mode / Refresh rate pills (up to 5 distinct modes)
        let mut mode_row = row![].spacing(5).align_y(Alignment::Center);
        for m in cur.modes.iter().take(5) {
            let hz = (m.refresh_mhz as f64) / 1000.0;
            let spec = format!("{}x{}@{:.3}", m.width, m.height, hz);
            let label = format!("{}×{} {:.0}Hz", m.width, m.height, hz.round());
            let act = d.mode.as_deref() == Some(spec.as_str());
            mode_row = mode_row.push(choice_btn_owned(
                label,
                act,
                c,
                SettingsMsg::SetDisplayMode(spec),
            ));
        }
        let mode_setting = setting_row(
            "Resolusi & Refresh Rate",
            "Pilih mode monitor Niri aktif",
            mode_row.into(),
            c,
        );

        let scale_row = setting_row(
            "Display Scale",
            "Skala DPI antarmuka di monitor ini",
            row![
                choice_btn("1.0×", (d.scale - 1.0).abs() < 0.03, c, SettingsMsg::SetDisplayScale(1.0)),
                choice_btn("1.25×", (d.scale - 1.25).abs() < 0.03, c, SettingsMsg::SetDisplayScale(1.25)),
                choice_btn("1.5×", (d.scale - 1.5).abs() < 0.03, c, SettingsMsg::SetDisplayScale(1.5)),
                choice_btn("1.75×", (d.scale - 1.75).abs() < 0.03, c, SettingsMsg::SetDisplayScale(1.75)),
                choice_btn("2.0×", (d.scale - 2.0).abs() < 0.03, c, SettingsMsg::SetDisplayScale(2.0)),
            ]
            .spacing(4)
            .into(),
            c,
        );

        let tr_row = setting_row(
            "Rotasi & VRR",
            "Orientasi panel & Adaptive Sync (Variable Refresh Rate)",
            row![
                choice_btn("0°", d.transform.eq_ignore_ascii_case("normal"), c, SettingsMsg::SetDisplayTransform("Normal".into())),
                choice_btn("90°", d.transform == "90", c, SettingsMsg::SetDisplayTransform("90".into())),
                choice_btn("180°", d.transform == "180", c, SettingsMsg::SetDisplayTransform("180".into())),
                choice_btn("270°", d.transform == "270", c, SettingsMsg::SetDisplayTransform("270".into())),
                choice_btn("VRR Off", d.vrr == "off", c, SettingsMsg::SetDisplayVrr("off".into())),
                choice_btn("VRR On", d.vrr == "on", c, SettingsMsg::SetDisplayVrr("on".into())),
                choice_btn("Auto", d.vrr == "on-demand", c, SettingsMsg::SetDisplayVrr("on-demand".into())),
            ]
            .spacing(4)
            .into(),
            c,
        );

        let pos_row = setting_row(
            "Posisi Multi-Monitor (X, Y)",
            "Geser koordinat output untuk monitor kedua",
            row![
                choice_btn("X -1920", false, c, SettingsMsg::NudgeDisplayPos(-1920, 0)),
                choice_btn("X 0", d.x == 0 && d.y == 0, c, SettingsMsg::NudgeDisplayPos(-d.x, -d.y)),
                choice_btn("X +1920", false, c, SettingsMsg::NudgeDisplayPos(1920, 0)),
                choice_btn("Y -1080", false, c, SettingsMsg::NudgeDisplayPos(0, -1080)),
                choice_btn("Y +1080", false, c, SettingsMsg::NudgeDisplayPos(0, 1080)),
            ]
            .spacing(4)
            .into(),
            c,
        );

        let actions = row![
            Space::new().width(Length::Fill),
            choice_btn("Terapkan Live", false, c, SettingsMsg::ApplyDisplay(false)),
            choice_btn("Simpan ke display.kdl", true, c, SettingsMsg::ApplyDisplay(true)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        column![out_row, info_banner, mode_setting, scale_row, tr_row, pos_row, actions]
            .spacing(7)
            .into()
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
