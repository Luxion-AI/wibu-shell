use crate::anim::{PopupAnim, ScrimAnim, Spring1D};
use crate::clipboard_studio::{
    CLIP_SEARCH_ID, ClipFilter, ClipStudioMsg, ClipboardStudioState, copy_text_to_clipboard,
    spawn_delayed_auto_paste,
};
use crate::color_picker::{ColorPickerState, PickerMsg};
use crate::config::{
    ActiveAppIcon, UiConfig, load_app_icon_handle, load_ui_config, match_app_icon_path,
};
use crate::desktop_info::{
    DesktopExtras, gather_extras, gather_extras_for_player, refresh_weather_cache,
    refresh_weather_cache_if_stale,
};
use crate::desktop_widgets::{DESKTOP_SZ, DesktopMsg, DesktopWidgetsState, WidgetKind};
use crate::dock::{
    ClipEntry, DockMsg, DockPopup, DockPosition, DockState, FilesTab, PomoPhase,
    classify_clipboard_for_shelf, copy_cliphist_entry, copy_file_uris, delete_cliphist_entry,
    load_cliphist_sync,
};
use crate::emoji_picker::{EMOJI_SEARCH_ID, EmojiMsg, EmojiPickerState};
use crate::eq_pad::{EqPadMsg, EqPadState};
use crate::eq_widget::PresetCategory;
use crate::game_hud::{
    HUD_SZ, HudMoveState, HudMsg, hud_preset_pos, resolve_hud_pos, view_game_hud,
    view_game_hud_move,
};
use crate::gamepad::GamepadReader;
use crate::hub_screen::{HubData, HubHit, HubPhoneState, HubTab};
use crate::ipc::{fetch_all_sync, fetch_apps_sync, rpc};
use crate::keybinds_studio::{
    KEYBINDS_SEARCH_ID, KeybindsMsg, KeybindsStudioState, execute_keybind,
};
use crate::launcher::{LauncherFilter, LauncherState};
use crate::lyrics_hud::{LYRICS_HUD_SZ, view_lyrics_hud};
use crate::mc_tablet::{MC_LAYER_SZ, McMsg, McOutcome, McTabletState};
use crate::notify::{NOTIFY_SZ, NotifyMsg, NotifyUiState};
use crate::omni::{OmniAction, fetch_translation_sync, parse_translate_query};
use crate::phone_renderer::PhoneUiEvent;
use crate::phone_screen::PhoneHit;
use crate::pocket_phone::{POCKET_SZ, PocketAction, PocketData, PocketPhoneState};
use crate::polkit::{POLKIT_SZ, PolkitMsg, PolkitUiState};
use crate::power_screen::PowerPhoneState;
use crate::ptero::{Job, JobResult, StreamEvent, run_stream};
use crate::screenshot::{
    FrozenCapture, PreviewMsg, SHOT_PREVIEW_SZ, ScreenshotState, ShotAction, ShotExecResult,
    ShotMsg, ShotPreviewState, capture_focused_monitor, execute_shot_action,
    reuse_preview_annotate, reuse_preview_copy, reuse_preview_save,
};
use crate::settings_studio::{SettingsMsg, SettingsStudioState, SettingsTab};
use crate::spectrum::{NUM_BARS, SpectrumState, live_spectrum_stream};
use crate::sticker_ui::{
    BarPopup, BarViewArgs, OsdState, ViewAction, view_bar, view_bar_popup, view_osd,
};
use crate::sys_monitor::{SYSMON_SEARCH_ID, SysMonMsg, SysMonitorState};
use crate::transition_fx::{TRANSITION_SZ, TransitionFxState, TransitionStyle};
use crate::wallpaper_studio::{
    CUSTOM_PALETTE_SHUFFLES, WALLHAVEN_SEARCH_ID, WallStudioMsg, WallStudioTab,
    WallpaperStudioState,
};
use crate::welcome_tour::{WelcomeMsg, WelcomeTourState};
use crate::radial_wheel::{RadialWheelState, WheelAction, WheelMsg};
use crate::scratchpad::{ScratchpadState, StashMsg};
use crate::window_switcher::{SwitcherMsg, WindowSwitcherState};
use crate::{handle_hub_key, handle_launcher_key, handle_power_key, run_desktop_cmd, run_power_action};
use iced::futures::SinkExt;
use iced::keyboard;
use iced::widget::operation::focus;
use iced::widget::{Id as WidgetId, Space, canvas, container, float, mouse_area, stack};
use iced::window::Id;
use iced::{Alignment, Background, Color, Element, Length, Padding, Subscription, Task, Vector};
use iced_layershell::actions::ActionCallback;
use iced_layershell::build_pattern::daemon;
use iced_layershell::reexport::{
    Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption,
};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use std::collections::HashMap;
use std::process::Command;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use wibu_proto::{
    AppEntry, AudioSnapshot, ClipboardSnapshot, LaptopStatus, LyricsSnapshot, NiriOutputInfo,
    NiriSnapshot, NotificationSnapshot, PolkitPromptInfo, PrivacySnapshot, Request, Response,
    ShellConfig, SmartModeSnapshot, SysMonitorSnapshot, SystemControlSnapshot, ThemePalette,
    TrayMenuEntry, TraySnapshot, UpdatesSnapshot, WallhavenSearchResult, WallpaperStudioSnapshot,
    ui_socket_path,
};

const LAUNCHER_SZ: (u32, u32) = (740, 840);
const HUB_SZ: (u32, u32) = (920, 560);
const POWER_SZ: (u32, u32) = (1360, 1080);
const OSD_SZ: (u32, u32) = (400, 176);
const SCRIM_SZ: (u32, u32) = (1920, 1080);
const BAR_SZ: (u32, u32) = (1920, 62);
const BAR_POPUP_H: u32 = 1076;
const BAR_ACTIVE_TOP: i32 = 4;
const BAR_HIDDEN_TOP: i32 = -64;
const BAR_SLIDE_HIDDEN_Y: f32 = -64.0;

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum DaemonMsg {
    Noop,
    WindowOpened(Id),
    IpcRequest(Request),
    FrameTick(Instant),
    FallbackTick,
    DockGraceTick,
    BarEdgeEnter,
    BarEdgeExit,
    PocketCallTick,
    ClickOutside,
    DockClockTick(u64),
    ClipLoaded(Result<Vec<ClipEntry>, ()>),
    ClipStudio(ClipStudioMsg),
    ClipSnapshotLoaded(ClipboardSnapshot),
    WallStudio(WallStudioMsg),
    WallpapersLoaded(WallpaperStudioSnapshot),
    WallhavenLoaded(WallhavenSearchResult),
    LyricsLoaded(LyricsSnapshot),
    LyricsTick,
    Desktop(DesktopMsg),
    Hud(HudMsg),
    DesktopVizTick,
    Keybinds(KeybindsMsg),
    Emoji(EmojiMsg),
    EqPad(EqPadMsg),
    GamepadTick,
    Picker(PickerMsg),
    PickerCaptured(Option<FrozenCapture>),
    Switcher(SwitcherMsg),
    Wheel(WheelMsg),
    Stash(StashMsg),
    SysMon(SysMonMsg),
    SysMonLoaded(SysMonitorSnapshot),
    SysMonTick,
    SysKillDone(Result<String, String>),
    OutputsLoaded(Result<Vec<NiriOutputInfo>, String>, Option<String>),
    Welcome(WelcomeMsg),
    ShazamDone(Result<String, String>),
    Settings(SettingsMsg),
    SettingsCmdDone(String),
    SmartModeLoaded(SmartModeSnapshot),
    ConfigLoaded(ShellConfig),
    ClockTick,
    TranslateLoaded(String, Option<String>),
    NotifyTick,
    EqTick,
    SpectrumSample([f32; NUM_BARS]),
    MetricsTick,
    RefreshHub,
    RefreshSysCtl,
    RefreshExtras,
    RefreshWeather,
    RefreshWaveA,
    WaveALoaded(TraySnapshot, PrivacySnapshot, UpdatesSnapshot),
    TrayLoaded(TraySnapshot),
    TrayMenuLoaded(String, String, Vec<TrayMenuEntry>),
    UpdatesLoaded(UpdatesSnapshot),
    ThemeChanged,
    ThemeLoaded(ThemePalette),
    NiriEvent,
    NiriLoaded(NiriSnapshot),
    DataLoaded(ThemePalette, LaptopStatus, NiriSnapshot),
    AudioLoaded(AudioSnapshot),
    SysControlLoaded(SystemControlSnapshot),
    ExtrasLoaded(DesktopExtras),
    AppsRefreshed(Vec<AppEntry>),
    Action(ViewAction),
    PhoneUi(PhoneUiEvent),
    HubUi(PhoneUiEvent),
    PowerUi(PhoneUiEvent),
    PocketUi(PhoneUiEvent),
    Mc(McMsg),
    McStream(StreamEvent),
    McJobDone(JobResult),
    McTimerTick,
    Dock(DockMsg),
    Notify(NotifyMsg),
    NotificationsLoaded(NotificationSnapshot),
    Polkit(PolkitMsg),
    PolkitLoaded(Option<PolkitPromptInfo>),
    ShotCaptured(Option<FrozenCapture>, ShotAction, bool),
    Shot(ShotMsg),
    ShotActionDone(ShotExecResult),
    ShotPreview(PreviewMsg),
    ShotPreviewSaved(bool),
    ShotPreviewTick,
    IcedEvent(iced::Event),
    OsdTimeout(u64),
}

struct WibuUiDaemon {
    ui_cfg: UiConfig,
    shell_cfg: ShellConfig,
    modes: SmartModeSnapshot,
    palette: ThemePalette,
    laptop: LaptopStatus,
    niri: NiriSnapshot,
    audio: AudioSnapshot,
    sysctl: SystemControlSnapshot,
    tray: TraySnapshot,
    tray_icons: HashMap<String, ActiveAppIcon>,
    tray_menu_target: Option<(String, String, String)>,
    tray_menu_entries: Vec<TrayMenuEntry>,
    privacy: PrivacySnapshot,
    updates: UpdatesSnapshot,
    lyrics: LyricsSnapshot,
    lyrics_track_key: String,
    media_pos_at: Instant,
    extras: DesktopExtras,
    launcher: LauncherState,
    hub: HubPhoneState,
    power: PowerPhoneState,
    pocket: PocketPhoneState,
    mc: McTabletState,
    dock: DockState,
    notify: NotifyUiState,
    polkit: PolkitUiState,
    shot: ScreenshotState,
    shot_preview: ShotPreviewState,
    clip_studio: ClipboardStudioState,
    wall_studio: WallpaperStudioState,
    settings_studio: SettingsStudioState,
    desktop_widgets: DesktopWidgetsState,
    keybinds_studio: KeybindsStudioState,
    emoji_picker: EmojiPickerState,
    eq_pad: EqPadState,
    gamepad: GamepadReader,
    color_picker: Option<ColorPickerState>,
    switcher: WindowSwitcherState,
    wheel: RadialWheelState,
    stash: ScratchpadState,
    sys_monitor: SysMonitorState,
    welcome_tour: WelcomeTourState,
    window_mru: Vec<u64>,
    transition_fx: TransitionFxState,
    osd: OsdState,
    // Only Top Bar & Dock stay persistent (2 surfaces idle -> 7.5x fewer Vulkan presents!).
    // All 14 on-demand overlays spawn via NewLayerShell at exact size and destroy via RemoveWindow.
    bar_id: Id,
    dock_id: Id,
    bar_popup_id: Option<Id>,
    launcher_id: Option<Id>,
    hub_id: Option<Id>,
    power_id: Option<Id>,
    pocket_id: Option<Id>,
    mc_id: Option<Id>,
    notify_id: Option<Id>,
    polkit_id: Option<Id>,
    shot_id: Option<Id>,
    shot_preview_id: Option<Id>,
    clip_id: Option<Id>,
    wall_id: Option<Id>,
    settings_id: Option<Id>,
    hud_id: Option<Id>,
    lyrics_hud_id: Option<Id>,
    desktop_id: Option<Id>,
    keybinds_id: Option<Id>,
    emoji_id: Option<Id>,
    eq_pad_id: Option<Id>,
    picker_id: Option<Id>,
    switcher_id: Option<Id>,
    wheel_id: Option<Id>,
    stash_id: Option<Id>,
    sysmon_id: Option<Id>,
    welcome_id: Option<Id>,
    transition_id: Option<Id>,
    osd_id: Option<Id>,
    last_frame_step: Instant,
    launcher_dirty: bool,
    hub_dirty: bool,
    power_dirty: bool,
    pocket_dirty: bool,
    scrim_anim: ScrimAnim,
    launcher_vis: bool,
    hub_vis: bool,
    power_vis: bool,
    pocket_vis: bool,
    mc_vis: bool,
    dock_vis: bool,
    dock_last_region: Option<(i32, i32, i32, i32)>,
    notify_vis: bool,
    notify_region_h: i32,
    polkit_vis: bool,
    shot_vis: bool,
    shot_preview_vis: bool,
    clip_vis: bool,
    wall_vis: bool,
    settings_vis: bool,
    hud_vis: bool,
    hud_edit: HudMoveState,
    lyrics_hud_vis: bool,
    desktop_vis: bool,
    desktop_edit_layer: bool,
    keybinds_vis: bool,
    emoji_vis: bool,
    eq_pad_vis: bool,
    picker_vis: bool,
    switcher_vis: bool,
    wheel_vis: bool,
    stash_vis: bool,
    sysmon_vis: bool,
    welcome_vis: bool,
    transition_vis: bool,
    shift_held: bool,
    power_opened_at: Option<Instant>,
    osd_vis: bool,
    bar_vis: bool,
    bar_popup_anim: PopupAnim<BarPopup>,
    media_player_pref: Option<String>,
    media_eq_open: bool,
    media_eq_tab: u8,
    media_lyrics_open: bool,
    shazam_busy: bool,
    media_preset_query: String,
    media_preset_cat: PresetCategory,
    eq_last_push: Instant,
    spectrum: SpectrumState,
    hub_last_hover_fx: Option<f32>,
    weather_tab: u8,
    weather_hourly: bool,
    cal_month_offset: i32,
    bar_margin_top: i32,
    bar_y_spring: Spring1D,
    bar_closing: bool,
    bar_spring_ready: bool,
    bar_auto_hidden: bool,
    bar_peek_hover: bool,
    bar_peek_leave_at: Option<Instant>,
    active_icon_cache: HashMap<String, ActiveAppIcon>,
    active_icon: ActiveAppIcon,
    album_art_key: Option<String>,
    album_art: Option<iced::widget::image::Handle>,
    album_accent: Option<crate::album_accent::AlbumAccent>,
    audio_env: f32,
    osd_seq: u64,
    eq_phase: f32,
    launcher_cache: canvas::Cache,
    hub_cache: canvas::Cache,
    power_cache: canvas::Cache,
    pocket_cache: canvas::Cache,
    mc_cache: canvas::Cache,
    osd_cache: canvas::Cache,
}

/// Maximum coordinate wipe for `iced_layershell`'s shared `wl_input_region` so stale
/// rectangles from larger surfaces (Top Bar / fullscreen overlays) NEVER leak onto smaller surfaces!
const REGION_WIPE_EXTENT: i32 = 16_384;

fn empty_region() -> ActionCallback {
    ActionCallback::new(|region| {
        region.subtract(0, 0, REGION_WIPE_EXTENT, REGION_WIPE_EXTENT);
    })
}

fn rect_region(x: i32, y: i32, w: i32, h: i32) -> ActionCallback {
    ActionCallback::new(move |region| {
        region.subtract(0, 0, REGION_WIPE_EXTENT, REGION_WIPE_EXTENT);
        if w > 0 && h > 0 {
            region.add(x, y, w, h);
        }
    })
}

fn full_region(w: i32, h: i32) -> ActionCallback {
    rect_region(0, 0, w, h)
}

fn dock_anchor(pos: DockPosition) -> Anchor {
    match pos {
        DockPosition::Left => Anchor::Left,
        DockPosition::Right => Anchor::Right,
        DockPosition::Bottom => Anchor::Bottom,
    }
}

fn top_region(w: i32, h: i32) -> ActionCallback {
    rect_region(0, 0, w, h.max(0))
}

fn spawn_overlay(
    size: (u32, u32),
    anchor: Anchor,
    margin: (i32, i32, i32, i32),
    layer: Layer,
    kbd: KeyboardInteractivity,
    events_transparent: bool,
) -> (Id, Task<DaemonMsg>) {
    let id = Id::unique();
    let task = Task::done(DaemonMsg::NewLayerShell {
        settings: NewLayerShellSettings {
            size: Some(size),
            exclusive_zone: Some(-1),
            anchor,
            layer,
            margin: Some(margin),
            keyboard_interactivity: kbd,
            output_option: OutputOption::Active,
            events_transparent,
            ..Default::default()
        },
        id,
    });
    (id, task)
}

fn close_overlay(slot: &mut Option<Id>) -> Task<DaemonMsg> {
    if let Some(id) = slot.take() {
        Task::done(DaemonMsg::RemoveWindow(id))
    } else {
        Task::none()
    }
}

fn fetch_all_task() -> Task<DaemonMsg> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(fetch_all_sync)
                .await
                .unwrap_or_default()
        },
        |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
    )
}

fn fetch_apps_task() -> Task<DaemonMsg> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(fetch_apps_sync)
                .await
                .unwrap_or_default()
        },
        DaemonMsg::AppsRefreshed,
    )
}

fn park_surface(id: Id, exclusive_zone: i32, margin: Option<(i32, i32, i32, i32)>, interactive: bool) -> Task<DaemonMsg> {
    let mut tasks = vec![
        Task::done(DaemonMsg::LayerChange {
            id,
            layer: Layer::Background,
        }),
        Task::done(DaemonMsg::KeyboardInteractivityChange {
            id,
            keyboard_interactivity: KeyboardInteractivity::None,
        }),
        Task::done(DaemonMsg::ExclusiveZoneChange {
            id,
            zone_size: exclusive_zone,
        }),
    ];
    if interactive {
        tasks.push(Task::done(DaemonMsg::SetInputRegion {
            id,
            callback: empty_region(),
        }));
    }
    if let Some(m) = margin {
        tasks.push(Task::done(DaemonMsg::MarginChange { id, margin: m }));
    }
    Task::batch(tasks)
}

fn show_surface(
    id: Id,
    layer: Layer,
    kbd: KeyboardInteractivity,
    size: (u32, u32),
    exclusive_zone: i32,
    margin: (i32, i32, i32, i32),
    interactive: bool,
) -> Task<DaemonMsg> {
    let mut tasks = vec![
        Task::done(DaemonMsg::LayerChange { id, layer }),
        Task::done(DaemonMsg::SizeChange { id, size }),
        Task::done(DaemonMsg::KeyboardInteractivityChange {
            id,
            keyboard_interactivity: kbd,
        }),
        Task::done(DaemonMsg::ExclusiveZoneChange {
            id,
            zone_size: exclusive_zone,
        }),
        Task::done(DaemonMsg::MarginChange { id, margin }),
    ];
    if interactive {
        tasks.push(Task::done(DaemonMsg::SetInputRegion {
            id,
            callback: full_region(size.0 as i32, size.1 as i32),
        }));
    }
    Task::batch(tasks)
}

impl WibuUiDaemon {
    fn new() -> (Self, Task<DaemonMsg>) {
        let ui_cfg = load_ui_config();
        let (palette, laptop, niri) = fetch_all_sync();
        let apps = fetch_apps_sync();
        let audio = AudioSnapshot::default();
        let sysctl = SystemControlSnapshot::default();
        let extras = DesktopExtras::default();
        let flat = ui_cfg.depth_effect == "flat";
        let launcher = LauncherState::new(apps, &palette, flat);
        let mut notify = NotifyUiState::new();
        if let Ok(Response::Notifications(snap)) = rpc(&Request::NotifyList) {
            notify.prime_history(snap);
        }
        let hub = HubPhoneState::new(
            HubData {
                palette: &palette,
                laptop: &laptop,
                niri: &niri,
                extras: &extras,
                audio: &audio,
                sysctl: &sysctl,
                notifs: &notify.snapshot,
            },
            flat,
        );
        let power = PowerPhoneState::new(&palette, &laptop, flat);
        let pocket = PocketPhoneState::new(flat);
        let mc = McTabletState::new(flat);
        let mut dock = DockState::new();
        dock.set_position(DockPosition::from_str_lossy(&ui_cfg.dock_position));
        dock.rebuild_items(&launcher.apps, &niri);
        let polkit = PolkitUiState::new();
        let shot = ScreenshotState::new();
        let shot_preview = ShotPreviewState::new();
        let osd = OsdState::new();

        let dock_id = Id::unique();
        let bar_id = Id::unique();

        let auto_bar = ui_cfg.auto_show_bar;
        let auto_dock = ui_cfg.auto_show_dock;
        let bar_top_active = if ui_cfg.bar_style == "straight" {
            0
        } else {
            BAR_ACTIVE_TOP
        };

        // Allocate ONLY Top Bar & Dock on boot (2 surfaces instead of 15 -> 7.5x fewer Vulkan presents!).
        let mk_spawn = |id: Id,
                        size: (u32, u32),
                        anchor: Anchor,
                        margin: (i32, i32, i32, i32),
                        layer: Layer,
                        exclusive_zone: i32,
                        events_transparent: bool| {
            Task::done(DaemonMsg::NewLayerShell {
                settings: NewLayerShellSettings {
                    size: Some(size),
                    exclusive_zone: Some(exclusive_zone),
                    anchor,
                    layer,
                    margin: Some(margin),
                    keyboard_interactivity: KeyboardInteractivity::None,
                    output_option: OutputOption::Active,
                    events_transparent,
                    ..Default::default()
                },
                id,
            })
        };

        let init_tasks = Task::batch([
            mk_spawn(
                dock_id,
                dock.surface_size(),
                dock_anchor(dock.position),
                (0, 0, 0, 0),
                if auto_dock { Layer::Top } else { Layer::Background },
                0,
                false,
            ),
            mk_spawn(
                bar_id,
                BAR_SZ,
                Anchor::Top | Anchor::Left | Anchor::Right,
                (if auto_bar { bar_top_active } else { BAR_HIDDEN_TOP }, 0, 0, 0),
                if auto_bar { Layer::Top } else { Layer::Background },
                if auto_bar { 52 } else { 0 },
                false,
            ),
            Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        refresh_weather_cache_if_stale();
                        let _ = gather_extras(); // primes CPU delta baseline
                        gather_extras()
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::ExtrasLoaded,
            ),
            Self::fetch_config_task(),
            Self::fetch_smart_modes_task(),
            Self::fetch_wave_a_task(),
        ]);

        let mut app = Self {
                ui_cfg,
                shell_cfg: ShellConfig::default(),
                modes: SmartModeSnapshot::default(),
                palette,
                laptop,
                niri,
                audio,
                sysctl,
                tray: TraySnapshot::default(),
                tray_icons: HashMap::new(),
                tray_menu_target: None,
                tray_menu_entries: Vec::new(),
                privacy: PrivacySnapshot::default(),
                updates: UpdatesSnapshot::default(),
                lyrics: LyricsSnapshot::default(),
                lyrics_track_key: String::new(),
                media_pos_at: Instant::now(),
                extras,
                launcher,
                hub,
                power,
                pocket,
                mc,
                dock,
                notify,
                polkit,
                shot,
                shot_preview,
                clip_studio: ClipboardStudioState::new(),
                wall_studio: WallpaperStudioState::new(),
                settings_studio: SettingsStudioState::new(),
                desktop_widgets: DesktopWidgetsState::load(),
                keybinds_studio: KeybindsStudioState::new(),
                emoji_picker: EmojiPickerState::new(),
                eq_pad: EqPadState::new(),
                gamepad: GamepadReader::new(),
                color_picker: None,
                switcher: WindowSwitcherState::new(),
                wheel: RadialWheelState::new(),
                stash: ScratchpadState::load(),
                sys_monitor: SysMonitorState::new(),
                welcome_tour: WelcomeTourState::new(),
                window_mru: Vec::new(),
                transition_fx: TransitionFxState::new(),
                osd,
                bar_id,
                dock_id,
                bar_popup_id: None,
                launcher_id: None,
                hub_id: None,
                power_id: None,
                pocket_id: None,
                mc_id: None,
                notify_id: None,
                polkit_id: None,
                shot_id: None,
                shot_preview_id: None,
                clip_id: None,
                wall_id: None,
                settings_id: None,
                hud_id: None,
                lyrics_hud_id: None,
                desktop_id: None,
                keybinds_id: None,
                emoji_id: None,
                eq_pad_id: None,
                picker_id: None,
                switcher_id: None,
                wheel_id: None,
                stash_id: None,
                sysmon_id: None,
                welcome_id: None,
                transition_id: None,
                osd_id: None,
                last_frame_step: Instant::now() - Duration::from_secs(1),
                launcher_dirty: false,
                hub_dirty: false,
                power_dirty: false,
                pocket_dirty: false,
                scrim_anim: ScrimAnim::new(0.14),
                launcher_vis: false,
                hub_vis: false,
                power_vis: false,
                pocket_vis: false,
                mc_vis: false,
                dock_vis: auto_dock,
                dock_last_region: None,
                notify_vis: false,
                notify_region_h: 0,
                polkit_vis: false,
                shot_vis: false,
                shot_preview_vis: false,
                clip_vis: false,
                wall_vis: false,
                settings_vis: false,
                hud_vis: false,
                hud_edit: HudMoveState::default(),
                lyrics_hud_vis: false,
                desktop_vis: false,
                desktop_edit_layer: false,
                keybinds_vis: false,
                emoji_vis: false,
                eq_pad_vis: false,
                picker_vis: false,
                switcher_vis: false,
                wheel_vis: false,
                stash_vis: false,
                sysmon_vis: false,
                welcome_vis: false,
                transition_vis: false,
                shift_held: false,
                power_opened_at: None,
                osd_vis: false,
                bar_vis: auto_bar,
                bar_popup_anim: PopupAnim::new(0.34, 0.22, 0.14, 1.04),
                media_player_pref: None,
                media_eq_open: false,
                media_eq_tab: 0,
                media_lyrics_open: false,
                shazam_busy: false,
                media_preset_query: String::new(),
                media_preset_cat: PresetCategory::All,
                eq_last_push: Instant::now(),
                spectrum: SpectrumState::default(),
                hub_last_hover_fx: None,
                weather_tab: 0,
                weather_hourly: false,
                cal_month_offset: 0,
                bar_margin_top: if auto_bar { bar_top_active } else { BAR_HIDDEN_TOP },
                bar_y_spring: Spring1D::new(if auto_bar { 1.0 } else { 0.0 }, 290.0, 25.0),
                bar_closing: false,
                bar_spring_ready: auto_bar,
                bar_auto_hidden: false,
                bar_peek_hover: false,
                bar_peek_leave_at: None,
                active_icon_cache: HashMap::new(),
                active_icon: ActiveAppIcon::None,
                album_art_key: None,
                album_art: None,
                album_accent: None,
                audio_env: 0.0,
                osd_seq: 0,
                eq_phase: 0.0,
                launcher_cache: canvas::Cache::default(),
                hub_cache: canvas::Cache::default(),
                power_cache: canvas::Cache::default(),
                pocket_cache: canvas::Cache::default(),
                mc_cache: canvas::Cache::default(),
                osd_cache: canvas::Cache::default(),
        };
        app.refresh_active_icon();
        (app, init_tasks)
    }

    fn namespace() -> String {
        String::from("wibu-shell")
    }

    fn is_visible(&self, id: Id) -> bool {
        (self.launcher_id == Some(id) && self.launcher_vis)
            || (self.hub_id == Some(id) && self.hub_vis)
            || (self.power_id == Some(id) && self.power_vis)
            || (self.pocket_id == Some(id) && self.pocket_vis)
            || (self.mc_id == Some(id) && self.mc_vis)
            || (id == self.dock_id && self.dock_vis)
            || (self.notify_id == Some(id) && self.notify_vis)
            || (self.polkit_id == Some(id) && self.polkit_vis)
            || (self.shot_id == Some(id) && self.shot_vis)
            || (self.shot_preview_id == Some(id) && self.shot_preview_vis)
            || (self.clip_id == Some(id) && self.clip_vis)
            || (self.wall_id == Some(id) && self.wall_vis)
            || (self.settings_id == Some(id) && self.settings_vis)
            || (self.hud_id == Some(id) && self.hud_vis)
            || (self.lyrics_hud_id == Some(id) && self.lyrics_hud_vis)
            || (self.desktop_id == Some(id) && self.desktop_vis)
            || (self.keybinds_id == Some(id) && self.keybinds_vis)
            || (self.emoji_id == Some(id) && self.emoji_vis)
            || (self.eq_pad_id == Some(id) && self.eq_pad_vis)
            || (self.picker_id == Some(id) && self.picker_vis)
            || (self.switcher_id == Some(id) && self.switcher_vis)
            || (self.wheel_id == Some(id) && self.wheel_vis)
            || (self.stash_id == Some(id) && self.stash_vis)
            || (self.sysmon_id == Some(id) && self.sysmon_vis)
            || (self.welcome_id == Some(id) && self.welcome_vis)
            || (self.transition_id == Some(id) && self.transition_vis)
            || (self.osd_id == Some(id) && self.osd_vis)
            || (self.bar_popup_id == Some(id) && self.bar_popup_anim.is_active())
            || (id == self.bar_id && self.bar_vis)
    }

    fn has_any_active_anim(&self) -> bool {
        (self.launcher_vis && self.launcher.has_active_animation())
            || (self.hub_vis && self.hub.has_active_animation())
            || (self.power_vis && self.power.has_active_animation())
            || (self.pocket_vis && self.pocket.has_active_animation())
            || (self.mc_vis && self.mc.has_active_animation())
            || (self.osd_vis && self.osd.has_active_animation())
            || self.scrim_anim.is_animating()
            || !self.bar_y_spring.is_settled()
            || self.bar_closing
            || self.bar_popup_anim.is_animating()
            || (self.dock_vis && self.dock.has_active_animation())
            || (self.notify_vis && self.notify.has_active_animation())
            || (self.polkit_vis && self.polkit.has_active_animation())
            || (self.clip_vis && self.clip_studio.has_active_anim())
            || (self.wall_vis && self.wall_studio.has_active_anim())
            || (self.settings_vis && self.settings_studio.has_active_anim())
            || (self.keybinds_vis && self.keybinds_studio.has_active_anim())
            || (self.emoji_vis && self.emoji_picker.has_active_anim())
            || (self.eq_pad_vis && self.eq_pad.has_active_anim())
            || (self.switcher_vis && self.switcher.has_active_anim())
            || (self.wheel_vis && self.wheel.has_active_anim())
            || (self.stash_vis && self.stash.has_active_anim())
            || (self.sysmon_vis && self.sys_monitor.has_active_anim())
            || (self.welcome_vis && self.welcome_tour.has_active_anim())
            || (self.transition_vis && self.transition_fx.is_active())
            || (self.shot_preview_vis && self.shot_preview.has_active_animation())
    }

    fn subscription(&self) -> Subscription<DaemonMsg> {
        let mut subs = vec![
            Subscription::run(ui_ipc_stream),
            Subscription::run(niri_event_stream),
            Subscription::run(theme_watch_stream),
            iced::window::open_events().map(DaemonMsg::WindowOpened),
            iced::time::every(Duration::from_secs(900)).map(|_| DaemonMsg::RefreshWeather),
        ];

        let has_interactive = self.launcher_vis
            || self.hub_vis
            || self.power_vis
            || self.pocket_vis
            || self.mc_vis
            || self.polkit_vis
            || self.shot_vis
            || self.clip_vis
            || self.wall_vis
            || self.settings_vis
            || self.keybinds_vis
            || self.emoji_vis
            || self.eq_pad_vis
            || self.picker_vis
            || self.switcher_vis
            || self.wheel_vis
            || self.stash_vis
            || self.sysmon_vis
            || self.welcome_vis
            || (self.desktop_vis && self.desktop_widgets.edit_mode)
            || self.bar_popup_anim.is_active()
            || self.dock.has_popup();
        if has_interactive {
            subs.push(iced::event::listen().map(DaemonMsg::IcedEvent));
        }

        // Single unified native VSync animation loop (exact 144 Hz / 60 Hz display refresh, zero judder!).
        if self.has_any_active_anim() {
            subs.push(iced::window::frames().map(DaemonMsg::FrameTick));
            // Passive safety fallback ONLY if compositor pauses frame callbacks while occluded (never interferes with VSync).
            subs.push(iced::time::every(Duration::from_millis(33)).map(|_| DaemonMsg::FallbackTick));
        } else if self.launcher_vis {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| DaemonMsg::MetricsTick));
        }

        if self.eq_pad_vis {
            let poll_ms = if self.gamepad.is_connected() {
                16
            } else {
                1200
            };
            subs.push(
                iced::time::every(Duration::from_millis(poll_ms))
                    .map(|_| DaemonMsg::GamepadTick),
            );
        }

        if self.sysmon_vis {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| DaemonMsg::SysMonTick));
        }

        if self.mc_vis {
            subs.push(Subscription::run(mc_ws_stream));
            if self.mc.has_pending_timers() {
                subs.push(iced::time::every(Duration::from_secs(1)).map(|_| DaemonMsg::McTimerTick));
            }
        }

        if self.dock.timer.any_running() {
            if self.dock.timer.sw_running {
                subs.push(
                    iced::time::every(Duration::from_millis(100))
                        .map(|_| DaemonMsg::DockClockTick(100)),
                );
            } else {
                subs.push(
                    iced::time::every(Duration::from_secs(1))
                        .map(|_| DaemonMsg::DockClockTick(1000)),
                );
            }
        }
        if (self.dock_vis && !self.dock.has_active_animation() && self.dock.has_pending_hide())
            || self.bar_has_pending_hide()
        {
            subs.push(
                iced::time::every(Duration::from_millis(200)).map(|_| DaemonMsg::DockGraceTick),
            );
        }
        if self.pocket_vis && self.pocket.active_call.is_some() && !self.pocket.has_active_animation() {
            subs.push(
                iced::time::every(Duration::from_secs(1)).map(|_| DaemonMsg::PocketCallTick),
            );
        }
        if self.notify_vis && !self.notify.has_active_animation() && self.notify.has_pending_toasts() {
            subs.push(iced::time::every(Duration::from_millis(250)).map(|_| DaemonMsg::NotifyTick));
        }
        // Live PipeWire FFT spectrum runs ONLY while Media Popup, Wibu Pad EQ, OR Desktop Visualizer is visible & playing!
        let desktop_viz_on =
            self.desktop_vis && self.desktop_widgets.is_enabled(WidgetKind::Visualizer);
        if ((self.bar_vis
            && self.bar_popup_anim.is_active()
            && self.bar_popup_anim.visible() == Some(BarPopup::Media))
            || self.eq_pad_vis
            || desktop_viz_on)
            && self.extras.media_playing
        {
            subs.push(Subscription::run(live_spectrum_stream).map(DaemonMsg::SpectrumSample));
        }

        if desktop_viz_on && (self.extras.media_playing || self.desktop_widgets.edit_mode) {
            subs.push(
                iced::time::every(Duration::from_millis(16)).map(|_| DaemonMsg::DesktopVizTick),
            );
        }

        let lyrics_active = self.lyrics_hud_vis
            || (self.desktop_vis && self.desktop_widgets.is_enabled(WidgetKind::Lyrics))
            || (self.bar_popup_anim.is_active()
                && self.bar_popup_anim.visible() == Some(BarPopup::Media)
                && self.media_lyrics_open);
        if lyrics_active && self.extras.media_playing {
            subs.push(
                iced::time::every(Duration::from_millis(250)).map(|_| DaemonMsg::LyricsTick),
            );
        }

        if self.bar_vis
            && self.shell_cfg.clock_seconds
            && (!self.bar_auto_hidden || self.bar_peek_hover || self.bar_y_spring.pos > 0.015)
        {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| DaemonMsg::ClockTick));
        }
        if self.shot_preview_vis && !self.shot_preview.has_active_animation() {
            subs.push(
                iced::time::every(Duration::from_millis(250)).map(|_| DaemonMsg::ShotPreviewTick),
            );
        }

        if self.hub_vis
            || self.bar_vis
            || self.dock_vis
            || self.hud_vis
            || self.lyrics_hud_vis
            || self.desktop_vis
        {
            let hub_secs = if self.hud_vis {
                2
            } else if self.hub_vis {
                3
            } else {
                10
            };
            subs.push(iced::time::every(Duration::from_secs(hub_secs)).map(|_| DaemonMsg::RefreshHub));
            let extras_ms = if self.extras.recording {
                1000
            } else if self.hud_vis {
                2000
            } else if self.hub_vis || self.bar_popup_anim.is_active() {
                2500
            } else {
                4000
            };
            subs.push(
                iced::time::every(Duration::from_millis(extras_ms))
                    .map(|_| DaemonMsg::RefreshExtras),
            );
        }
        if self.bar_vis {
            let wave_popup_open = self.bar_popup_anim.is_active()
                && matches!(
                    self.bar_popup_anim.visible(),
                    Some(BarPopup::Tray | BarPopup::Privacy | BarPopup::Updates)
                );
            let wave_secs = if wave_popup_open { 4 } else { 10 };
            subs.push(
                iced::time::every(Duration::from_secs(wave_secs))
                    .map(|_| DaemonMsg::RefreshWaveA),
            );
        }
        if self.hub_vis && self.hub.tab == HubTab::Net && self.sysctl.bt_scanning {
            subs.push(iced::time::every(Duration::from_millis(1600)).map(|_| DaemonMsg::RefreshSysCtl));
        }
        let bar_eq_needed =
            self.bar_vis && !self.modes.game_active && !self.modes.cinema_active;
        let dock_eq_needed = self.dock_vis && !self.dock.hidden;
        if (bar_eq_needed || dock_eq_needed) && self.extras.media_playing {
            subs.push(iced::time::every(Duration::from_millis(200)).map(|_| DaemonMsg::EqTick));
        }

        Subscription::batch(subs)
    }

    fn refresh_extras_task(&self) -> Task<DaemonMsg> {
        let pref = self.media_player_pref.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || gather_extras_for_player(pref.as_deref()))
                    .await
                    .unwrap_or_default()
            },
            DaemonMsg::ExtrasLoaded,
        )
    }

    fn fetch_wave_a_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| {
                    let tray = match rpc(&Request::TrayList) {
                        Ok(Response::Tray(t)) => t,
                        _ => TraySnapshot::default(),
                    };
                    let priv_s = match rpc(&Request::PrivacyStatus) {
                        Ok(Response::Privacy(p)) => p,
                        _ => PrivacySnapshot::default(),
                    };
                    let upd = match rpc(&Request::UpdatesStatus) {
                        Ok(Response::Updates(u)) => u,
                        _ => UpdatesSnapshot::default(),
                    };
                    (tray, priv_s, upd)
                })
                .await
                .unwrap_or_default()
            },
            |(t, p, u)| DaemonMsg::WaveALoaded(t, p, u),
        )
    }

    fn sync_tray_icon_cache(&mut self) {
        let active_paths: std::collections::HashSet<&str> = self
            .tray
            .items
            .iter()
            .filter_map(|it| it.icon_path.as_deref())
            .collect();
        self.tray_icons.retain(|k, _| active_paths.contains(k.as_str()));
        for it in &self.tray.items {
            if let Some(path) = &it.icon_path
                && !self.tray_icons.contains_key(path)
            {
                let handle = load_app_icon_handle(path);
                if !matches!(handle, ActiveAppIcon::None) {
                    self.tray_icons.insert(path.clone(), handle);
                }
            }
        }
    }

    fn bar_active_top(&self) -> i32 {
        if self.shell_cfg.bar_style == "straight" {
            0
        } else {
            BAR_ACTIVE_TOP
        }
    }

    fn fetch_audio_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::AudioStatus) {
                    Ok(Response::AudioStatus(a)) => a,
                    _ => AudioSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::AudioLoaded,
        )
    }

    fn fetch_sysctl_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::SysControlStatus) {
                    Ok(Response::SysControlStatus(s)) => s,
                    _ => SystemControlSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::SysControlLoaded,
        )
    }

    fn audio_rpc_task(req: Request) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&req) {
                    Ok(Response::AudioStatus(a)) => a,
                    _ => match rpc(&Request::AudioStatus) {
                        Ok(Response::AudioStatus(a)) => a,
                        _ => AudioSnapshot::default(),
                    },
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::AudioLoaded,
        )
    }

    fn sysctl_rpc_task(req: Request) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&req) {
                    Ok(Response::SysControlStatus(s)) => s,
                    _ => match rpc(&Request::SysControlStatus) {
                        Ok(Response::SysControlStatus(s)) => s,
                        _ => SystemControlSnapshot::default(),
                    },
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::SysControlLoaded,
        )
    }

    fn redraw_hub(&mut self) {
        self.hub.redraw(HubData {
            palette: &self.palette,
            laptop: &self.laptop,
            niri: &self.niri,
            extras: &self.extras,
            audio: &self.audio,
            sysctl: &self.sysctl,
            notifs: &self.notify.snapshot,
        });
    }

    fn sync_scrim(&mut self) -> Task<DaemonMsg> {
        let need_scrim = (self.launcher_vis && !self.launcher.is_closing())
            || (self.hub_vis && !self.hub.is_closing())
            || (self.power_vis && !self.power.is_closing())
            || (self.pocket_vis && !self.pocket.is_closing())
            || (self.mc_vis && !self.mc.is_closing());
        self.scrim_anim.set_visible(need_scrim);
        Task::none()
    }

    fn redraw_pocket(&mut self) {
        self.pocket.redraw(PocketData {
            palette: &self.palette,
            laptop: &self.laptop,
            extras: &self.extras,
            sysctl: &self.sysctl,
            audio: &self.audio,
            notifs: &self.notify.snapshot,
            shell_cfg: &self.shell_cfg,
            niri: &self.niri,
        });
    }

    fn handle_pocket_action(&mut self, act: PocketAction) -> Task<DaemonMsg> {
        match act {
            PocketAction::None => Task::none(),
            PocketAction::ClosePhone => {
                if self.pocket_vis && !self.pocket.is_closing() {
                    self.pocket.start_close_animation();
                    self.pocket_cache.clear();
                }
                self.sync_scrim()
            }
            PocketAction::MediaToggle => self.handle_view_action(ViewAction::MediaToggle),
            PocketAction::MediaPrev => self.handle_view_action(ViewAction::MediaPrev),
            PocketAction::MediaNext => self.handle_view_action(ViewAction::MediaNext),
            PocketAction::SetWifi(enabled) => {
                self.sysctl.wifi_enabled = enabled;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::WifiSetEnabled { enabled })
            }
            PocketAction::WifiScan => Self::sysctl_rpc_task(Request::WifiScan),
            PocketAction::WifiConnect(ssid) => {
                self.sysctl.wifi_ssid = ssid.clone();
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::WifiConnect {
                    ssid,
                    password: None,
                })
            }
            PocketAction::WifiDisconnect => {
                self.sysctl.wifi_ssid.clear();
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::WifiDisconnect)
            }
            PocketAction::SetBt(enabled) => {
                self.sysctl.bt_enabled = enabled;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::BtSetEnabled { enabled })
            }
            PocketAction::BtScan(enabled) => {
                self.sysctl.bt_scanning = enabled;
                if enabled {
                    self.sysctl.bt_enabled = true;
                }
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::BtScan { enabled })
            }
            PocketAction::BtToggleDevice { mac, connect } => {
                if let Some(d) = self.sysctl.bt_devices.iter_mut().find(|d| d.mac == mac) {
                    d.connected = connect;
                }
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::BtToggleDevice { mac, connect })
            }
            PocketAction::SetAirplane(enabled) => {
                self.sysctl.airplane_on = enabled;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::AirplaneSet { enabled })
            }
            PocketAction::SetNightLight(enabled) => {
                let temp = if self.sysctl.night_light_temp >= 6500
                    || self.sysctl.night_light_temp == 0
                {
                    4200
                } else {
                    self.sysctl.night_light_temp
                };
                self.sysctl.night_light_on = enabled;
                self.sysctl.night_light_temp = temp;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::NightLightSet {
                    enabled,
                    temp_k: temp,
                })
            }
            PocketAction::SetCaffeine(enabled) => {
                self.sysctl.caffeine_on = enabled;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::CaffeineSet { enabled })
            }
            PocketAction::SetBrightness(pct) => {
                self.laptop.backlight.percent = i64::from(pct);
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetBrightness { percent: pct });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            PocketAction::SetVolume(pct) => {
                self.extras.volume_pct = pct;
                self.extras.volume_muted = pct == 0;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                let pct_str = format!("{pct}%");
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let _ = Command::new("wpctl")
                                .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &pct_str])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            PocketAction::ToggleMute => {
                self.extras.volume_muted = !self.extras.volume_muted;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("wpctl")
                                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            PocketAction::ToggleMicMute => {
                let t = self.handle_view_action(ViewAction::ToggleMic);
                self.audio.source_muted = self.extras.mic_muted;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                t
            }
            PocketAction::SetPowerMode(mode) => {
                let t = self.handle_view_action(ViewAction::SetPowerMode(mode));
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                t
            }
            PocketAction::SetFanMode(mode) => {
                let t = self.handle_view_action(ViewAction::SetFanMode(mode));
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                t
            }
            PocketAction::ToggleFnLock => {
                let t = self.handle_view_action(ViewAction::ToggleFnLock);
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                t
            }
            PocketAction::ToggleDnd => self.handle_view_action(ViewAction::NotifyToggleDnd),
            PocketAction::DismissNotif(id) => {
                self.handle_view_action(ViewAction::NotifyDismiss(id))
            }
            PocketAction::ClearNotifs => self.handle_view_action(ViewAction::NotifyClear),
            PocketAction::SetThemeMode(mode) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.theme_mode = mode.clone();
                self.apply_shell_config(cfg.clone());
                let preset = self.shell_cfg.theme_preset.clone();
                let custom_colors = if preset == "custom" {
                    Some(self.shell_cfg.custom_palette.clone())
                } else {
                    None
                };
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Task::batch([
                    Self::save_config_task(cfg),
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset,
                                    mode,
                                    custom_colors,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    ),
                ])
            }
            PocketAction::SetBarStyle(style) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.bar_style = style;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::SetDockPosition(pos) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.dock_position = pos;
                let moved = self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                let save = Self::save_config_task(cfg);
                if moved {
                    Task::batch([save, self.reposition_dock_surface()])
                } else {
                    save
                }
            }
            PocketAction::ToggleAutoBar => {
                let mut cfg = self.shell_cfg.clone();
                cfg.auto_show_bar = !cfg.auto_show_bar;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::ToggleAutoDock => {
                let mut cfg = self.shell_cfg.clone();
                cfg.auto_show_dock = !cfg.auto_show_dock;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::ToggleClock24h => {
                let mut cfg = self.shell_cfg.clone();
                cfg.clock_24h = !cfg.clock_24h;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::ToggleClockSec => {
                let mut cfg = self.shell_cfg.clone();
                cfg.clock_seconds = !cfg.clock_seconds;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::SetLockStyle(style) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.lock_style = style;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::ToggleDesktopWidgets => {
                let mut cfg = self.shell_cfg.clone();
                cfg.desktop_widgets_enabled = !cfg.desktop_widgets_enabled;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Task::batch([
                    Self::save_config_task(cfg),
                    self.sync_desktop_widgets_surface(),
                ])
            }
            PocketAction::ToggleUpdatesAur => {
                let mut cfg = self.shell_cfg.clone();
                cfg.updates_check_aur = !cfg.updates_check_aur;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::TakeScreenshot => {
                let hide = self.hide_pocket();
                let trigger = Task::perform(
                    async {
                        tokio::time::sleep(Duration::from_millis(120)).await;
                    },
                    |()| {
                        DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "screenshot".into(),
                            title: None,
                            value: None,
                        })
                    },
                );
                Task::batch([hide, trigger])
            }
            PocketAction::OpenPanel(panel) => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: panel.into(),
                title: None,
                value: None,
            })),
            PocketAction::ReloadNiri => Task::perform(
                async {
                    let _ = tokio::task::spawn_blocking(|| {
                        let _ = Command::new("niri")
                            .args(["msg", "action", "load-config-file"])
                            .status();
                    })
                    .await;
                },
                |()| DaemonMsg::Noop,
            ),
            PocketAction::LockDesktop => {
                let hide = self.hide_pocket();
                run_power_action(crate::PowerAction::Lock);
                hide
            }
        }
    }

    /// Smoothly closes any competing overlay/popup so two panels never overlap awkwardly.
    fn close_competing_overlays(&mut self, keep: &'static str) -> Task<DaemonMsg> {
        let now = Instant::now();
        if keep != "launcher" && self.launcher_vis && !self.launcher.is_closing() {
            self.launcher.start_close_animation();
            self.launcher_cache.clear();
        }
        if keep != "hub" && self.hub_vis && !self.hub.is_closing() {
            self.hub.start_close_animation();
            self.hub_cache.clear();
        }
        if keep != "power" && self.power_vis && !self.power.is_closing() {
            self.power.start_close_animation();
            self.power_cache.clear();
        }
        if keep != "pocket" && self.pocket_vis && !self.pocket.is_closing() {
            self.pocket.start_close_animation();
            self.pocket_cache.clear();
        }
        if keep != "mc" && self.mc_vis && !self.mc.is_closing() {
            self.mc.start_close_animation(&self.palette);
            self.mc_cache.clear();
        }
        if keep != "bar_popup" && self.bar_popup_anim.is_open_or_opening() {
            self.bar_popup_anim.close(now);
        }
        if keep != "dock_popup" && self.dock.popup_anim.is_open_or_opening() {
            self.dock.close_popup_smooth();
        }
        if keep != "clipboard" && self.clip_vis && !self.clip_studio.is_closing() {
            self.clip_studio.start_close();
        }
        if keep != "wallpapers" && self.wall_vis && !self.wall_studio.is_closing() {
            self.wall_studio.start_close();
        }
        if keep != "settings" && self.settings_vis && !self.settings_studio.is_closing() {
            self.settings_studio.start_close();
        }
        if keep != "keybinds" && self.keybinds_vis && !self.keybinds_studio.is_closing() {
            self.keybinds_studio.start_close();
        }
        if keep != "emoji" && self.emoji_vis && !self.emoji_picker.is_closing() {
            self.emoji_picker.start_close();
        }
        if keep != "eqpad" && self.eq_pad_vis && !self.eq_pad.is_closing() {
            self.eq_pad.start_close();
        }
        if keep != "switcher" && self.switcher_vis && !self.switcher.is_closing() {
            self.switcher.start_close();
        }
        if keep != "wheel" && self.wheel_vis && !self.wheel.is_closing() {
            self.wheel.start_close();
        }
        if keep != "stash" && self.stash_vis && !self.stash.is_closing() {
            self.stash.start_close();
        }
        if keep != "monitor" && self.sysmon_vis && !self.sys_monitor.is_closing() {
            self.sys_monitor.start_close();
        }
        if keep != "welcome" && self.welcome_vis && !self.welcome_tour.is_closing() {
            self.welcome_tour.start_close();
        }
        if keep != "picker" && self.picker_vis {
            let _ = self.hide_picker();
        }
        self.sync_scrim()
    }

    fn fetch_bar_popup_data(&self, target: BarPopup) -> Task<DaemonMsg> {
        match target {
            BarPopup::Notifications => Self::fetch_notifications_task(),
            BarPopup::Media => Task::batch([self.refresh_extras_task(), Self::fetch_audio_task()]),
            BarPopup::Workspaces => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| match rpc(&Request::NiriSnapshot) {
                        Ok(Response::NiriSnapshot(n)) => Some(n),
                        _ => None,
                    })
                    .await
                    .ok()
                    .flatten()
                },
                |opt| match opt {
                    Some(n) => DaemonMsg::NiriLoaded(n),
                    None => DaemonMsg::Noop,
                },
            ),
            BarPopup::Weather => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        refresh_weather_cache_if_stale();
                        gather_extras()
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::ExtrasLoaded,
            ),
            BarPopup::Tray | BarPopup::Privacy | BarPopup::Updates => Self::fetch_wave_a_task(),
            BarPopup::None => Task::none(),
            _ => self.refresh_extras_task(),
        }
    }

    fn shrink_bar_to_strip(&mut self) -> Task<DaemonMsg> {
        if self.bar_auto_hidden && !self.bar_peek_hover {
            self.bar_peek_leave_at = Some(Instant::now() + Duration::from_millis(350));
        }
        close_overlay(&mut self.bar_popup_id)
    }

    fn expand_bar_for_popup(&mut self) -> Task<DaemonMsg> {
        if self.bar_popup_id.is_some() {
            return Task::none();
        }
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, task) = spawn_overlay(
            (BAR_SZ.0, BAR_POPUP_H.saturating_sub(56)),
            full_anchor,
            (60, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::OnDemand,
            false,
        );
        self.bar_popup_id = Some(id);
        task
    }

    fn hide_launcher(&mut self) -> Task<DaemonMsg> {
        self.launcher_vis = false;
        self.launcher_dirty = false;
        self.launcher.frame_pixels = std::sync::Arc::new(Vec::new());
        self.launcher_cache.clear();
        Task::batch([close_overlay(&mut self.launcher_id), self.sync_scrim()])
    }

    fn hide_hub(&mut self) -> Task<DaemonMsg> {
        self.hub_vis = false;
        self.hub_dirty = false;
        self.hub.frame_pixels = std::sync::Arc::new(Vec::new());
        self.hub_cache.clear();
        Task::batch([close_overlay(&mut self.hub_id), self.sync_scrim()])
    }

    fn hide_power(&mut self) -> Task<DaemonMsg> {
        self.power_vis = false;
        self.power_dirty = false;
        self.power_opened_at = None;
        self.power.frame_pixels = std::sync::Arc::new(Vec::new());
        self.power_cache.clear();
        Task::batch([close_overlay(&mut self.power_id), self.sync_scrim()])
    }

    fn hide_pocket(&mut self) -> Task<DaemonMsg> {
        self.pocket_vis = false;
        self.pocket_dirty = false;
        self.pocket.frame_pixels = std::sync::Arc::new(Vec::new());
        self.pocket_cache.clear();
        Task::batch([close_overlay(&mut self.pocket_id), self.sync_scrim()])
    }

    fn hide_mc(&mut self) -> Task<DaemonMsg> {
        self.mc_vis = false;
        self.mc.ws_connected = false;
        self.mc_cache.clear();
        Task::batch([close_overlay(&mut self.mc_id), self.sync_scrim()])
    }

    fn dock_has_media(&self) -> bool {
        !self.extras.media_title.trim().is_empty()
    }

    fn sync_dock_input_region(&mut self, force: bool) -> Task<DaemonMsg> {
        if !self.dock_vis {
            if force || self.dock_last_region != Some((0, 0, 0, 0)) {
                self.dock_last_region = Some((0, 0, 0, 0));
                return Task::done(DaemonMsg::SetInputRegion {
                    id: self.dock_id,
                    callback: empty_region(),
                });
            }
            return Task::none();
        }
        let rect = self.dock.desired_input_rect(self.dock_has_media());
        if !force && self.dock_last_region == Some(rect) {
            return Task::none();
        }
        self.dock_last_region = Some(rect);
        Task::done(DaemonMsg::SetInputRegion {
            id: self.dock_id,
            callback: rect_region(rect.0, rect.1, rect.2, rect.3),
        })
    }

    fn hide_dock(&mut self) -> Task<DaemonMsg> {
        self.dock_vis = false;
        self.dock_last_region = Some((0, 0, 0, 0));
        self.dock.close_popup();
        Task::batch([
            Task::done(DaemonMsg::SizeChange {
                id: self.dock_id,
                size: self.dock.position.base_size(),
            }),
            park_surface(self.dock_id, 0, Some((0, 0, 0, 0)), true),
        ])
    }

    fn sync_dock_popup_surface(&mut self) -> Task<DaemonMsg> {
        let sz = self.dock.surface_size();
        let has_popup = self.dock.has_popup();
        let kbd = if has_popup {
            KeyboardInteractivity::OnDemand
        } else {
            KeyboardInteractivity::None
        };
        let region_task = self.sync_dock_input_region(true);
        Task::batch([
            Task::done(DaemonMsg::KeyboardInteractivityChange {
                id: self.dock_id,
                keyboard_interactivity: kbd,
            }),
            Task::done(DaemonMsg::SizeChange {
                id: self.dock_id,
                size: sz,
            }),
            region_task,
        ])
    }

    fn reposition_dock_surface(&mut self) -> Task<DaemonMsg> {
        let sz = self.dock.surface_size();
        let ez = self.dock.exclusive_zone(self.dock_vis);
        let region_task = self.sync_dock_input_region(true);
        Task::batch([
            Task::done(DaemonMsg::AnchorChange {
                id: self.dock_id,
                anchor: dock_anchor(self.dock.position),
            }),
            Task::done(DaemonMsg::SizeChange {
                id: self.dock_id,
                size: sz,
            }),
            Task::done(DaemonMsg::ExclusiveZoneChange {
                id: self.dock_id,
                zone_size: ez,
            }),
            Task::done(DaemonMsg::MarginChange {
                id: self.dock_id,
                margin: (0, 0, 0, 0),
            }),
            region_task,
        ])
    }

    fn fetch_cliphist_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(load_cliphist_sync)
                    .await
                    .unwrap_or(Err(()))
            },
            DaemonMsg::ClipLoaded,
        )
    }

    fn send_toast_bg(summary: String, body: String) {
        std::thread::spawn(move || {
            let _ = rpc(&Request::NotifySend {
                app_name: "Wibu-Shell".into(),
                summary,
                body,
                urgency: 1,
                expire_ms: 4200,
            });
        });
    }

    fn hide_notify(&mut self) -> Task<DaemonMsg> {
        self.notify_vis = false;
        self.notify_region_h = 0;
        close_overlay(&mut self.notify_id)
    }

    fn hide_polkit(&mut self) -> Task<DaemonMsg> {
        self.polkit_vis = false;
        self.polkit.set_prompt(None);
        close_overlay(&mut self.polkit_id)
    }

    fn hide_shot(&mut self) -> Task<DaemonMsg> {
        self.shot_vis = false;
        self.shot.clear();
        close_overlay(&mut self.shot_id)
    }

    fn hide_clipboard(&mut self) -> Task<DaemonMsg> {
        self.clip_vis = false;
        self.clip_studio.free_thumbs();
        close_overlay(&mut self.clip_id)
    }

    fn fetch_clipboard_studio_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::ClipList) {
                    Ok(Response::Clipboard(snap)) => snap,
                    _ => ClipboardSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::ClipSnapshotLoaded,
        )
    }

    fn toggle_clipboard_studio(&mut self) -> Task<DaemonMsg> {
        if self.clip_vis {
            if !self.clip_studio.is_closing() {
                self.clip_studio.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("clipboard");
        self.clip_vis = true;
        self.clip_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.clip_id = Some(id);
        Task::batch([
            close_others,
            show,
            focus(WidgetId::new(CLIP_SEARCH_ID)),
            Self::fetch_clipboard_studio_task(),
        ])
    }

    fn hide_wallpapers(&mut self) -> Task<DaemonMsg> {
        self.wall_vis = false;
        self.wall_studio.free_thumbs();
        close_overlay(&mut self.wall_id)
    }

    fn fetch_wallpapers_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::WallpaperList) {
                    Ok(Response::Wallpapers(w)) => w,
                    _ => WallpaperStudioSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::WallpapersLoaded,
        )
    }

    fn toggle_wallpapers(&mut self) -> Task<DaemonMsg> {
        self.toggle_wallpapers_tab(None)
    }

    fn fetch_wallhaven_task(&mut self) -> Task<DaemonMsg> {
        self.wall_studio.wallhaven_busy = true;
        let query = self.wall_studio.wallhaven_query.clone();
        let sort = self.wall_studio.wallhaven_sort.clone();
        let category = self.wall_studio.wallhaven_category.clone();
        let page = self.wall_studio.wallhaven_page.max(1);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&Request::WallhavenSearch {
                    query,
                    sort,
                    category,
                    page,
                }) {
                    Ok(Response::Wallhaven(res)) => res,
                    Ok(Response::Error { message }) => WallhavenSearchResult {
                        error: message,
                        ..Default::default()
                    },
                    _ => WallhavenSearchResult {
                        error: "Daemon tidak merespons Wallhaven".into(),
                        ..Default::default()
                    },
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::WallhavenLoaded,
        )
    }

    fn toggle_wallpapers_tab(&mut self, initial_tab: Option<WallStudioTab>) -> Task<DaemonMsg> {
        self.wall_studio.sync_from_config(
            &self.shell_cfg.theme_preset,
            &self.shell_cfg.theme_mode,
            &self.shell_cfg.custom_palette,
        );
        if self.wall_vis {
            if let Some(tab) = initial_tab
                && tab != self.wall_studio.tab
            {
                self.wall_studio.tab = tab;
                self.wall_studio.status_override = None;
                let mut tasks = Vec::new();
                if tab == WallStudioTab::Wallhaven {
                    tasks.push(focus(WidgetId::new(WALLHAVEN_SEARCH_ID)));
                    if self.wall_studio.wallhaven.items.is_empty() {
                        tasks.push(self.fetch_wallhaven_task());
                    }
                }
                return Task::batch(tasks);
            }
            if !self.wall_studio.is_closing() {
                self.wall_studio.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("wallpapers");
        self.wall_vis = true;
        if let Some(tab) = initial_tab {
            self.wall_studio.tab = tab;
        }
        self.wall_studio.status_override = None;
        self.wall_studio.busy = true;
        self.wall_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::OnDemand,
            false,
        );
        self.wall_id = Some(id);
        let mut tasks = vec![close_others, show, Self::fetch_wallpapers_task()];
        if self.wall_studio.tab == WallStudioTab::Wallhaven {
            tasks.push(focus(WidgetId::new(WALLHAVEN_SEARCH_ID)));
            if self.wall_studio.wallhaven.items.is_empty() {
                tasks.push(self.fetch_wallhaven_task());
            }
        }
        Task::batch(tasks)
    }

    fn current_media_pos_ms(&self) -> i64 {
        let base = (self.extras.media_pos_secs as i64) * 1000;
        let drift = if self.extras.media_playing {
            self.media_pos_at.elapsed().as_millis().min(4500) as i64
        } else {
            0
        };
        (base + drift + i64::from(self.lyrics.offset_ms)).max(0)
    }

    fn maybe_fetch_lyrics(&mut self, force: bool) -> Task<DaemonMsg> {
        let title = self.extras.media_title.trim().to_string();
        let artist = self.extras.media_artist.trim().to_string();
        if title.is_empty() {
            self.lyrics_track_key.clear();
            self.lyrics = LyricsSnapshot::default();
            return Task::none();
        }
        let key = format!("{artist}||{title}");
        if !force && key == self.lyrics_track_key {
            return Task::none();
        }
        self.lyrics_track_key = key;
        self.lyrics.artist = artist.clone();
        self.lyrics.title = title.clone();
        self.lyrics.state = "loading".into();
        let duration_secs = self.extras.media_len_secs;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&Request::LyricsFetch {
                    artist,
                    title,
                    album: String::new(),
                    duration_secs,
                    force,
                }) {
                    Ok(Response::Lyrics(snap)) => snap,
                    _ => LyricsSnapshot {
                        state: "not_found".into(),
                        ..Default::default()
                    },
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::LyricsLoaded,
        )
    }

    fn set_lyrics_hud_visible(&mut self, visible: bool) -> Task<DaemonMsg> {
        if visible == self.lyrics_hud_vis {
            return Task::none();
        }
        self.lyrics_hud_vis = visible;
        if visible {
            let (id, show) = spawn_overlay(
                LYRICS_HUD_SZ,
                Anchor::Bottom,
                (0, 0, 24, 0),
                Layer::Top,
                KeyboardInteractivity::None,
                true,
            );
            self.lyrics_hud_id = Some(id);
            let lyr = self.maybe_fetch_lyrics(false);
            Task::batch([show, self.refresh_extras_task(), lyr])
        } else {
            close_overlay(&mut self.lyrics_hud_id)
        }
    }

    fn active_workspace_has_windows(&self) -> bool {
        let active_ws_id = self
            .niri
            .workspaces
            .iter()
            .find(|w| w.is_focused || w.is_active)
            .map(|w| w.id);
        match active_ws_id {
            Some(ws_id) => self
                .niri
                .windows
                .iter()
                .any(|win| win.workspace_id == Some(ws_id)),
            None => !self.niri.windows.is_empty(),
        }
    }

    fn sync_desktop_widgets_surface(&mut self) -> Task<DaemonMsg> {
        let want_edit = self.desktop_widgets.edit_mode;
        let want_vis = want_edit
            || (self.shell_cfg.desktop_widgets_enabled
                && (!self.shell_cfg.desktop_auto_suspend || !self.active_workspace_has_windows()));

        if !want_vis {
            self.desktop_vis = false;
            self.desktop_edit_layer = false;
            return close_overlay(&mut self.desktop_id);
        }

        let target_layer = if want_edit {
            Layer::Overlay
        } else {
            Layer::Bottom
        };
        let target_kbd = if want_edit {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::OnDemand
        };

        if !self.desktop_vis || self.desktop_id.is_none() {
            self.desktop_vis = true;
            self.desktop_edit_layer = want_edit;
            let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
            let (id, spawn) = spawn_overlay(
                DESKTOP_SZ,
                full_anchor,
                (0, 0, 0, 0),
                target_layer,
                target_kbd,
                false,
            );
            self.desktop_id = Some(id);
            let mut tasks = vec![spawn];
            if self.desktop_widgets.is_enabled(WidgetKind::Lyrics) {
                tasks.push(self.maybe_fetch_lyrics(false));
            }
            return Task::batch(tasks);
        }

        if self.desktop_edit_layer != want_edit {
            self.desktop_edit_layer = want_edit;
            if let Some(id) = self.desktop_id {
                return Task::batch([
                    Task::done(DaemonMsg::LayerChange {
                        id,
                        layer: target_layer,
                    }),
                    Task::done(DaemonMsg::KeyboardInteractivityChange {
                        id,
                        keyboard_interactivity: target_kbd,
                    }),
                ]);
            }
        }
        Task::none()
    }

    fn hide_settings(&mut self) -> Task<DaemonMsg> {
        self.settings_vis = false;
        close_overlay(&mut self.settings_id)
    }

    fn hide_keybinds(&mut self) -> Task<DaemonMsg> {
        self.keybinds_vis = false;
        close_overlay(&mut self.keybinds_id)
    }

    fn toggle_keybinds(&mut self) -> Task<DaemonMsg> {
        if self.keybinds_vis {
            if !self.keybinds_studio.is_closing() {
                self.keybinds_studio.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("keybinds");
        self.keybinds_vis = true;
        self.keybinds_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.keybinds_id = Some(id);
        Task::batch([close_others, show, focus(WidgetId::new(KEYBINDS_SEARCH_ID))])
    }

    fn hide_emoji(&mut self) -> Task<DaemonMsg> {
        self.emoji_vis = false;
        close_overlay(&mut self.emoji_id)
    }

    fn hide_eq_pad(&mut self) -> Task<DaemonMsg> {
        self.eq_pad_vis = false;
        self.eq_pad.gamepad_connected = false;
        self.gamepad.disconnect();
        close_overlay(&mut self.eq_pad_id)
    }

    fn hide_picker(&mut self) -> Task<DaemonMsg> {
        self.picker_vis = false;
        self.color_picker = None;
        close_overlay(&mut self.picker_id)
    }

    fn open_picker(&mut self) -> Task<DaemonMsg> {
        if self.picker_vis {
            return self.hide_picker();
        }
        let close_others = self.close_competing_overlays("picker");
        Task::batch([
            close_others,
            Task::perform(
                async {
                    tokio::task::spawn_blocking(capture_focused_monitor)
                        .await
                        .ok()
                        .flatten()
                },
                DaemonMsg::PickerCaptured,
            ),
        ])
    }

    fn hide_stash(&mut self) -> Task<DaemonMsg> {
        self.stash_vis = false;
        close_overlay(&mut self.stash_id)
    }

    fn toggle_stash(&mut self) -> Task<DaemonMsg> {
        if self.stash_vis && !self.stash.is_closing() {
            self.stash.start_close();
            return Task::none();
        }
        let close_others = self.close_competing_overlays("stash");
        self.stash.prune_closed_windows(&self.niri);
        self.stash_vis = true;
        self.stash.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.stash_id = Some(id);
        let refresh = Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::NiriSnapshot) {
                    Ok(Response::NiriSnapshot(n)) => Some(n),
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            },
            |opt| match opt {
                Some(n) => DaemonMsg::NiriLoaded(n),
                None => DaemonMsg::Noop,
            },
        );
        Task::batch([close_others, show, refresh])
    }

    fn hide_wheel(&mut self) -> Task<DaemonMsg> {
        self.wheel_vis = false;
        close_overlay(&mut self.wheel_id)
    }

    fn toggle_wheel(&mut self) -> Task<DaemonMsg> {
        if self.wheel_vis && !self.wheel.is_closing() {
            self.wheel.start_close();
            return Task::none();
        }
        let close_others = self.close_competing_overlays("wheel");
        self.wheel_vis = true;
        self.wheel.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.wheel_id = Some(id);
        Task::batch([close_others, show])
    }

    fn hide_switcher(&mut self) -> Task<DaemonMsg> {
        self.switcher_vis = false;
        close_overlay(&mut self.switcher_id)
    }

    fn toggle_switcher(&mut self, prev: bool) -> Task<DaemonMsg> {
        if self.switcher_vis && !self.switcher.is_closing() {
            self.switcher.step(if prev { -1 } else { 1 });
            return Task::none();
        }
        let close_others = self.close_competing_overlays("switcher");
        self.switcher
            .sync_windows(&self.niri, &self.window_mru, &self.launcher.apps, true);
        if prev && self.switcher.entries.len() > 1 {
            self.switcher.selected = self.switcher.entries.len() - 1;
        }
        self.switcher_vis = true;
        self.switcher.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.switcher_id = Some(id);
        let refresh_niri = Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::NiriSnapshot) {
                    Ok(Response::NiriSnapshot(n)) => Some(n),
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            },
            |opt| match opt {
                Some(n) => DaemonMsg::NiriLoaded(n),
                None => DaemonMsg::Noop,
            },
        );
        Task::batch([close_others, show, refresh_niri])
    }

    fn hide_sysmon(&mut self) -> Task<DaemonMsg> {
        self.sysmon_vis = false;
        close_overlay(&mut self.sysmon_id)
    }

    fn hide_welcome(&mut self) -> Task<DaemonMsg> {
        self.welcome_vis = false;
        close_overlay(&mut self.welcome_id)
    }

    fn toggle_welcome(&mut self) -> Task<DaemonMsg> {
        if self.welcome_vis {
            if !self.welcome_tour.is_closing() {
                self.welcome_tour.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("welcome");
        self.welcome_vis = true;
        self.welcome_tour.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.welcome_id = Some(id);
        Task::batch([close_others, show])
    }

    fn toggle_sysmon(&mut self) -> Task<DaemonMsg> {
        if self.sysmon_vis {
            if !self.sys_monitor.is_closing() {
                self.sys_monitor.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("monitor");
        self.sysmon_vis = true;
        self.sys_monitor.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.sysmon_id = Some(id);
        Task::batch([close_others, show, Self::fetch_sysmon_task()])
    }

    fn fetch_sysmon_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::SysMonitorStatus) {
                    Ok(Response::SysMonitor(s)) => Some(s),
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            },
            |opt| match opt {
                Some(s) => DaemonMsg::SysMonLoaded(s),
                None => DaemonMsg::Noop,
            },
        )
    }

    fn fetch_outputs_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::NiriOutputs) {
                    Ok(Response::NiriOutputs { outputs }) => Ok(outputs),
                    Ok(Response::Error { message }) => Err(message),
                    Err(e) => Err(e),
                    _ => Err("Respons Niri outputs tidak valid".into()),
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            |res| DaemonMsg::OutputsLoaded(res, None),
        )
    }

    fn record_window_mru(&mut self) {
        self.window_mru
            .retain(|id| self.niri.windows.iter().any(|w| w.id == *id));
        if let Some(foc) = self.niri.windows.iter().find(|w| w.is_focused) {
            self.window_mru.retain(|&id| id != foc.id);
            self.window_mru.insert(0, foc.id);
        }
    }

    fn toggle_eq_pad(&mut self) -> Task<DaemonMsg> {
        if self.eq_pad_vis {
            if !self.eq_pad.is_closing() {
                self.eq_pad.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("eqpad");
        self.eq_pad_vis = true;
        self.eq_pad.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.eq_pad_id = Some(id);
        Task::batch([close_others, show, Self::fetch_audio_task(), self.refresh_extras_task()])
    }

    fn hide_transition(&mut self) -> Task<DaemonMsg> {
        self.transition_vis = false;
        close_overlay(&mut self.transition_id)
    }

    fn trigger_transition(&mut self, style_override: Option<&str>) -> Task<DaemonMsg> {
        let style_str = style_override.unwrap_or(&self.shell_cfg.transition_style);
        let style = TransitionStyle::from_str_lossy(style_str);
        if !self.transition_fx.trigger(style) {
            return Task::none();
        }
        if self.transition_vis && self.transition_id.is_some() {
            return Task::none();
        }
        self.transition_vis = true;
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            TRANSITION_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::None,
            true,
        );
        self.transition_id = Some(id);
        show
    }

    fn toggle_emoji(&mut self) -> Task<DaemonMsg> {
        if self.emoji_vis {
            if !self.emoji_picker.is_closing() {
                self.emoji_picker.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("emoji");
        self.emoji_vis = true;
        self.emoji_picker.auto_paste = self.shell_cfg.clip_auto_paste;
        self.emoji_picker.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        self.emoji_id = Some(id);
        Task::batch([close_others, show, focus(WidgetId::new(EMOJI_SEARCH_ID))])
    }

    fn open_dock_files_popup(&mut self, tab: FilesTab) -> Task<DaemonMsg> {
        self.dock.files_tab = tab;
        self.dock.refresh_quick_files();
        let mut tasks = vec![self.close_competing_overlays("dock_popup")];
        if !self.dock_vis {
            self.dock_vis = true;
            self.dock.rebuild_items(&self.launcher.apps, &self.niri);
            self.dock.set_popup(DockPopup::Files);
            let sz = self.dock.surface_size();
            let ez = self.dock.exclusive_zone(true);
            tasks.push(show_surface(
                self.dock_id,
                Layer::Top,
                KeyboardInteractivity::OnDemand,
                sz,
                ez,
                (0, 0, 0, 0),
                false,
            ));
            tasks.push(self.sync_dock_input_region(true));
        } else {
            self.dock.set_popup(DockPopup::Files);
            tasks.push(self.sync_dock_popup_surface());
        }
        Task::batch(tasks)
    }

    fn fetch_config_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::ConfigGet) {
                    Ok(Response::Config(c)) => c,
                    _ => ShellConfig::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::ConfigLoaded,
        )
    }

    fn save_config_task(cfg: ShellConfig) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&Request::ConfigSave(cfg.clone())) {
                    Ok(Response::Config(saved)) => saved,
                    _ => cfg,
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::ConfigLoaded,
        )
    }

    fn fetch_smart_modes_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::SmartModeStatus) {
                    Ok(Response::SmartMode(m)) => m,
                    _ => SmartModeSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::SmartModeLoaded,
        )
    }

    fn set_smart_mode_task(
        cinema: Option<bool>,
        game: Option<bool>,
        hud: Option<bool>,
    ) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    match rpc(&Request::SmartModeSet { cinema, game, hud }) {
                        Ok(Response::SmartMode(m)) => m,
                        _ => SmartModeSnapshot::default(),
                    }
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::SmartModeLoaded,
        )
    }

    fn toggle_settings(&mut self) -> Task<DaemonMsg> {
        if self.settings_vis {
            if !self.settings_studio.is_closing() {
                self.settings_studio.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("settings");
        self.settings_vis = true;
        self.settings_studio.config = self.shell_cfg.clone();
        self.settings_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::OnDemand,
            false,
        );
        self.settings_id = Some(id);
        Task::batch([
            close_others,
            show,
            Self::fetch_config_task(),
            Self::fetch_smart_modes_task(),
        ])
    }

    fn set_hud_visible(&mut self, visible: bool) -> Task<DaemonMsg> {
        if visible == self.hud_vis && !self.hud_edit.edit_mode {
            return Task::none();
        }
        self.hud_vis = visible;
        if visible {
            self.hud_edit.edit_mode = false;
            self.hud_edit.end_drag();
            let (hx, hy) = resolve_hud_pos(self.shell_cfg.hud_x, self.shell_cfg.hud_y);
            self.hud_edit.x = hx;
            self.hud_edit.y = hy;
            let close_old = close_overlay(&mut self.hud_id);
            let (id, show) = spawn_overlay(
                HUD_SZ,
                Anchor::Top | Anchor::Left,
                (hy, 0, 0, hx),
                Layer::Overlay,
                KeyboardInteractivity::None,
                true,
            );
            self.hud_id = Some(id);
            Task::batch([close_old, show, self.refresh_extras_task(), Self::fetch_smart_modes_task()])
        } else {
            self.hud_edit.edit_mode = false;
            self.hud_edit.end_drag();
            close_overlay(&mut self.hud_id)
        }
    }

    fn reposition_hud_surface(&mut self) -> Task<DaemonMsg> {
        if !self.hud_vis || self.hud_edit.edit_mode {
            return Task::none();
        }
        let Some(id) = self.hud_id else {
            return Task::none();
        };
        let (hx, hy) = resolve_hud_pos(self.shell_cfg.hud_x, self.shell_cfg.hud_y);
        self.hud_edit.x = hx;
        self.hud_edit.y = hy;
        Task::done(DaemonMsg::MarginChange {
            id,
            margin: (hy, 0, 0, hx),
        })
    }

    fn set_hud_edit_mode(&mut self, enable: bool) -> Task<DaemonMsg> {
        if enable {
            let close_others = self.close_competing_overlays("hud_move");
            let close_old = close_overlay(&mut self.hud_id);
            let (hx, hy) = resolve_hud_pos(self.shell_cfg.hud_x, self.shell_cfg.hud_y);
            self.hud_edit.x = hx;
            self.hud_edit.y = hy;
            self.hud_edit.edit_mode = true;
            self.hud_edit.end_drag();
            self.hud_vis = true;
            let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
            let (id, show) = spawn_overlay(
                SCRIM_SZ,
                full_anchor,
                (0, 0, 0, 0),
                Layer::Overlay,
                KeyboardInteractivity::OnDemand,
                false,
            );
            self.hud_id = Some(id);
            Task::batch([close_others, close_old, show, self.refresh_extras_task()])
        } else {
            self.hud_edit.edit_mode = false;
            self.hud_edit.end_drag();
            let mut cfg = self.shell_cfg.clone();
            cfg.hud_x = self.hud_edit.x;
            cfg.hud_y = self.hud_edit.y;
            self.apply_shell_config(cfg.clone());
            let save = Self::save_config_task(cfg);
            let show_ct = self.set_hud_visible(true);
            Task::batch([save, show_ct])
        }
    }

    fn apply_shell_config(&mut self, cfg: ShellConfig) -> bool {
        self.ui_cfg.depth_effect = cfg.depth_effect.clone();
        self.ui_cfg.osd_timeout_ms = cfg.osd_timeout_ms;
        self.ui_cfg.auto_show_bar = cfg.auto_show_bar;
        self.ui_cfg.auto_show_dock = cfg.auto_show_dock;
        self.ui_cfg.dock_position = cfg.dock_position.clone();
        self.ui_cfg.bar_style = cfg.bar_style.clone();
        self.ui_cfg.bar_show_updates = cfg.bar_show_updates;
        self.ui_cfg.bar_show_kb_layout = cfg.bar_show_kb_layout;
        self.ui_cfg.updates_check_aur = cfg.updates_check_aur;
        let pos_changed = self
            .dock
            .set_position(DockPosition::from_str_lossy(&cfg.dock_position));
        self.clip_studio.auto_paste = cfg.clip_auto_paste;
        self.wall_studio.sync_from_config(
            &cfg.theme_preset,
            &cfg.theme_mode,
            &cfg.custom_palette,
        );
        self.settings_studio.config = cfg.clone();
        self.hud_edit.sync_from_config(cfg.hud_x, cfg.hud_y);
        self.shell_cfg = cfg;
        pos_changed
    }

    fn hide_shot_preview(&mut self) -> Task<DaemonMsg> {
        self.shot_preview_vis = false;
        self.shot_preview.hide_instant();
        close_overlay(&mut self.shot_preview_id)
    }

    fn run_shot_action(&mut self, action: ShotAction) -> Task<DaemonMsg> {
        let Some((cap, px, py, pw, ph, geom)) = self.shot.selection_crop_args() else {
            return Task::none();
        };
        let hide = self.hide_shot();
        let exec = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    execute_shot_action(action, cap, px, py, pw, ph, geom)
                })
                .await
                .unwrap_or(ShotExecResult {
                    show_preview: false,
                    saved: false,
                    preview_path: None,
                    preview_handle: None,
                    width: pw,
                    height: ph,
                })
            },
            DaemonMsg::ShotActionDone,
        );
        Task::batch([hide, exec])
    }

    fn fetch_notifications_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::NotifyList) {
                    Ok(Response::Notifications(s)) => s,
                    _ => NotificationSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::NotificationsLoaded,
        )
    }

    fn fetch_polkit_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::PolkitStatus) {
                    Ok(Response::PolkitStatus { prompt }) => prompt,
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            },
            DaemonMsg::PolkitLoaded,
        )
    }

    fn spawn_mc_job(job: Job) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job.run())
                    .await
                    .unwrap_or_else(|e| JobResult::Done(Err(e.to_string()), crate::ptero::Refresh::None))
            },
            DaemonMsg::McJobDone,
        )
    }

    fn run_mc_outcome(&mut self, out: McOutcome) -> Task<DaemonMsg> {
        match out {
            McOutcome::None => Task::none(),
            McOutcome::RunJob(j) => Self::spawn_mc_job(j),
            McOutcome::RunJobs(js) => Task::batch(js.into_iter().map(Self::spawn_mc_job)),
            McOutcome::ScrollConsoleBottom => McTabletState::scroll_console_to_bottom(),
        }
    }

    fn hide_osd(&mut self) -> Task<DaemonMsg> {
        self.osd_vis = false;
        self.osd_cache.clear();
        close_overlay(&mut self.osd_id)
    }

    fn refresh_active_icon(&mut self) {
        let Some(app_id) = self
            .niri
            .windows
            .iter()
            .find(|w| w.is_focused)
            .and_then(|w| w.app_id.as_deref())
            .map(str::to_string)
        else {
            self.active_icon = ActiveAppIcon::None;
            return;
        };
        if let Some(cached) = self.active_icon_cache.get(&app_id) {
            self.active_icon = cached.clone();
            return;
        }
        let icon = match_app_icon_path(&self.launcher.apps, &app_id)
            .map(|p| load_app_icon_handle(&p))
            .unwrap_or(ActiveAppIcon::None);
        if !matches!(icon, ActiveAppIcon::None) {
            if self.active_icon_cache.len() >= 64 {
                self.active_icon_cache.clear();
            }
            self.active_icon_cache.insert(app_id, icon.clone());
        }
        self.active_icon = icon;
    }

    fn hide_bar(&mut self) -> Task<DaemonMsg> {
        self.bar_vis = false;
        self.bar_popup_anim.close_instant();
        self.bar_closing = false;
        self.bar_spring_ready = false;
        self.bar_peek_hover = false;
        self.bar_peek_leave_at = None;
        self.bar_y_spring.snap(0.0);
        self.bar_margin_top = BAR_HIDDEN_TOP;
        Task::batch([
            close_overlay(&mut self.bar_popup_id),
            park_surface(self.bar_id, 0, Some((BAR_HIDDEN_TOP, 0, 0, 0)), true),
        ])
    }

    fn bar_has_pending_hide(&self) -> bool {
        self.bar_auto_hidden
            && !self.bar_peek_hover
            && !self.bar_popup_anim.is_active()
            && self.bar_peek_leave_at.is_some()
    }

    fn focused_wants_bar_hide(&self) -> bool {
        self.niri
            .windows
            .iter()
            .find(|w| w.is_focused)
            .is_some_and(|w| w.should_auto_hide_bar())
    }

    /// Shrinks the hidden top bar into a 3px invisible top-edge hover sensor on `Layer::Overlay`
    /// with `exclusive_zone = 0` so fullscreen games get 100% of the monitor without resizing on peek.
    fn park_bar_edge_sensor(&mut self) -> Task<DaemonMsg> {
        self.bar_closing = false;
        self.bar_spring_ready = true;
        self.bar_y_spring.snap(0.0);
        self.bar_margin_top = 0;
        Task::batch([
            Task::done(DaemonMsg::LayerChange {
                id: self.bar_id,
                layer: Layer::Overlay,
            }),
            Task::done(DaemonMsg::ExclusiveZoneChange {
                id: self.bar_id,
                zone_size: 0,
            }),
            Task::done(DaemonMsg::MarginChange {
                id: self.bar_id,
                margin: (0, 0, 0, 0),
            }),
            Task::done(DaemonMsg::SetInputRegion {
                id: self.bar_id,
                callback: top_region(BAR_SZ.0 as i32, 3),
            }),
        ])
    }

    fn expand_bar_peek(&mut self) -> Task<DaemonMsg> {
        self.bar_peek_hover = true;
        self.bar_peek_leave_at = None;
        self.bar_closing = false;
        self.bar_spring_ready = true;
        self.bar_y_spring.stiffness = 320.0;
        self.bar_y_spring.damping = 28.0;
        self.bar_y_spring.set_target(1.0);
        self.bar_margin_top = 0;
        Task::batch([
            Task::done(DaemonMsg::LayerChange {
                id: self.bar_id,
                layer: Layer::Overlay,
            }),
            Task::done(DaemonMsg::SizeChange {
                id: self.bar_id,
                size: BAR_SZ,
            }),
            Task::done(DaemonMsg::ExclusiveZoneChange {
                id: self.bar_id,
                zone_size: 0,
            }),
            Task::done(DaemonMsg::MarginChange {
                id: self.bar_id,
                margin: (0, 0, 0, 0),
            }),
            Task::done(DaemonMsg::SetInputRegion {
                id: self.bar_id,
                callback: full_region(BAR_SZ.0 as i32, BAR_SZ.1 as i32),
            }),
        ])
    }

    /// Automatically hides the top bar (yielding `exclusive_zone = 0`) when a game or video
    /// fills the screen — or when `bar_auto_hide` is enabled — and restores it seamlessly on exit.
    fn sync_bar_mode(&mut self) -> Task<DaemonMsg> {
        let want_auto_hide = self.shell_cfg.bar_auto_hide || self.focused_wants_bar_hide();
        if want_auto_hide && !self.bar_auto_hidden {
            if !self.bar_vis {
                return Task::none();
            }
            self.bar_auto_hidden = true;
            self.bar_peek_hover = false;
            self.bar_peek_leave_at = None;
            self.bar_popup_anim.close_instant();
            self.bar_closing = true;
            self.bar_spring_ready = true;
            self.bar_y_spring.stiffness = 380.0;
            self.bar_y_spring.damping = 38.0;
            self.bar_y_spring.set_target(0.0);
            self.bar_margin_top = 0;
            return Task::batch([
                close_overlay(&mut self.bar_popup_id),
                Task::done(DaemonMsg::LayerChange {
                    id: self.bar_id,
                    layer: Layer::Overlay,
                }),
                Task::done(DaemonMsg::ExclusiveZoneChange {
                    id: self.bar_id,
                    zone_size: 0,
                }),
                Task::done(DaemonMsg::MarginChange {
                    id: self.bar_id,
                    margin: (0, 0, 0, 0),
                }),
            ]);
        }
        if !want_auto_hide && self.bar_auto_hidden {
            self.bar_auto_hidden = false;
            self.bar_peek_hover = false;
            self.bar_peek_leave_at = None;
            self.bar_closing = false;
            self.bar_spring_ready = true;
            self.bar_y_spring.stiffness = 290.0;
            self.bar_y_spring.damping = 25.0;
            self.bar_y_spring.set_target(1.0);
            let top = self.bar_active_top();
            self.bar_margin_top = top;
            self.bar_vis = true;
            self.refresh_active_icon();
            return show_surface(
                self.bar_id,
                Layer::Top,
                KeyboardInteractivity::None,
                BAR_SZ,
                52,
                (top, 0, 0, 0),
                true,
            );
        }
        Task::none()
    }

    fn launch_app_async(id: String) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                let _ = tokio::task::spawn_blocking(move || rpc(&Request::LauncherLaunch { id })).await;
            },
            |()| DaemonMsg::Noop,
        )
    }

    fn execute_omni_action(&mut self, act: OmniAction) -> Task<DaemonMsg> {
        self.launcher.start_close_animation();
        self.launcher_cache.clear();
        let scrim = self.sync_scrim();
        let extra = match act {
            OmniAction::CopyAndPaste(txt) => Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        copy_text_to_clipboard(&txt);
                        spawn_delayed_auto_paste();
                    })
                    .await;
                },
                |()| DaemonMsg::Noop,
            ),
            OmniAction::CopyOnly(txt) => Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        copy_text_to_clipboard(&txt);
                    })
                    .await;
                },
                |()| DaemonMsg::Noop,
            ),
            OmniAction::CopyClipId(id) => Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = rpc(&Request::ClipCopy { id });
                        spawn_delayed_auto_paste();
                    })
                    .await;
                },
                |()| DaemonMsg::Noop,
            ),
            OmniAction::FocusWindow(id) => self.handle_view_action(ViewAction::FocusWindow(id)),
            OmniAction::OpenUrl(url) => {
                let _ = Command::new("xdg-open").arg(url).spawn();
                Task::none()
            }
            OmniAction::QuickCmd(cmd) => match cmd {
                "clipboard" => self.toggle_clipboard_studio(),
                "wibuphone" => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "pocket".into(),
                    title: None,
                    value: None,
                })),
                "wallpaper" => self.toggle_wallpapers(),
                "desktop_edit" => {
                    self.desktop_widgets.edit_mode = true;
                    let close_others = self.close_competing_overlays("desktop");
                    Task::batch([close_others, self.sync_desktop_widgets_surface()])
                }
                "lyrics" => {
                    let next = !self.lyrics_hud_vis;
                    self.set_lyrics_hud_visible(next)
                }
                "keybinds" => self.toggle_keybinds(),
                "emoji" => self.toggle_emoji(),
                "shelf" => self.open_dock_files_popup(FilesTab::Shelf),
                "eqpad" => self.toggle_eq_pad(),
                "transition" => self.trigger_transition(None),
                "qr" => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "screenshot".into(),
                    title: Some("qr".into()),
                    value: None,
                })),
                "settings" => self.toggle_settings(),
                "game_mode" => {
                    let next = !self.modes.game_active;
                    Self::set_smart_mode_task(None, Some(next), None)
                }
                "cinema_mode" => {
                    let next = !self.modes.cinema_active;
                    Self::set_smart_mode_task(Some(next), None, None)
                }
                "hud" => {
                    let next = !self.hud_vis;
                    Self::set_smart_mode_task(None, None, Some(next))
                }
                "hub" => self.handle_view_action(ViewAction::OpenHub),
                "power" => self.handle_view_action(ViewAction::OpenPowerMenu),
                "mc" => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "mc".into(),
                    title: None,
                    value: None,
                })),
                "caffeine" => {
                    let next = !self.extras.caffeine_on;
                    Self::sysctl_rpc_task(Request::CaffeineSet { enabled: next })
                }
                "night_light" => {
                    let next = !self.extras.night_light_on;
                    Self::sysctl_rpc_task(Request::NightLightSet {
                        enabled: next,
                        temp_k: 4200,
                    })
                }
                "reload_niri" => {
                    let _ = Command::new("niri")
                        .args(["msg", "action", "load-config-file"])
                        .spawn();
                    Self::send_toast_bg("Niri".into(), "Konfigurasi Niri dimuat ulang.".into());
                    Task::none()
                }
                "restart_audio" => {
                    let _ = Command::new("systemctl")
                        .args(["--user", "restart", "pipewire", "wireplumber"])
                        .spawn();
                    Self::send_toast_bg(
                        "Audio Stack".into(),
                        "PipeWire & WirePlumber di-restart.".into(),
                    );
                    Task::none()
                }
                "clear_clipboard" => Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| match rpc(&Request::ClipClearUnpinned) {
                            Ok(Response::Clipboard(s)) => s,
                            _ => ClipboardSnapshot::default(),
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ClipSnapshotLoaded,
                ),
                other => {
                    run_desktop_cmd(other);
                    Task::none()
                }
            },
        };
        Task::batch([scrim, extra])
    }

    fn maybe_trigger_translate(&mut self) -> Task<DaemonMsg> {
        let q_trim = self.launcher.query.trim().to_string();
        if let Some((lang, body)) = parse_translate_query(&q_trim) {
            if body.chars().count() < 2 {
                self.launcher.tr_loading = false;
                return Task::none();
            }
            if self
                .launcher
                .tr_cache
                .as_ref()
                .map(|(cq, _)| cq == &q_trim)
                .unwrap_or(false)
            {
                return Task::none();
            }
            self.launcher.tr_loading = true;
            self.launcher.redraw_screen(&self.palette);
            let q_key = q_trim.clone();
            return Task::perform(
                async move {
                    let res = tokio::task::spawn_blocking(move || fetch_translation_sync(lang, &body))
                        .await
                        .ok()
                        .flatten();
                    (q_key, res)
                },
                |(q, res)| DaemonMsg::TranslateLoaded(q, res),
            );
        }
        self.launcher.tr_loading = false;
        Task::none()
    }

    fn step_all_animations(&mut self, now: Instant) -> Task<DaemonMsg> {
        // Deduplicate multi-surface RedrawRequested events arriving in the same compositor cycle
        // so 2-3 open windows advance animations EXACTLY ONCE per native VSync refresh (144Hz/60Hz).
        if now.saturating_duration_since(self.last_frame_step) < Duration::from_millis(3) {
            return Task::none();
        }
        let dt = now
            .saturating_duration_since(self.last_frame_step)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_frame_step = now;

        let mut tasks = Vec::new();
        if self.launcher_vis && self.launcher.has_active_animation() {
            let was_trans = self.launcher.is_transitioning();
            let res = self.launcher.step_animations(now, &self.palette);
            if res.changed_chassis {
                self.launcher_cache.clear();
            }
            if res.finished_close {
                tasks.push(self.hide_launcher());
            } else if was_trans && !self.launcher.is_transitioning() && self.launcher_dirty {
                self.launcher_dirty = false;
                self.launcher.redraw_screen(&self.palette);
            }
        }
        if self.hub_vis && self.hub.has_active_animation() {
            let was_trans = self.hub.is_transitioning();
            let (changed, finished) = self.hub.step_animations(now);
            if changed {
                self.hub_cache.clear();
            }
            if finished {
                tasks.push(self.hide_hub());
            } else if was_trans && !self.hub.is_transitioning() && self.hub_dirty {
                self.hub_dirty = false;
                self.redraw_hub();
            }
        }
        if self.power_vis && self.power.has_active_animation() {
            let was_trans = self.power.is_transitioning();
            let (changed, finished) = self.power.step_animations(now);
            if changed {
                self.power_cache.clear();
            }
            if finished {
                tasks.push(self.hide_power());
            } else if was_trans && !self.power.is_transitioning() && self.power_dirty {
                self.power_dirty = false;
                self.power.redraw(&self.palette, &self.laptop);
            }
        }
        if self.pocket_vis && self.pocket.has_active_animation() {
            let was_trans = self.pocket.is_transitioning();
            let (changed, finished) = self.pocket.step_animations(
                now,
                PocketData {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    extras: &self.extras,
                    sysctl: &self.sysctl,
                    audio: &self.audio,
                    notifs: &self.notify.snapshot,
                    shell_cfg: &self.shell_cfg,
                    niri: &self.niri,
                },
            );
            if changed {
                self.pocket_cache.clear();
            }
            if finished {
                tasks.push(self.hide_pocket());
            } else if was_trans && !self.pocket.is_transitioning() && self.pocket_dirty {
                self.pocket_dirty = false;
                self.redraw_pocket();
            }
        }
        if self.mc_vis && self.mc.has_active_animation() {
            let was_direct = self.mc.is_direct();
            let (changed, finished) = self.mc.step_animations(now, &self.palette);
            if changed {
                self.mc_cache.clear();
            }
            if finished {
                tasks.push(self.hide_mc());
            } else if was_direct
                && self.mc.is_flat_ready()
                && self.mc.auto_scroll
                && self.mc.tab == crate::mc_tablet::McTab::Console
            {
                tasks.push(McTabletState::scroll_console_to_bottom());
            }
        }
        if self.osd_vis && self.osd.has_active_animation() {
            let (changed, finished) = self.osd.step_animations(now);
            if changed {
                self.osd_cache.clear();
            }
            if finished {
                tasks.push(self.hide_osd());
            }
        }
        if self.scrim_anim.is_animating() {
            let _ = self.scrim_anim.tick(now);
        }
        if self.bar_vis && (!self.bar_y_spring.is_settled() || self.bar_closing) {
            if self.bar_spring_ready {
                let moving = self.bar_y_spring.step(dt);
                if self.bar_closing && (!moving || self.bar_y_spring.pos <= 0.015) {
                    if self.bar_auto_hidden {
                        tasks.push(self.park_bar_edge_sensor());
                    } else {
                        tasks.push(self.hide_bar());
                    }
                }
            } else {
                // Wait one painted frame so the surface is actually mapped before dropping in.
                self.bar_spring_ready = true;
            }
        }
        if self.bar_popup_anim.is_animating() {
            let pop_res = self.bar_popup_anim.tick(now);
            if let Some(opened) = pop_res.just_opened {
                tasks.push(self.fetch_bar_popup_data(opened));
            }
            if pop_res.just_closed {
                tasks.push(self.shrink_bar_to_strip());
            }
        }
        if self.dock_vis && self.dock.has_active_animation() {
            let out = self.dock.step_animation(now);
            if out.popup_just_opened == Some(DockPopup::Clipboard) {
                tasks.push(Self::fetch_cliphist_task());
            }
            if out.popup_just_closed {
                tasks.push(self.sync_dock_popup_surface());
            }
            if out.sank_to_hidden {
                tasks.push(self.sync_dock_input_region(true));
            }
        }
        if self.notify_vis && self.notify.has_active_animation() {
            let (_changed, empty) = self.notify.tick(now);
            if empty {
                tasks.push(self.hide_notify());
            } else {
                let h = self.notify.used_height();
                if h != self.notify_region_h {
                    self.notify_region_h = h;
                    if let Some(nid) = self.notify_id {
                        tasks.push(Task::done(DaemonMsg::SetInputRegion {
                            id: nid,
                            callback: top_region(NOTIFY_SZ.0 as i32, h),
                        }));
                    }
                }
            }
        }
        if self.polkit_vis && self.polkit.has_active_animation() && self.polkit.step_animation(now) {
            tasks.push(self.hide_polkit());
        }
        if self.clip_vis && self.clip_studio.has_active_anim() && self.clip_studio.step_anim(now) {
            tasks.push(self.hide_clipboard());
        }
        if self.wall_vis && self.wall_studio.has_active_anim() && self.wall_studio.step_anim(now) {
            tasks.push(self.hide_wallpapers());
        }
        if self.settings_vis
            && self.settings_studio.has_active_anim()
            && self.settings_studio.step_anim(now)
        {
            tasks.push(self.hide_settings());
        }
        if self.keybinds_vis
            && self.keybinds_studio.has_active_anim()
            && self.keybinds_studio.step_anim(now)
        {
            tasks.push(self.hide_keybinds());
        }
        if self.emoji_vis
            && self.emoji_picker.has_active_anim()
            && self.emoji_picker.step_anim(now)
        {
            tasks.push(self.hide_emoji());
        }
        if self.eq_pad_vis
            && self.eq_pad.has_active_anim()
            && self.eq_pad.step_anim(now)
        {
            tasks.push(self.hide_eq_pad());
        }
        if self.switcher_vis
            && self.switcher.has_active_anim()
            && self.switcher.step_anim(now)
        {
            tasks.push(self.hide_switcher());
        }
        if self.wheel_vis && self.wheel.has_active_anim() && self.wheel.step_anim(now) {
            tasks.push(self.hide_wheel());
        }
        if self.stash_vis && self.stash.has_active_anim() && self.stash.step_anim(now) {
            tasks.push(self.hide_stash());
        }
        if self.sysmon_vis
            && self.sys_monitor.has_active_anim()
            && self.sys_monitor.step_anim(now)
        {
            tasks.push(self.hide_sysmon());
        }
        if self.welcome_vis
            && self.welcome_tour.has_active_anim()
            && self.welcome_tour.step_anim(now)
        {
            tasks.push(self.hide_welcome());
        }
        if self.transition_vis
            && self.transition_fx.is_active()
            && self.transition_fx.step(now)
        {
            tasks.push(self.hide_transition());
        }
        if self.shot_preview_vis
            && self.shot_preview.has_active_animation()
            && self.shot_preview.tick(now)
        {
            tasks.push(self.hide_shot_preview());
        }
        Task::batch(tasks)
    }

    fn update(&mut self, message: DaemonMsg) -> Task<DaemonMsg> {
        match message {
            DaemonMsg::Noop => Task::none(),
            DaemonMsg::WindowOpened(id) => {
                let now = Instant::now();
                if self.launcher_id == Some(id) && self.launcher_vis {
                    self.launcher.notify_surface_ready(now);
                    self.launcher_cache.clear();
                    return Task::none();
                }
                if self.hub_id == Some(id) && self.hub_vis {
                    self.hub.notify_surface_ready(now);
                    self.hub_cache.clear();
                    return Task::none();
                }
                if self.power_id == Some(id) && self.power_vis {
                    self.power.notify_surface_ready(now);
                    self.power_cache.clear();
                    return Task::none();
                }
                if self.pocket_id == Some(id) && self.pocket_vis {
                    self.pocket.notify_surface_ready(now);
                    self.pocket_cache.clear();
                    return Task::none();
                }
                if self.mc_id == Some(id) && self.mc_vis {
                    self.mc.notify_surface_ready(now);
                    self.mc_cache.clear();
                    return Task::none();
                }
                if self.osd_id == Some(id) && self.osd_vis {
                    self.osd.notify_surface_ready(now);
                    self.osd_cache.clear();
                    return Task::none();
                }
                if self.clip_id == Some(id) && self.clip_vis {
                    self.clip_studio.notify_surface_ready(now);
                    return focus(WidgetId::new(CLIP_SEARCH_ID));
                }
                if self.wall_id == Some(id) && self.wall_vis {
                    self.wall_studio.notify_surface_ready(now);
                    return Task::none();
                }
                if self.settings_id == Some(id) && self.settings_vis {
                    self.settings_studio.notify_surface_ready(now);
                    return Task::none();
                }
                if self.keybinds_id == Some(id) && self.keybinds_vis {
                    self.keybinds_studio.notify_surface_ready(now);
                    return focus(WidgetId::new(KEYBINDS_SEARCH_ID));
                }
                if self.emoji_id == Some(id) && self.emoji_vis {
                    self.emoji_picker.notify_surface_ready(now);
                    return focus(WidgetId::new(EMOJI_SEARCH_ID));
                }
                if self.eq_pad_id == Some(id) && self.eq_pad_vis {
                    self.eq_pad.notify_surface_ready(now);
                    return Task::none();
                }
                if self.switcher_id == Some(id) && self.switcher_vis {
                    self.switcher.notify_surface_ready(now);
                    return Task::none();
                }
                if self.wheel_id == Some(id) && self.wheel_vis {
                    self.wheel.notify_surface_ready(now);
                    return Task::none();
                }
                if self.stash_id == Some(id) && self.stash_vis {
                    self.stash.notify_surface_ready(now);
                    return Task::none();
                }
                if self.sysmon_id == Some(id) && self.sysmon_vis {
                    self.sys_monitor.notify_surface_ready(now);
                    return focus(WidgetId::new(SYSMON_SEARCH_ID));
                }
                if self.welcome_id == Some(id) && self.welcome_vis {
                    self.welcome_tour.notify_surface_ready(now);
                    return Task::none();
                }
                if self.bar_popup_id == Some(id) {
                    self.bar_popup_anim.reset_open_clock(now);
                    return Task::none();
                }
                if self.polkit_id == Some(id) && self.polkit_vis {
                    return PolkitUiState::focus_input();
                }
                if self.notify_id == Some(id) && self.notify_vis {
                    return Task::done(DaemonMsg::SetInputRegion {
                        id,
                        callback: top_region(NOTIFY_SZ.0 as i32, self.notify_region_h),
                    });
                }
                if id == self.dock_id && self.dock_vis {
                    return self.sync_dock_input_region(true);
                }
                if !self.is_visible(id) {
                    return Task::done(DaemonMsg::SetInputRegion {
                        id,
                        callback: empty_region(),
                    });
                }
                Task::none()
            }
            DaemonMsg::IpcRequest(req) => match req {
                Request::UiShow { panel, title, value } => match panel.as_str() {
                    "launcher" => {
                        if self.launcher_vis {
                            if !self.launcher.is_closing() {
                                self.launcher.start_close_animation();
                                self.launcher_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("launcher");
                        self.launcher_vis = true;
                        self.launcher_dirty = false;
                        self.launcher.niri = self.niri.clone();
                        self.launcher.clips = self.clip_studio.snapshot.items.clone();
                        self.launcher.tr_cache = None;
                        self.launcher.tr_loading = false;
                        self.launcher.start_open_animation(&self.palette, false);
                        self.launcher_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let (id, show) = spawn_overlay(
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::Exclusive,
                            false,
                        );
                        self.launcher_id = Some(id);
                        Task::batch([
                            close_others,
                            scrim,
                            show,
                            fetch_all_task(),
                            fetch_apps_task(),
                            Self::fetch_clipboard_studio_task(),
                        ])
                    }
                    "control" | "hub" | "phone" => {
                        if let Some(sub) = title.as_deref() {
                            self.hub.tab = match sub {
                                "audio" | "eq" => HubTab::Audio,
                                "net" | "network" => HubTab::Net,
                                "power" | "hardware" => HubTab::Power,
                                _ => HubTab::Quick,
                            };
                            if self.hub_vis && !self.hub.is_closing() {
                                self.redraw_hub();
                                return Task::batch([Self::fetch_audio_task(), Self::fetch_sysctl_task()]);
                            }
                        }
                        if self.hub_vis {
                            if !self.hub.is_closing() {
                                self.hub.start_close_animation();
                                self.hub_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("hub");
                        self.hub_vis = true;
                        self.hub_dirty = false;
                        self.hub.start_open_animation(
                            HubData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                niri: &self.niri,
                                extras: &self.extras,
                                audio: &self.audio,
                                sysctl: &self.sysctl,
                                notifs: &self.notify.snapshot,
                            },
                            false,
                        );
                        self.hub_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let (id, show) = spawn_overlay(
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::OnDemand,
                            false,
                        );
                        self.hub_id = Some(id);
                        Task::batch([
                            close_others,
                            scrim,
                            show,
                            fetch_all_task(),
                            self.refresh_extras_task(),
                            Self::fetch_audio_task(),
                            Self::fetch_sysctl_task(),
                        ])
                    }
                    "powermenu" => {
                        if self.power_vis {
                            // Debounce duplicate ACPI/EC XF86PowerOff events (some laptops fire 2 events per press).
                            if let Some(t0) = self.power_opened_at
                                && t0.elapsed() < Duration::from_millis(650)
                            {
                                return Task::none();
                            }
                            if !self.power.is_closing() {
                                self.power.start_close_animation();
                                self.power_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("power");
                        self.power_vis = true;
                        self.power_dirty = false;
                        self.power_opened_at = Some(Instant::now());
                        self.power.start_open_animation(&self.palette, &self.laptop, false);
                        self.power_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let (id, show) = spawn_overlay(
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::Exclusive,
                            false,
                        );
                        self.power_id = Some(id);
                        Task::batch([close_others, scrim, show, fetch_all_task()])
                    }
                    "pocket" | "pocketphone" | "wibuphone" => {
                        if let Some(sub) = title.as_deref() {
                            use crate::pocket_phone::{PocketApp, PocketScreen};
                            match sub {
                                "home" => {
                                    self.pocket.shade_open = false;
                                    self.pocket.screen = PocketScreen::Home;
                                }
                                "lock" => {
                                    self.pocket.shade_open = false;
                                    self.pocket.screen = PocketScreen::Locked;
                                }
                                "shade" => {
                                    self.pocket.screen = PocketScreen::Home;
                                    self.pocket.shade_open = true;
                                    self.pocket.shade_progress = 1.0;
                                }
                                "recents" => {
                                    self.pocket.shade_open = false;
                                    self.pocket.screen = PocketScreen::Recents;
                                }
                                "settings" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Main;
                                }
                                "settings:net" | "settings:network" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Network;
                                }
                                "settings:bt" | "settings:bluetooth" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Bluetooth;
                                }
                                "settings:sound" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Sound;
                                }
                                "settings:display" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Display;
                                }
                                "settings:shell" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Shell;
                                }
                                "settings:battery" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Battery;
                                }
                                "settings:storage" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.real_sys =
                                        crate::pocket_phone::gather_real_sys_stats();
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Storage;
                                }
                                "settings:about" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.real_sys =
                                        crate::pocket_phone::gather_real_sys_stats();
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::About;
                                }
                                "chat" => self.pocket.open_app(PocketApp::Chat),
                                "dialer" => self.pocket.open_app(PocketApp::Dialer),
                                "gram" => self.pocket.open_app(PocketApp::SekaiGram),
                                "gacha" => self.pocket.open_app(PocketApp::Gacha),
                                "snake" => self.pocket.open_app(PocketApp::Snake),
                                "camera" => self.pocket.open_app(PocketApp::Camera),
                                "store" => self.pocket.open_app(PocketApp::Store),
                                "calc" => self.pocket.open_app(PocketApp::Calculator),
                                "notes" => self.pocket.open_app(PocketApp::Notes),
                                _ => {}
                            }
                            if self.pocket_vis && !self.pocket.is_closing() {
                                self.redraw_pocket();
                                return Task::none();
                            }
                        }
                        if self.pocket_vis {
                            if !self.pocket.is_closing() {
                                self.pocket.start_close_animation();
                                self.pocket_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("pocket");
                        self.pocket_vis = true;
                        self.pocket_dirty = false;
                        self.pocket.start_open_animation(
                            PocketData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                extras: &self.extras,
                                sysctl: &self.sysctl,
                                audio: &self.audio,
                                notifs: &self.notify.snapshot,
                                shell_cfg: &self.shell_cfg,
                                niri: &self.niri,
                            },
                            false,
                        );
                        self.pocket_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let (id, show) = spawn_overlay(
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::Exclusive,
                            false,
                        );
                        self.pocket_id = Some(id);
                        Task::batch([
                            close_others,
                            scrim,
                            show,
                            fetch_all_task(),
                            self.refresh_extras_task(),
                            Self::fetch_sysctl_task(),
                            Self::fetch_audio_task(),
                            Self::fetch_notifications_task(),
                            Self::fetch_config_task(),
                        ])
                    }
                    "mc" | "mctablet" | "tablet" => {
                        if self.mc_vis {
                            if !self.mc.is_closing() {
                                self.mc.start_close_animation(&self.palette);
                                self.mc_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("mc");
                        self.mc_vis = true;
                        self.mc.start_open_animation(&self.palette, false);
                        self.mc_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let (id, show) = spawn_overlay(
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::OnDemand,
                            false,
                        );
                        self.mc_id = Some(id);
                        let jobs: Vec<Task<DaemonMsg>> = self
                            .mc
                            .initial_jobs()
                            .into_iter()
                            .map(Self::spawn_mc_job)
                            .collect();
                        let mut all = vec![close_others, scrim, show];
                        all.extend(jobs);
                        Task::batch(all)
                    }
                    "notify" | "notifications" => Self::fetch_notifications_task(),
                    "polkit" => Self::fetch_polkit_task(),
                    "screenshot" | "snip" | "region" => {
                        if self.shot_vis {
                            return self.hide_shot();
                        }
                        let preselect_full = title
                            .as_deref()
                            .map(|s| s.eq_ignore_ascii_case("fullscreen"))
                            .unwrap_or(false);
                        let default_act = title
                            .as_deref()
                            .map(ShotAction::from_mode_str)
                            .unwrap_or(ShotAction::Copy);
                        let mut pre_tasks = Vec::new();
                        let mut wait_ms = 0u64;
                        if self.shot_preview_vis {
                            pre_tasks.push(self.hide_shot_preview());
                            wait_ms = 90;
                        }
                        if self.notify_vis {
                            pre_tasks.push(self.hide_notify());
                            wait_ms = wait_ms.max(90);
                        }
                        if self.hub_vis {
                            pre_tasks.push(self.hide_hub());
                            wait_ms = 110;
                        }
                        if self.launcher_vis {
                            pre_tasks.push(self.hide_launcher());
                            wait_ms = 110;
                        }
                        if self.bar_popup_anim.is_active() {
                            self.bar_popup_anim.close_instant();
                            pre_tasks.push(self.shrink_bar_to_strip());
                            wait_ms = wait_ms.max(90);
                        }
                        if self.dock.has_popup() {
                            self.dock.close_popup();
                            pre_tasks.push(self.sync_dock_popup_surface());
                            wait_ms = wait_ms.max(90);
                        }
                        let cap_task = Task::perform(
                            async move {
                                if wait_ms > 0 {
                                    tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                                }
                                tokio::task::spawn_blocking(capture_focused_monitor)
                                    .await
                                    .ok()
                                    .flatten()
                            },
                            move |cap| DaemonMsg::ShotCaptured(cap, default_act, preselect_full),
                        );
                        pre_tasks.push(cap_task);
                        Task::batch(pre_tasks)
                    }
                    "dock" => {
                        if self.dock_vis {
                            return self.hide_dock();
                        }
                        self.dock_vis = true;
                        self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                        self.dock.start_reveal();
                        let sz = self.dock.surface_size();
                        let ez = self.dock.exclusive_zone(true);
                        let show = show_surface(
                            self.dock_id,
                            Layer::Top,
                            KeyboardInteractivity::None,
                            sz,
                            ez,
                            (0, 0, 0, 0),
                            false,
                        );
                        let region = self.sync_dock_input_region(true);
                        Task::batch([show, region, fetch_all_task()])
                    }
                    "clipboard" | "dock-clipboard" => self.toggle_clipboard_studio(),
                    "wallpapers" | "wallpaper" => {
                        let tab = match title.as_deref() {
                            Some("wallhaven" | "wh" | "online") => Some(WallStudioTab::Wallhaven),
                            Some("themes" | "theme" | "unit" | "units" | "tema") => {
                                Some(WallStudioTab::Themes)
                            }
                            Some("local" | "lokal") => Some(WallStudioTab::Local),
                            _ => None,
                        };
                        self.toggle_wallpapers_tab(tab)
                    }
                    "lyrics" | "lyric" => {
                        let target = match title.as_deref() {
                            Some("on") | Some("true") | Some("1") => true,
                            Some("off") | Some("false") | Some("0") => false,
                            _ => !self.lyrics_hud_vis,
                        };
                        self.set_lyrics_hud_visible(target)
                    }
                    "desktop" | "desktop-edit" => {
                        if panel == "desktop-edit" || matches!(title.as_deref(), Some("edit")) {
                            let next = !self.desktop_widgets.edit_mode;
                            self.desktop_widgets.edit_mode = next;
                            let mut tasks = Vec::new();
                            if next {
                                tasks.push(self.close_competing_overlays("desktop"));
                            } else {
                                self.desktop_widgets.save();
                            }
                            tasks.push(self.sync_desktop_widgets_surface());
                            return Task::batch(tasks);
                        }
                        let mut cfg = self.shell_cfg.clone();
                        let next_on = match title.as_deref() {
                            Some("on" | "true" | "1") => true,
                            Some("off" | "false" | "0") => false,
                            _ => !cfg.desktop_widgets_enabled,
                        };
                        cfg.desktop_widgets_enabled = next_on;
                        if !next_on {
                            self.desktop_widgets.edit_mode = false;
                        }
                        self.apply_shell_config(cfg.clone());
                        Task::batch([Self::save_config_task(cfg), self.sync_desktop_widgets_surface()])
                    }
                    "settings" | "config" => {
                        let want_display = matches!(title.as_deref(), Some("display" | "outputs"));
                        if want_display {
                            self.settings_studio.tab = SettingsTab::Display;
                        }
                        let t = self.toggle_settings();
                        if want_display && self.settings_vis {
                            Task::batch([t, Self::fetch_outputs_task()])
                        } else {
                            t
                        }
                    }
                    "keybinds" | "cheatsheet" => {
                        if matches!(title.as_deref(), Some("visual" | "map" | "keyboard")) {
                            self.keybinds_studio.view_mode =
                                crate::keybinds_studio::KeybindsViewMode::VisualMap;
                        }
                        self.toggle_keybinds()
                    }
                    "emoji" | "kaomoji" => self.toggle_emoji(),
                    "eqpad" | "eq-pad" => self.toggle_eq_pad(),
                    "picker" | "color-picker" | "colorpicker" => self.open_picker(),
                    "switcher" | "alt-tab" | "windows" => {
                        let prev = matches!(title.as_deref(), Some("prev" | "back" | "shift"));
                        self.toggle_switcher(prev)
                    }
                    "wheel" | "radial" | "quickwheel" => self.toggle_wheel(),
                    "stash" | "scratchpad" => self.toggle_stash(),
                    "monitor" | "sysmon" | "task-manager" | "tasks" => self.toggle_sysmon(),
                    "welcome" | "tour" | "onboarding" => self.toggle_welcome(),
                    "transition" => self.trigger_transition(title.as_deref()),
                    "dock-files" => self.open_dock_files_popup(FilesTab::QuickFiles),
                    "dock-shelf" => self.open_dock_files_popup(FilesTab::Shelf),
                    "hud" => {
                        match title.as_deref() {
                            Some("move" | "edit" | "drag") => self.set_hud_edit_mode(true),
                            Some("reset") => {
                                self.hud_edit.reset();
                                let mut cfg = self.shell_cfg.clone();
                                cfg.hud_x = -1;
                                cfg.hud_y = -1;
                                self.apply_shell_config(cfg.clone());
                                Task::batch([Self::save_config_task(cfg), self.reposition_hud_surface()])
                            }
                            Some(p) if hud_preset_pos(p).is_some() => {
                                let (px, py) = hud_preset_pos(p).unwrap_or((1464, 1020));
                                let mut cfg = self.shell_cfg.clone();
                                cfg.hud_x = px;
                                cfg.hud_y = py;
                                self.apply_shell_config(cfg.clone());
                                Task::batch([Self::save_config_task(cfg), self.reposition_hud_surface()])
                            }
                            Some("on") | Some("true") | Some("1") => self.set_hud_visible(true),
                            Some("off") | Some("false") | Some("0") => self.set_hud_visible(false),
                            _ => {
                                let next = !self.hud_vis;
                                self.set_hud_visible(next)
                            }
                        }
                    }
                    "dock-timer" => {
                        let target = DockPopup::Timer;
                        let mut tasks = vec![self.close_competing_overlays("dock_popup")];
                        if !self.dock_vis {
                            self.dock_vis = true;
                            self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                            self.dock.set_popup(target);
                            let sz = self.dock.surface_size();
                            let ez = self.dock.exclusive_zone(true);
                            tasks.push(show_surface(
                                self.dock_id,
                                Layer::Top,
                                KeyboardInteractivity::OnDemand,
                                sz,
                                ez,
                                (0, 0, 0, 0),
                                false,
                            ));
                            tasks.push(self.sync_dock_input_region(true));
                        } else {
                            self.dock.set_popup(target);
                            tasks.push(self.sync_dock_popup_surface());
                        }
                        Task::batch(tasks)
                    }
                    "bar-media" | "bar-weather" | "bar-calendar" | "bar-battery"
                    | "bar-resources" | "bar-notifications" | "bar-workspaces"
                    | "bar-tray" | "bar-privacy" | "bar-updates" => {
                        let target = match panel.as_str() {
                            "bar-media" => {
                                if let Some(sub) = title.as_deref() {
                                    match sub {
                                        "eq" => {
                                            self.media_eq_open = true;
                                            self.media_lyrics_open = false;
                                            self.media_eq_tab = 0;
                                        }
                                        "presets" => {
                                            self.media_eq_open = true;
                                            self.media_lyrics_open = false;
                                            self.media_eq_tab = 1;
                                        }
                                        "lyrics" | "lirik" => {
                                            self.media_lyrics_open = true;
                                            self.media_eq_open = false;
                                        }
                                        "compact" => {
                                            self.media_eq_open = false;
                                            self.media_lyrics_open = false;
                                        }
                                        _ => {}
                                    }
                                }
                                BarPopup::Media
                            }
                            "bar-weather" => BarPopup::Weather,
                            "bar-calendar" => BarPopup::Calendar,
                            "bar-battery" => BarPopup::Battery,
                            "bar-resources" => BarPopup::Resources,
                            "bar-workspaces" => BarPopup::Workspaces,
                            "bar-tray" => BarPopup::Tray,
                            "bar-privacy" => BarPopup::Privacy,
                            "bar-updates" => BarPopup::Updates,
                            _ => BarPopup::Notifications,
                        };
                        let mut tasks = Vec::new();
                        if !self.bar_vis {
                            let top = self.bar_active_top();
                            self.bar_vis = true;
                            self.bar_closing = false;
                            self.bar_spring_ready = true;
                            self.bar_y_spring.stiffness = 290.0;
                            self.bar_y_spring.damping = 25.0;
                            self.bar_y_spring.snap(1.0);
                            self.bar_margin_top = top;
                            self.refresh_active_icon();
                            tasks.push(show_surface(
                                self.bar_id,
                                Layer::Top,
                                KeyboardInteractivity::None,
                                BAR_SZ,
                                52,
                                (top, 0, 0, 0),
                                true,
                            ));
                        }
                        tasks.push(self.handle_view_action(ViewAction::ToggleBarPopup(target)));
                        Task::batch(tasks)
                    }
                    "bar" => {
                        if self.bar_auto_hidden {
                            if self.bar_peek_hover || (!self.bar_closing && self.bar_y_spring.pos > 0.5) {
                                self.bar_peek_hover = false;
                                self.bar_peek_leave_at = None;
                                self.bar_closing = true;
                                self.bar_spring_ready = true;
                                self.bar_y_spring.stiffness = 380.0;
                                self.bar_y_spring.damping = 38.0;
                                self.bar_y_spring.set_target(0.0);
                                self.bar_popup_anim.close_instant();
                                return close_overlay(&mut self.bar_popup_id);
                            }
                            return self.expand_bar_peek();
                        }
                        if self.bar_vis && !self.bar_closing {
                            self.bar_closing = true;
                            self.bar_spring_ready = true;
                            self.bar_y_spring.stiffness = 380.0;
                            self.bar_y_spring.damping = 38.0;
                            self.bar_y_spring.set_target(0.0);
                            self.bar_popup_anim.close_instant();
                            return close_overlay(&mut self.bar_popup_id);
                        }
                        let was_vis = self.bar_vis;
                        let top = self.bar_active_top();
                        self.bar_vis = true;
                        self.bar_closing = false;
                        self.bar_y_spring.stiffness = 290.0;
                        self.bar_y_spring.damping = 25.0;
                        if was_vis {
                            // Mid-flight reversal: preserve current velocity & position!
                            self.bar_spring_ready = true;
                            self.bar_y_spring.set_target(1.0);
                            return Task::none();
                        }
                        self.bar_spring_ready = false;
                        self.bar_y_spring.snap(0.0);
                        self.bar_y_spring.set_target(1.0);
                        self.bar_margin_top = top;
                        self.refresh_active_icon();
                        let show = show_surface(
                            self.bar_id,
                            Layer::Top,
                            KeyboardInteractivity::None,
                            BAR_SZ,
                            52,
                            (top, 0, 0, 0),
                            true,
                        );
                        Task::batch([show, fetch_all_task(), self.refresh_extras_task()])
                    }
                    "osd" => {
                        let already_open = self.osd_vis && self.osd_id.is_some();
                        self.osd_vis = true;
                        self.osd_seq = self.osd_seq.wrapping_add(1);
                        let seq = self.osd_seq;
                        self.osd.trigger(
                            title.unwrap_or_else(|| "Volume".into()),
                            value,
                            already_open,
                            already_open,
                        );
                        self.osd_cache.clear();
                        let ms = self.ui_cfg.osd_timeout_ms;
                        let timer = Task::perform(tokio::time::sleep(Duration::from_millis(ms)), move |_| {
                            DaemonMsg::OsdTimeout(seq)
                        });
                        if already_open {
                            timer
                        } else {
                            let (id, show) = spawn_overlay(
                                OSD_SZ,
                                Anchor::Top,
                                (0, 0, 0, 0),
                                Layer::Overlay,
                                KeyboardInteractivity::None,
                                true,
                            );
                            self.osd_id = Some(id);
                            Task::batch([show, timer])
                        }
                    }
                    _ => Task::none(),
                },
                Request::UiClose { panel } => {
                    let mut tasks = Vec::new();
                    match panel.as_deref() {
                        None => {
                            if self.launcher_vis { tasks.push(self.hide_launcher()); }
                            if self.hub_vis { tasks.push(self.hide_hub()); }
                            if self.power_vis { tasks.push(self.hide_power()); }
                            if self.pocket_vis { tasks.push(self.hide_pocket()); }
                            if self.mc_vis { tasks.push(self.hide_mc()); }
                            if self.polkit_vis { tasks.push(self.hide_polkit()); }
                            if self.shot_vis { tasks.push(self.hide_shot()); }
                            if self.shot_preview_vis { tasks.push(self.hide_shot_preview()); }
                            if self.clip_vis { tasks.push(self.hide_clipboard()); }
                            if self.wall_vis { tasks.push(self.hide_wallpapers()); }
                            if self.settings_vis { tasks.push(self.hide_settings()); }
                            if self.keybinds_vis { tasks.push(self.hide_keybinds()); }
                            if self.emoji_vis { tasks.push(self.hide_emoji()); }
                            if self.eq_pad_vis { tasks.push(self.hide_eq_pad()); }
                            if self.picker_vis { tasks.push(self.hide_picker()); }
                            if self.switcher_vis { tasks.push(self.hide_switcher()); }
                            if self.wheel_vis { tasks.push(self.hide_wheel()); }
                            if self.stash_vis { tasks.push(self.hide_stash()); }
                            if self.sysmon_vis { tasks.push(self.hide_sysmon()); }
                            if self.welcome_vis { tasks.push(self.hide_welcome()); }
                            if self.osd_vis { tasks.push(self.hide_osd()); }
                            if self.desktop_widgets.edit_mode {
                                self.desktop_widgets.edit_mode = false;
                                self.desktop_widgets.save();
                                tasks.push(self.sync_desktop_widgets_surface());
                            }
                            if self.bar_popup_anim.is_active() {
                                tasks.push(self.handle_view_action(ViewAction::CloseBarPopup));
                            }
                        }
                        Some("launcher") if self.launcher_vis => tasks.push(self.hide_launcher()),
                        Some("control" | "hub" | "phone") if self.hub_vis => tasks.push(self.hide_hub()),
                        Some("powermenu") if self.power_vis => tasks.push(self.hide_power()),
                        Some("pocket" | "pocketphone" | "wibuphone") if self.pocket_vis => {
                            tasks.push(self.hide_pocket())
                        }
                        Some("mc" | "mctablet" | "tablet") if self.mc_vis => tasks.push(self.hide_mc()),
                        Some("dock") if self.dock_vis => tasks.push(self.hide_dock()),
                        Some("notify" | "notifications") if self.notify_vis => tasks.push(self.hide_notify()),
                        Some("polkit") if self.polkit_vis => tasks.push(self.hide_polkit()),
                        Some("screenshot" | "snip" | "region") if self.shot_vis => tasks.push(self.hide_shot()),
                        Some("screenshot-preview") if self.shot_preview_vis => tasks.push(self.hide_shot_preview()),
                        Some("clipboard" | "dock-clipboard") if self.clip_vis => tasks.push(self.hide_clipboard()),
                        Some("wallpapers" | "wallpaper") if self.wall_vis => tasks.push(self.hide_wallpapers()),
                        Some("settings" | "config") if self.settings_vis => tasks.push(self.hide_settings()),
                        Some("keybinds" | "cheatsheet") if self.keybinds_vis => tasks.push(self.hide_keybinds()),
                        Some("emoji" | "kaomoji") if self.emoji_vis => tasks.push(self.hide_emoji()),
                        Some("eqpad" | "eq-pad") if self.eq_pad_vis => tasks.push(self.hide_eq_pad()),
                        Some("picker" | "color-picker") if self.picker_vis => tasks.push(self.hide_picker()),
                        Some("switcher" | "alt-tab") if self.switcher_vis => tasks.push(self.hide_switcher()),
                        Some("wheel" | "radial" | "quickwheel") if self.wheel_vis => {
                            tasks.push(self.hide_wheel())
                        }
                        Some("stash" | "scratchpad") if self.stash_vis => {
                            tasks.push(self.hide_stash())
                        }
                        Some("monitor" | "sysmon") if self.sysmon_vis => tasks.push(self.hide_sysmon()),
                        Some("welcome" | "tour") if self.welcome_vis => tasks.push(self.hide_welcome()),
                        Some("hud") if self.hud_vis => tasks.push(self.set_hud_visible(false)),
                        Some("lyrics" | "lyric") if self.lyrics_hud_vis => {
                            tasks.push(self.set_lyrics_hud_visible(false))
                        }
                        Some("desktop" | "desktop-edit") => {
                            self.desktop_widgets.edit_mode = false;
                            self.desktop_widgets.save();
                            tasks.push(self.sync_desktop_widgets_surface());
                        }
                        Some("bar") if self.bar_vis => tasks.push(self.hide_bar()),
                        Some("osd") if self.osd_vis => tasks.push(self.hide_osd()),
                        _ => {}
                    }
                    Task::batch(tasks)
                }
                _ => Task::none(),
            },
            DaemonMsg::OsdTimeout(seq) => {
                if seq == self.osd_seq && self.osd_vis {
                    self.osd.start_close_animation();
                    self.osd_cache.clear();
                }
                Task::none()
            }
            DaemonMsg::FrameTick(now) => self.step_all_animations(now),
            DaemonMsg::FallbackTick => {
                if self.last_frame_step.elapsed() >= Duration::from_millis(28) {
                    self.step_all_animations(Instant::now())
                } else {
                    Task::none()
                }
            }
            DaemonMsg::DockGraceTick => {
                let mut tasks = Vec::new();
                if self.dock_vis && self.dock.has_pending_hide() {
                    let out = self.dock.step_animation(Instant::now());
                    if out.sank_to_hidden {
                        tasks.push(self.sync_dock_input_region(true));
                    }
                }
                if self.bar_has_pending_hide()
                    && let Some(t) = self.bar_peek_leave_at
                    && Instant::now() >= t
                {
                    self.bar_peek_leave_at = None;
                    self.bar_closing = true;
                    self.bar_spring_ready = true;
                    self.bar_y_spring.stiffness = 380.0;
                    self.bar_y_spring.damping = 38.0;
                    self.bar_y_spring.set_target(0.0);
                }
                Task::batch(tasks)
            }
            DaemonMsg::BarEdgeEnter => {
                if self.bar_auto_hidden {
                    self.expand_bar_peek()
                } else {
                    Task::none()
                }
            }
            DaemonMsg::BarEdgeExit => {
                if self.bar_auto_hidden {
                    self.bar_peek_hover = false;
                    if !self.bar_popup_anim.is_active() {
                        self.bar_peek_leave_at = Some(Instant::now() + Duration::from_millis(450));
                    }
                }
                Task::none()
            }
            DaemonMsg::PocketCallTick => {
                if self.pocket_vis && self.pocket.active_call.is_some() {
                    self.redraw_pocket();
                }
                Task::none()
            }
            DaemonMsg::ClickOutside => {
                let mut tasks = Vec::new();
                if self.launcher_vis && !self.launcher.is_closing() {
                    self.launcher.start_close_animation();
                    self.launcher_cache.clear();
                }
                if self.hub_vis && !self.hub.is_closing() {
                    self.hub.start_close_animation();
                    self.hub_cache.clear();
                }
                if self.power_vis && !self.power.is_closing() {
                    self.power.start_close_animation();
                    self.power_cache.clear();
                }
                if self.pocket_vis && !self.pocket.is_closing() {
                    self.pocket.start_close_animation();
                    self.pocket_cache.clear();
                }
                if self.mc_vis && !self.mc.is_closing() {
                    self.mc.start_close_animation(&self.palette);
                    self.mc_cache.clear();
                }
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                if self.dock.popup_anim.is_open_or_opening() {
                    self.dock.close_popup_smooth();
                }
                if self.wall_vis && !self.wall_studio.is_closing() {
                    self.wall_studio.start_close();
                }
                if self.settings_vis && !self.settings_studio.is_closing() {
                    self.settings_studio.start_close();
                }
                if self.keybinds_vis && !self.keybinds_studio.is_closing() {
                    self.keybinds_studio.start_close();
                }
                if self.emoji_vis && !self.emoji_picker.is_closing() {
                    self.emoji_picker.start_close();
                }
                if self.eq_pad_vis && !self.eq_pad.is_closing() {
                    self.eq_pad.start_close();
                }
                if self.switcher_vis && !self.switcher.is_closing() {
                    self.switcher.start_close();
                }
                if self.wheel_vis && !self.wheel.is_closing() {
                    self.wheel.start_close();
                }
                if self.stash_vis && !self.stash.is_closing() {
                    self.stash.start_close();
                }
                if self.sysmon_vis && !self.sys_monitor.is_closing() {
                    self.sys_monitor.start_close();
                }
                if self.welcome_vis && !self.welcome_tour.is_closing() {
                    self.welcome_tour.start_close();
                }
                tasks.push(self.sync_scrim());
                Task::batch(tasks)
            }
            DaemonMsg::DockClockTick(dt_ms) => {
                if let Some((summary, body)) = self.dock.timer.advance(dt_ms) {
                    Self::send_toast_bg(summary, body);
                }
                Task::none()
            }
            DaemonMsg::ClipLoaded(res) => {
                match res {
                    Ok(entries) => {
                        self.dock.clip_missing = false;
                        self.dock.clip_entries = entries;
                    }
                    Err(()) => {
                        self.dock.clip_missing = true;
                        self.dock.clip_entries.clear();
                    }
                }
                Task::none()
            }
            DaemonMsg::ClipSnapshotLoaded(snap) => {
                self.launcher.clips = snap.items.clone();
                self.clip_studio.set_snapshot(snap);
                if self.launcher_vis && self.launcher.omni_mode() {
                    if self.launcher.is_transitioning() {
                        self.launcher_dirty = true;
                    } else {
                        self.launcher.redraw_screen(&self.palette);
                    }
                }
                Task::none()
            }
            DaemonMsg::TranslateLoaded(q, res) => {
                if self.launcher.query.trim() == q {
                    self.launcher.tr_loading = false;
                    if let Some(translated) = res {
                        self.launcher.tr_cache = Some((q, translated));
                    }
                    if self.launcher_vis {
                        self.launcher.redraw_screen(&self.palette);
                    }
                }
                Task::none()
            }
            DaemonMsg::ClockTick => Task::none(),
            DaemonMsg::ConfigLoaded(cfg) => {
                let mut tasks = Vec::new();
                if self.apply_shell_config(cfg) {
                    tasks.push(self.reposition_dock_surface());
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                tasks.push(self.sync_bar_mode());
                tasks.push(self.reposition_hud_surface());
                tasks.push(self.sync_desktop_widgets_surface());
                Task::batch(tasks)
            }
            DaemonMsg::SmartModeLoaded(m) => {
                let want_hud = m.hud_visible;
                self.modes = m;
                self.set_hud_visible(want_hud)
            }
            DaemonMsg::WallpapersLoaded(snap) => {
                self.wall_studio.set_snapshot(snap);
                Task::none()
            }
            DaemonMsg::WallhavenLoaded(res) => {
                self.wall_studio.set_wallhaven(res);
                Task::none()
            }
            DaemonMsg::LyricsLoaded(snap) => {
                self.lyrics = snap;
                Task::none()
            }
            DaemonMsg::LyricsTick => Task::none(),
            DaemonMsg::DesktopVizTick => {
                self.desktop_widgets.step_phase(0.016);
                Task::none()
            }
            DaemonMsg::Hud(msg) => match msg {
                HudMsg::DragStart => {
                    self.hud_edit.begin_drag();
                    Task::none()
                }
                HudMsg::FinishMove => self.set_hud_edit_mode(false),
                HudMsg::ResetPos => {
                    self.hud_edit.reset();
                    Task::none()
                }
                HudMsg::HideNow => {
                    self.hud_edit.edit_mode = false;
                    self.hud_edit.end_drag();
                    let mut cfg = self.shell_cfg.clone();
                    cfg.game_hud_on_game = false;
                    self.apply_shell_config(cfg.clone());
                    Task::batch([
                        Self::save_config_task(cfg),
                        Self::set_smart_mode_task(None, None, Some(false)),
                        self.set_hud_visible(false),
                    ])
                }
            },
            DaemonMsg::Desktop(msg) => match msg {
                DesktopMsg::ToggleAutoSuspend => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.desktop_auto_suspend = !cfg.desktop_auto_suspend;
                    self.apply_shell_config(cfg.clone());
                    self.desktop_widgets.status_hint = Some(if cfg.desktop_auto_suspend {
                        "Auto-Hide aktif: 0% CPU saat ada window terbuka".into()
                    } else {
                        "Always On aktif: widget selalu tampil di wallpaper".into()
                    });
                    Task::batch([Self::save_config_task(cfg), self.sync_desktop_widgets_surface()])
                }
                DesktopMsg::LyricsTogglePlay => self.handle_view_action(ViewAction::MediaToggle),
                DesktopMsg::LyricsNudge(d) => {
                    self.handle_view_action(ViewAction::MediaLyricsNudge(d))
                }
                DesktopMsg::ExitEditMode => {
                    self.desktop_widgets.handle_msg(msg);
                    self.sync_desktop_widgets_surface()
                }
                other => {
                    self.desktop_widgets.handle_msg(other);
                    if self.desktop_widgets.is_enabled(WidgetKind::Lyrics) {
                        return self.maybe_fetch_lyrics(false);
                    }
                    Task::none()
                }
            },
            DaemonMsg::Keybinds(msg) => match msg {
                KeybindsMsg::Noop => Task::none(),
                KeybindsMsg::Close => {
                    self.keybinds_studio.start_close();
                    Task::none()
                }
                KeybindsMsg::Refresh => {
                    self.keybinds_studio.reload();
                    Task::none()
                }
                KeybindsMsg::QueryChanged(q) => {
                    self.keybinds_studio.query = q;
                    Task::none()
                }
                KeybindsMsg::SetFilter(f) => {
                    self.keybinds_studio.filter = f;
                    Task::none()
                }
                KeybindsMsg::SetViewMode(m) => {
                    self.keybinds_studio.view_mode = m;
                    Task::none()
                }
                KeybindsMsg::SelectVisualKey(k) => {
                    self.keybinds_studio.selected_key = k;
                    Task::none()
                }
                KeybindsMsg::RunBind(idx) => {
                    if let Some(entry) = self.keybinds_studio.entries.get(idx).cloned() {
                        self.keybinds_studio.start_close();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(120));
                            execute_keybind(&entry);
                        });
                    }
                    Task::none()
                }
            },
            DaemonMsg::Emoji(msg) => match msg {
                EmojiMsg::Noop => Task::none(),
                EmojiMsg::Close => {
                    self.emoji_picker.start_close();
                    Task::none()
                }
                EmojiMsg::QueryChanged(q) => {
                    self.emoji_picker.query = q;
                    Task::none()
                }
                EmojiMsg::SetCat(cat) => {
                    self.emoji_picker.cat = cat;
                    self.emoji_picker.query.clear();
                    Task::none()
                }
                EmojiMsg::ToggleAutoPaste => {
                    self.emoji_picker.auto_paste = !self.emoji_picker.auto_paste;
                    Task::none()
                }
                EmojiMsg::Pick(glyph) => {
                    self.emoji_picker.record_recent(&glyph);
                    let do_paste = self.emoji_picker.auto_paste;
                    self.emoji_picker.start_close();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                copy_text_to_clipboard(&glyph);
                                if do_paste {
                                    spawn_delayed_auto_paste();
                                }
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
            },
            DaemonMsg::EqPad(msg) => match msg {
                EqPadMsg::Noop => Task::none(),
                EqPadMsg::Close => {
                    self.eq_pad.start_close();
                    Task::none()
                }
                EqPadMsg::SelectBand(i) => {
                    self.eq_pad.selected_band = i.min(9);
                    Task::none()
                }
                EqPadMsg::StepBand(d) => {
                    self.eq_pad.step_band(d);
                    Task::none()
                }
                EqPadMsg::NudgeSelectedGain(delta) => {
                    let idx = self.eq_pad.selected_band.min(9);
                    let cur = self
                        .audio
                        .easyeffects
                        .bands
                        .get(idx)
                        .map(|b| b.gain)
                        .unwrap_or(0.0);
                    self.eq_pad
                        .kick_left_stick(0.0, if delta > 0.0 { -0.85 } else { 0.85 });
                    self.handle_view_action(ViewAction::MediaSetBand(idx, cur + delta, true))
                }
                EqPadMsg::ResetSelectedBand => {
                    let idx = self.eq_pad.selected_band.min(9);
                    self.handle_view_action(ViewAction::MediaSetBand(idx, 0.0, true))
                }
                EqPadMsg::SetBand(i, g, commit) => {
                    self.eq_pad.selected_band = i.min(9);
                    self.handle_view_action(ViewAction::MediaSetBand(i, g, commit))
                }
                EqPadMsg::SetPreamp(db, commit) => {
                    self.handle_view_action(ViewAction::MediaSetPreamp(db, commit))
                }
                EqPadMsg::NudgePreamp(delta) => {
                    let next = (self.audio.easyeffects.input_gain + delta).clamp(-6.0, 6.0);
                    self.eq_pad
                        .kick_right_stick(0.0, if delta > 0.0 { -0.85 } else { 0.85 });
                    self.handle_view_action(ViewAction::MediaSetPreamp(next, true))
                }
                EqPadMsg::ToggleBypass => self.handle_view_action(ViewAction::MediaToggleBypass),
                EqPadMsg::ApplyCurve(curve) => {
                    self.handle_view_action(ViewAction::MediaApplyCurve(curve))
                }
                EqPadMsg::CyclePreset(delta) => {
                    self.eq_pad
                        .kick_right_stick(if delta > 0 { 0.85 } else { -0.85 }, 0.0);
                    let list = &self.audio.easyeffects.presets;
                    if list.is_empty() {
                        return Task::none();
                    }
                    let cur = list
                        .iter()
                        .position(|p| p == &self.audio.easyeffects.active_preset)
                        .unwrap_or(0);
                    let next = ((cur as isize + isize::from(delta)).rem_euclid(list.len() as isize))
                        as usize;
                    let target = list[next].clone();
                    self.handle_view_action(ViewAction::MediaLoadPreset(target))
                }
                EqPadMsg::LoadPreset(name) => {
                    self.handle_view_action(ViewAction::MediaLoadPreset(name))
                }
                EqPadMsg::ToggleAutoEq => self.handle_view_action(ViewAction::MediaToggleAutoEq),
                EqPadMsg::BindAutoEq => {
                    self.handle_view_action(ViewAction::MediaBindAutoEqCurrent)
                }
                EqPadMsg::ToggleScreenTab => {
                    self.eq_pad.toggle_screen_tab();
                    Task::none()
                }
                EqPadMsg::SetScreenTab(tab) => {
                    self.eq_pad.screen_tab = tab;
                    Task::none()
                }
                EqPadMsg::RecognizeSong => self.handle_view_action(ViewAction::MediaRecognizeSong),
                EqPadMsg::OpenEasyEffects => {
                    let _ = Command::new("easyeffects").spawn();
                    self.eq_pad.start_close();
                    Task::none()
                }
            },
            DaemonMsg::GamepadTick => {
                if !self.eq_pad_vis {
                    self.gamepad.disconnect();
                    self.eq_pad.gamepad_connected = false;
                    return Task::none();
                }
                let msgs = self.gamepad.poll(Instant::now());
                self.eq_pad.gamepad_connected = self.gamepad.is_connected();
                if self.gamepad.left_stick.0.abs() > 0.02 || self.gamepad.left_stick.1.abs() > 0.02 {
                    self.eq_pad
                        .kick_left_stick(self.gamepad.left_stick.0, self.gamepad.left_stick.1);
                }
                if self.gamepad.right_stick.0.abs() > 0.02 || self.gamepad.right_stick.1.abs() > 0.02 {
                    self.eq_pad
                        .kick_right_stick(self.gamepad.right_stick.0, self.gamepad.right_stick.1);
                }
                let mut tasks = Vec::new();
                for m in msgs {
                    tasks.push(self.update(DaemonMsg::EqPad(m)));
                }
                Task::batch(tasks)
            }
            DaemonMsg::PickerCaptured(cap) => {
                let Some(shot) = cap else {
                    Self::send_toast_bg("Color Picker".into(), "Gagal menangkap layar via grim".into());
                    return Task::none();
                };
                let sz = (shot.logical_w.max(320), shot.logical_h.max(240));
                self.color_picker = Some(ColorPickerState::new(shot));
                self.picker_vis = true;
                let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                let (id, show) = spawn_overlay(
                    sz,
                    full_anchor,
                    (0, 0, 0, 0),
                    Layer::Overlay,
                    KeyboardInteractivity::Exclusive,
                    false,
                );
                self.picker_id = Some(id);
                show
            }
            DaemonMsg::Picker(msg) => match msg {
                PickerMsg::Move(x, y) => {
                    if let Some(ref mut p) = self.color_picker {
                        p.cursor = iced::Point::new(x, y);
                    }
                    Task::none()
                }
                PickerMsg::ZoomDelta(d) => {
                    if let Some(ref mut p) = self.color_picker {
                        p.adjust_zoom(d);
                    }
                    Task::none()
                }
                PickerMsg::CycleFormat => {
                    if let Some(ref mut p) = self.color_picker {
                        p.format = p.format.next();
                    }
                    Task::none()
                }
                PickerMsg::Pick => {
                    if let Some(ref p) = self.color_picker {
                        let (formatted, hex) = p.current_formatted();
                        crate::color_picker::copy_text_to_clipboard(&formatted);
                        Self::send_toast_bg(
                            format!("Color Picker · {hex}"),
                            format!("Disalin ke clipboard: {formatted}"),
                        );
                    }
                    self.hide_picker()
                }
                PickerMsg::Cancel => self.hide_picker(),
            },
            DaemonMsg::Stash(msg) => match msg {
                StashMsg::Noop => Task::none(),
                StashMsg::Close => {
                    self.stash.start_close();
                    Task::none()
                }
                StashMsg::StashFocused(slot) => {
                    match self.stash.stash_focused(slot, &self.niri) {
                        Ok(txt) => Self::send_toast_bg("Stash Deck".into(), txt),
                        Err(e) => self.stash.set_status(e),
                    }
                    self.hide_stash()
                }
                StashMsg::Summon(slot) => {
                    match self.stash.summon_slot(slot, &self.niri) {
                        Ok(txt) => Self::send_toast_bg("Stash Deck".into(), txt),
                        Err(e) => self.stash.set_status(e),
                    }
                    self.hide_stash()
                }
                StashMsg::ClearSlot(slot) => {
                    self.stash.clear_slot(slot);
                    Task::none()
                }
                StashMsg::ToggleSlot(slot) => {
                    let occupied = self
                        .stash
                        .slots
                        .get(slot.saturating_sub(1) as usize)
                        .is_some_and(|s| s.is_occupied());
                    if occupied {
                        self.update(DaemonMsg::Stash(StashMsg::Summon(slot)))
                    } else {
                        self.update(DaemonMsg::Stash(StashMsg::StashFocused(slot)))
                    }
                }
            },
            DaemonMsg::Wheel(msg) => match msg {
                WheelMsg::Hover(idx) => {
                    if let Some(i) = idx {
                        self.wheel.select_index(i);
                    }
                    Task::none()
                }
                WheelMsg::Cancel => {
                    self.wheel.start_close();
                    Task::none()
                }
                WheelMsg::Activate(action) => {
                    let close = self.hide_wheel();
                    let run = match action {
                        WheelAction::Snip => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "screenshot".into(),
                            title: None,
                            value: None,
                        })),
                        WheelAction::Ocr => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "screenshot".into(),
                            title: Some("ocr".into()),
                            value: None,
                        })),
                        WheelAction::Picker => self.open_picker(),
                        WheelAction::Wallpapers => self.toggle_wallpapers(),
                        WheelAction::ControlHub => {
                            self.update(DaemonMsg::IpcRequest(Request::UiShow {
                                panel: "control".into(),
                                title: None,
                                value: None,
                            }))
                        }
                        WheelAction::EqPad => self.toggle_eq_pad(),
                        WheelAction::Clipboard => self.toggle_clipboard_studio(),
                        WheelAction::Lock => {
                            run_power_action(crate::PowerAction::Lock);
                            Task::none()
                        }
                    };
                    Task::batch([close, run])
                }
            },
            DaemonMsg::Switcher(msg) => match msg {
                SwitcherMsg::Noop => Task::none(),
                SwitcherMsg::Close => {
                    self.switcher.start_close();
                    Task::none()
                }
                SwitcherMsg::Activate(id) => {
                    self.switcher.start_close();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::NiriFocusWindow { id });
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                SwitcherMsg::ActivateSelected => {
                    if let Some(id) = self.switcher.selected_window_id() {
                        return self.update(DaemonMsg::Switcher(SwitcherMsg::Activate(id)));
                    }
                    self.switcher.start_close();
                    Task::none()
                }
                SwitcherMsg::CloseWindow(id) => {
                    self.switcher.entries.retain(|e| e.id != id);
                    if !self.switcher.entries.is_empty() {
                        self.switcher.selected =
                            self.switcher.selected.min(self.switcher.entries.len() - 1);
                    } else {
                        self.switcher.selected = 0;
                    }
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::NiriCloseWindow { id });
                            })
                            .await;
                        },
                        |()| DaemonMsg::NiriEvent,
                    )
                }
                SwitcherMsg::CloseSelected => {
                    if let Some(id) = self.switcher.selected_window_id() {
                        return self.update(DaemonMsg::Switcher(SwitcherMsg::CloseWindow(id)));
                    }
                    Task::none()
                }
            },
            DaemonMsg::SysMonTick => {
                if self.sysmon_vis {
                    Self::fetch_sysmon_task()
                } else {
                    Task::none()
                }
            }
            DaemonMsg::SysMonLoaded(snap) => {
                self.sys_monitor.push_snapshot(snap);
                Task::none()
            }
            DaemonMsg::SysKillDone(res) => {
                match res {
                    Ok(m) => self.sys_monitor.set_status(m),
                    Err(e) => self.sys_monitor.set_status(e),
                }
                Self::fetch_sysmon_task()
            }
            DaemonMsg::SysMon(msg) => match msg {
                SysMonMsg::Noop => Task::none(),
                SysMonMsg::Close => {
                    self.sys_monitor.start_close();
                    Task::none()
                }
                SysMonMsg::Refresh => Self::fetch_sysmon_task(),
                SysMonMsg::QueryChanged(q) => {
                    self.sys_monitor.query = q;
                    Task::none()
                }
                SysMonMsg::SetSort(s) => {
                    self.sys_monitor.sort = s;
                    Task::none()
                }
                SysMonMsg::ArmKillPid(pid) => {
                    self.sys_monitor.armed_kill = Some((pid, Instant::now()));
                    Task::none()
                }
                SysMonMsg::TerminatePid(pid) => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || match rpc(&Request::SysKillProcess {
                            pid,
                            force: false,
                        }) {
                            Ok(Response::Ok { message }) => Ok(message),
                            Ok(Response::Error { message }) => Err(message),
                            Err(e) => Err(e),
                            _ => Err("Gagal mengirim SIGTERM".into()),
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    DaemonMsg::SysKillDone,
                ),
                SysMonMsg::ConfirmKillPid(pid) => {
                    self.sys_monitor.armed_kill = None;
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || match rpc(&Request::SysKillProcess {
                                pid,
                                force: true,
                            }) {
                                Ok(Response::Ok { message }) => Ok(message),
                                Ok(Response::Error { message }) => Err(message),
                                Err(e) => Err(e),
                                _ => Err("Gagal mengirim SIGKILL".into()),
                            })
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                        },
                        DaemonMsg::SysKillDone,
                    )
                }
            },
            DaemonMsg::OutputsLoaded(res, ok_msg) => {
                match res {
                    Ok(outs) => {
                        self.settings_studio.set_outputs(outs);
                        if let Some(m) = ok_msg {
                            self.settings_studio.set_status(m);
                        }
                    }
                    Err(e) => {
                        self.settings_studio.set_status(format!("Display error: {e}"));
                    }
                }
                Task::none()
            }
            DaemonMsg::Welcome(msg) => match msg {
                WelcomeMsg::Noop => Task::none(),
                WelcomeMsg::Close => {
                    self.welcome_tour.start_close();
                    Task::none()
                }
                WelcomeMsg::Finish => {
                    self.welcome_tour.start_close();
                    let mut cfg = self.shell_cfg.clone();
                    cfg.welcome_seen = true;
                    self.apply_shell_config(cfg.clone());
                    Self::save_config_task(cfg)
                }
                WelcomeMsg::Next => {
                    self.welcome_tour.next_slide();
                    Task::none()
                }
                WelcomeMsg::Prev => {
                    self.welcome_tour.prev_slide();
                    Task::none()
                }
                WelcomeMsg::Goto(i) => {
                    self.welcome_tour.slide = i.min(crate::welcome_tour::TOTAL_SLIDES - 1);
                    Task::none()
                }
                WelcomeMsg::SetThemeMode(mode) => {
                    let preset = self.shell_cfg.theme_preset.clone();
                    let custom = self.shell_cfg.custom_palette.clone();
                    let mut cfg = self.shell_cfg.clone();
                    cfg.theme_mode = mode.clone();
                    self.apply_shell_config(cfg.clone());
                    Task::batch([
                        Self::save_config_task(cfg),
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    match rpc(&Request::ThemeSetPreset {
                                        preset,
                                        mode,
                                        custom_colors: Some(custom),
                                    }) {
                                        Ok(Response::ThemePalette(p)) => Some(p),
                                        _ => None,
                                    }
                                })
                                .await
                                .ok()
                                .flatten()
                            },
                            |opt| match opt {
                                Some(p) => DaemonMsg::ThemeLoaded(p),
                                None => DaemonMsg::Noop,
                            },
                        ),
                    ])
                }
                WelcomeMsg::OpenWallpaperStudio => {
                    self.welcome_tour.start_close();
                    self.toggle_wallpapers_tab(Some(WallStudioTab::Themes))
                }
                WelcomeMsg::OpenEqPad => {
                    self.welcome_tour.start_close();
                    self.toggle_eq_pad()
                }
                WelcomeMsg::OpenDesktopEdit => {
                    self.welcome_tour.start_close();
                    self.desktop_widgets.edit_mode = true;
                    self.sync_desktop_widgets_surface()
                }
                WelcomeMsg::OpenSysMonitor => {
                    self.welcome_tour.start_close();
                    self.toggle_sysmon()
                }
            },
            DaemonMsg::ShazamDone(res) => {
                self.shazam_busy = false;
                match res {
                    Ok(msg) => Self::send_toast_bg("Music Recognition".into(), msg),
                    Err(err) => Self::send_toast_bg("Music Recognition".into(), err),
                }
                Task::none()
            }
            DaemonMsg::WallStudio(msg) => match msg {
                WallStudioMsg::Noop => Task::none(),
                WallStudioMsg::Close => {
                    self.wall_studio.start_close();
                    Task::none()
                }
                WallStudioMsg::Refresh => {
                    self.wall_studio.status_override = None;
                    if self.wall_studio.tab == WallStudioTab::Wallhaven {
                        return self.fetch_wallhaven_task();
                    }
                    self.wall_studio.busy = true;
                    Self::fetch_wallpapers_task()
                }
                WallStudioMsg::SetTab(tab) => {
                    // Switching tabs also prunes thumbnail handles that are no
                    // longer in the active tab's result set (bounded RAM).
                    self.wall_studio.set_tab(tab);
                    if tab == WallStudioTab::Wallhaven {
                        let mut tasks = vec![focus(WidgetId::new(WALLHAVEN_SEARCH_ID))];
                        if self.wall_studio.wallhaven.items.is_empty() {
                            tasks.push(self.fetch_wallhaven_task());
                        }
                        return Task::batch(tasks);
                    }
                    Task::none()
                }
                WallStudioMsg::WallhavenQueryChanged(q) => {
                    self.wall_studio.wallhaven_query = q;
                    Task::none()
                }
                WallStudioMsg::WallhavenSubmit => {
                    self.wall_studio.wallhaven_page = 1;
                    self.wall_studio.status_override = None;
                    self.fetch_wallhaven_task()
                }
                WallStudioMsg::WallhavenSetSort(sort) => {
                    self.wall_studio.wallhaven_sort = sort;
                    self.wall_studio.wallhaven_page = 1;
                    self.fetch_wallhaven_task()
                }
                WallStudioMsg::WallhavenSetCategory(cat) => {
                    self.wall_studio.wallhaven_category = cat;
                    self.wall_studio.wallhaven_page = 1;
                    self.fetch_wallhaven_task()
                }
                WallStudioMsg::WallhavenPage(page) => {
                    self.wall_studio.wallhaven_page = page.max(1);
                    self.fetch_wallhaven_task()
                }
                WallStudioMsg::WallhavenDownload { id, url } => {
                    self.wall_studio.busy = true;
                    self.wall_studio.status_override =
                        Some(format!("Mengunduh wallhaven-{id} & menerapkan..."));
                    for it in &mut self.wall_studio.wallhaven.items {
                        if it.id == id {
                            it.downloaded = true;
                        }
                    }
                    let id_c = id.clone();
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let pal = match rpc(&Request::WallhavenDownload {
                                    id: id_c,
                                    url,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                };
                                let walls = match rpc(&Request::WallpaperList) {
                                    Ok(Response::Wallpapers(w)) => Some(w),
                                    _ => None,
                                };
                                (pal, walls)
                            })
                            .await
                            .ok()
                        },
                        |opt| match opt {
                            Some((Some(p), Some(w))) => Task::batch([
                                Task::done(DaemonMsg::ThemeLoaded(p)),
                                Task::done(DaemonMsg::WallpapersLoaded(w)),
                            ]),
                            Some((Some(p), None)) => Task::done(DaemonMsg::ThemeLoaded(p)),
                            Some((None, Some(w))) => Task::done(DaemonMsg::WallpapersLoaded(w)),
                            _ => Task::none(),
                        },
                    )
                    .then(|t| t)
                }
                WallStudioMsg::SetThemePreset(preset) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.theme_preset = preset.clone();
                    self.wall_studio.status_override = None;
                    self.shell_cfg.theme_preset = preset.clone();
                    self.settings_studio.config.theme_preset = preset.clone();
                    let mode = self.wall_studio.theme_mode.clone();
                    let custom_colors = if preset == "custom" {
                        Some(self.wall_studio.custom_palette.clone())
                    } else {
                        None
                    };
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset,
                                    mode,
                                    custom_colors,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::SetThemeMode(mode) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.theme_mode = mode.clone();
                    self.wall_studio.status_override = None;
                    self.shell_cfg.theme_mode = mode.clone();
                    self.settings_studio.config.theme_mode = mode.clone();
                    let preset = self.wall_studio.theme_preset.clone();
                    let custom_colors = if preset == "custom" {
                        Some(self.wall_studio.custom_palette.clone())
                    } else {
                        None
                    };
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset,
                                    mode,
                                    custom_colors,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::ShuffleCustomPalette => {
                    self.wall_studio.custom_shuffle_idx =
                        (self.wall_studio.custom_shuffle_idx + 1) % CUSTOM_PALETTE_SHUFFLES.len();
                    let next_pal: Vec<String> = CUSTOM_PALETTE_SHUFFLES
                        [self.wall_studio.custom_shuffle_idx]
                        .iter()
                        .map(|s| (*s).to_string())
                        .collect();
                    self.wall_studio.custom_palette = next_pal.clone();
                    self.wall_studio.theme_preset = "custom".into();
                    self.wall_studio.busy = true;
                    self.wall_studio.status_override =
                        Some("Palet Custom 5-Swatch baru diterapkan!".into());
                    self.shell_cfg.theme_preset = "custom".into();
                    self.shell_cfg.custom_palette = next_pal.clone();
                    let mode = self.wall_studio.theme_mode.clone();
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset: "custom".into(),
                                    mode,
                                    custom_colors: Some(next_pal),
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::SyncAllApps => {
                    self.wall_studio.busy = true;
                    self.wall_studio.status_override = Some(
                        "Sinkronisasi Vesktop/Vencord, Alacritty, Zed, Fish & Niri selesai!".into(),
                    );
                    Task::perform(
                        async {
                            tokio::task::spawn_blocking(|| {
                                let _ = rpc(&Request::ThemeSync);
                                match rpc(&Request::ThemePalette) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::Random => {
                    self.wall_studio.busy = true;
                    Task::perform(
                        async {
                            tokio::task::spawn_blocking(|| {
                                let _ = rpc(&Request::WallpaperRandom);
                                match rpc(&Request::WallpaperList) {
                                    Ok(Response::Wallpapers(w)) => w,
                                    _ => WallpaperStudioSnapshot::default(),
                                }
                            })
                            .await
                            .unwrap_or_default()
                        },
                        DaemonMsg::WallpapersLoaded,
                    )
                }
                WallStudioMsg::ApplyWallpaper(path) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.snapshot.current_path = path.clone();
                    for item in &mut self.wall_studio.snapshot.items {
                        item.active = item.path == path;
                    }
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::WallpaperApply { path });
                                match rpc(&Request::ThemePalette) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::SetScheme(scheme) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.snapshot.scheme = scheme.clone();
                    let contrast = self.wall_studio.snapshot.contrast;
                    let rgb_sync = self.wall_studio.snapshot.rgb_sync_wallpaper;
                    self.shell_cfg.matugen_scheme = scheme.clone();
                    self.settings_studio.config.matugen_scheme = scheme.clone();
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetStyle {
                                    scheme,
                                    contrast,
                                    rgb_sync_wallpaper: rgb_sync,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::SetContrast(contrast) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.snapshot.contrast = contrast;
                    let scheme = self.wall_studio.snapshot.scheme.clone();
                    let rgb_sync = self.wall_studio.snapshot.rgb_sync_wallpaper;
                    self.shell_cfg.matugen_contrast = contrast;
                    self.settings_studio.config.matugen_contrast = contrast;
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetStyle {
                                    scheme,
                                    contrast,
                                    rgb_sync_wallpaper: rgb_sync,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::ToggleRgbSync => {
                    let next = !self.wall_studio.snapshot.rgb_sync_wallpaper;
                    self.wall_studio.snapshot.rgb_sync_wallpaper = next;
                    self.shell_cfg.rgb_sync_wallpaper = next;
                    self.settings_studio.config.rgb_sync_wallpaper = next;
                    let scheme = self.wall_studio.snapshot.scheme.clone();
                    let contrast = self.wall_studio.snapshot.contrast;
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetStyle {
                                    scheme,
                                    contrast,
                                    rgb_sync_wallpaper: next,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
            },
            DaemonMsg::SettingsCmdDone(msg) => {
                self.settings_studio.set_status(msg);
                Task::none()
            }
            DaemonMsg::Settings(msg) => match msg {
                SettingsMsg::Noop => Task::none(),
                SettingsMsg::Close => {
                    self.settings_studio.start_close();
                    Task::none()
                }
                SettingsMsg::SetTab(tab) => {
                    self.settings_studio.tab = tab;
                    if tab == SettingsTab::Modes {
                        return Self::fetch_smart_modes_task();
                    }
                    if tab == SettingsTab::Display {
                        return Self::fetch_outputs_task();
                    }
                    Task::none()
                }
                SettingsMsg::SetDepth(depth) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.depth_effect = depth;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Mode kedalaman UI disimpan (efek penuh saat buka panel)");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetOsdMs(ms) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.osd_timeout_ms = ms;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Durasi OSD diubah ke {:.1}s", ms as f32 / 1000.0));
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleAutoBar => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_show_bar = !cfg.auto_show_bar;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Auto-show Top Bar diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleBarAutoHide => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bar_auto_hide = !cfg.bar_auto_hide;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.bar_auto_hide {
                        "Auto-Hide Top Bar aktif"
                    } else {
                        "Auto-Hide hanya saat fullscreen game/video"
                    });
                    Task::batch([Self::save_config_task(cfg), self.sync_bar_mode()])
                }
                SettingsMsg::ToggleAutoDock => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_show_dock = !cfg.auto_show_dock;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Auto-show Dock diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetDockPosition(pos) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.dock_position = pos.clone();
                    self.apply_shell_config(cfg.clone());
                    let label = match pos.as_str() {
                        "right" => "Samping Kanan",
                        "bottom" => "Bawah",
                        _ => "Samping Kiri",
                    };
                    self.settings_studio
                        .set_status(format!("Posisi Dock dipindah ke {label}"));
                    let mut tasks = vec![Self::save_config_task(cfg)];
                    if self.dock_vis {
                        self.dock.start_reveal();
                        tasks.push(self.reposition_dock_surface());
                    }
                    Task::batch(tasks)
                }
                SettingsMsg::SetBarStyle(style) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bar_style = style.clone();
                    self.apply_shell_config(cfg.clone());
                    let label = match style.as_str() {
                        "capsule" => "Capsule",
                        "straight" => "Straight",
                        "transparent" => "Glass",
                        _ => "Float",
                    };
                    self.settings_studio
                        .set_status(format!("Gaya Top Bar diubah ke {label}"));
                    let mut tasks = vec![Self::save_config_task(cfg)];
                    if self.bar_vis {
                        let top = self.bar_active_top();
                        self.bar_margin_top = top;
                        tasks.push(Task::done(DaemonMsg::MarginChange {
                            id: self.bar_id,
                            margin: (top, 0, 0, 0),
                        }));
                    }
                    Task::batch(tasks)
                }
                SettingsMsg::SetThemeMode(mode) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.theme_mode = mode.clone();
                    self.apply_shell_config(cfg);
                    let lbl = match mode.as_str() {
                        "darker" => "Darker (AMOLED)",
                        "light" => "Light (SekaiPop)",
                        _ => "Dark (Enamel)",
                    };
                    self.settings_studio
                        .set_status(format!("Mode tema diubah ke {lbl}"));
                    let preset = self.shell_cfg.theme_preset.clone();
                    let custom_colors = if preset == "custom" {
                        Some(self.shell_cfg.custom_palette.clone())
                    } else {
                        None
                    };
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset,
                                    mode,
                                    custom_colors,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                SettingsMsg::SetTransitionStyle(style) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.transition_style = style.clone();
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Animasi transisi diubah ke {style}"));
                    Task::batch([Self::save_config_task(cfg), self.trigger_transition(Some(&style))])
                }
                SettingsMsg::PreviewTransition => self.trigger_transition(None),
                SettingsMsg::SetLockStyle(style) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.lock_style = style.clone();
                    self.apply_shell_config(cfg.clone());
                    let lbl = if style == "poster" {
                        "Calendar Poster"
                    } else {
                        "Gacha Classic"
                    };
                    self.settings_studio
                        .set_status(format!("Gaya wibu-lock diubah ke {lbl}"));
                    Self::save_config_task(cfg)
                }
                SettingsMsg::OpenEqPad => {
                    self.settings_studio.start_close();
                    self.toggle_eq_pad()
                }
                SettingsMsg::OpenSysMonitor => {
                    self.settings_studio.start_close();
                    self.toggle_sysmon()
                }
                SettingsMsg::OpenColorPicker => {
                    self.settings_studio.start_close();
                    self.open_picker()
                }
                SettingsMsg::OpenWelcomeTour => {
                    self.settings_studio.start_close();
                    self.toggle_welcome()
                }
                SettingsMsg::ToggleBarKbLayout => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bar_show_kb_layout = !cfg.bar_show_kb_layout;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.bar_show_kb_layout {
                        "Indikator Keyboard Layout selalu tampil di Top Bar"
                    } else {
                        "Indikator Keyboard Layout otomatis tampil saat >1 layout"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::RefreshOutputs => {
                    self.settings_studio.set_status("Memuat ulang daftar monitor...");
                    Self::fetch_outputs_task()
                }
                SettingsMsg::SelectOutput(idx) => {
                    self.settings_studio.selected_output = idx;
                    self.settings_studio.sync_draft_from_selected();
                    Task::none()
                }
                SettingsMsg::SetDisplayMode(m) => {
                    self.settings_studio.display_draft.mode = Some(m);
                    Task::none()
                }
                SettingsMsg::SetDisplayScale(sc) => {
                    self.settings_studio.display_draft.scale = sc;
                    Task::none()
                }
                SettingsMsg::SetDisplayTransform(tr) => {
                    self.settings_studio.display_draft.transform = tr;
                    Task::none()
                }
                SettingsMsg::SetDisplayVrr(v) => {
                    self.settings_studio.display_draft.vrr = v;
                    Task::none()
                }
                SettingsMsg::NudgeDisplayPos(dx, dy) => {
                    self.settings_studio.display_draft.x += dx;
                    self.settings_studio.display_draft.y += dy;
                    Task::none()
                }
                SettingsMsg::ApplyDisplay(persist) => {
                    let Some(out) = self
                        .settings_studio
                        .outputs
                        .get(self.settings_studio.selected_output)
                        .cloned()
                    else {
                        return Task::none();
                    };
                    let d = self.settings_studio.display_draft.clone();
                    let name = out.name.clone();
                    let vrr = if out.vrr_supported {
                        Some(d.vrr)
                    } else {
                        None
                    };
                    let done_msg = if persist {
                        format!("Display {name} diterapkan & disimpan ke display.kdl")
                    } else {
                        format!("Display {name} diterapkan live")
                    };
                    self.settings_studio.set_status(if persist {
                        format!("Menerapkan & menyimpan {name} ke display.kdl...")
                    } else {
                        format!("Menerapkan {name} secara live...")
                    });
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::NiriApplyOutput {
                                    name,
                                    mode: d.mode,
                                    scale: Some(d.scale),
                                    x: Some(d.x),
                                    y: Some(d.y),
                                    transform: Some(d.transform),
                                    vrr,
                                    persist,
                                }) {
                                    Ok(Response::NiriOutputs { outputs }) => Ok(outputs),
                                    Ok(Response::Error { message }) => Err(message),
                                    Err(e) => Err(e),
                                    _ => Err("Gagal menerapkan pengaturan display".into()),
                                }
                            })
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                        },
                        move |res| DaemonMsg::OutputsLoaded(res, Some(done_msg)),
                    )
                }
                SettingsMsg::SelfUpdateWibu => {
                    self.settings_studio.start_close();
                    self.handle_view_action(ViewAction::UpdatesSelfUpdate)
                }
                SettingsMsg::ToggleBarUpdates => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bar_show_updates = !cfg.bar_show_updates;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Badge Arch/AUR Updates diperbarui");
                    Task::batch([Self::save_config_task(cfg), Self::fetch_wave_a_task()])
                }
                SettingsMsg::ToggleUpdatesAur => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.updates_check_aur = !cfg.updates_check_aur;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Pengecekan AUR diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleClock24h => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.clock_24h = !cfg.clock_24h;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.clock_24h {
                        "Format jam 24-jam aktif"
                    } else {
                        "Format jam 12-jam (AM/PM) aktif"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleClockSec => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.clock_seconds = !cfg.clock_seconds;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.clock_seconds {
                        "Detik pada jam Top Bar ditampilkan"
                    } else {
                        "Detik pada jam Top Bar disembunyikan"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleClipAutoPaste => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.clip_auto_paste = !cfg.clip_auto_paste;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Default Auto-Paste Clipboard disimpan");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleAutoCinema => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_cinema = !cfg.auto_cinema;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Auto Cinema Mode diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleAutoGame => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_game = !cfg.auto_game;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Auto Game Mode diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleGameHudAuto => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.game_hud_on_game = !cfg.game_hud_on_game;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Auto Game Telemetry HUD diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetHudPreset(preset) => {
                    if let Some((px, py)) = hud_preset_pos(&preset) {
                        let mut cfg = self.shell_cfg.clone();
                        cfg.hud_x = px;
                        cfg.hud_y = py;
                        self.apply_shell_config(cfg.clone());
                        self.settings_studio
                            .set_status(format!("Posisi Game HUD diubah ke {}", preset.to_ascii_uppercase()));
                        return Task::batch([Self::save_config_task(cfg), self.reposition_hud_surface()]);
                    }
                    Task::none()
                }
                SettingsMsg::EnterHudMoveMode => {
                    self.settings_studio.start_close();
                    self.set_hud_edit_mode(true)
                }
                SettingsMsg::ManualCinemaToggle => {
                    let next = !self.modes.cinema_active;
                    self.settings_studio.set_status(if next {
                        "Cinema Mode diaktifkan manual"
                    } else {
                        "Cinema Mode dimatikan"
                    });
                    Self::set_smart_mode_task(Some(next), None, None)
                }
                SettingsMsg::ManualGameToggle => {
                    let next = !self.modes.game_active;
                    self.settings_studio.set_status(if next {
                        "Game Mode diaktifkan manual"
                    } else {
                        "Game Mode dimatikan"
                    });
                    Self::set_smart_mode_task(None, Some(next), None)
                }
                SettingsMsg::ManualHudToggle => {
                    let next = !self.modes.hud_visible;
                    self.settings_studio.set_status(if next {
                        "Click-Through HUD ditampilkan"
                    } else {
                        "Click-Through HUD disembunyikan"
                    });
                    Self::set_smart_mode_task(None, None, Some(next))
                }
                SettingsMsg::ToggleDesktopWidgets => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.desktop_widgets_enabled = !cfg.desktop_widgets_enabled;
                    if !cfg.desktop_widgets_enabled {
                        self.desktop_widgets.edit_mode = false;
                    }
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.desktop_widgets_enabled {
                        "Desktop Scrapbook Widgets diaktifkan"
                    } else {
                        "Desktop Scrapbook Widgets dimatikan"
                    });
                    Task::batch([Self::save_config_task(cfg), self.sync_desktop_widgets_surface()])
                }
                SettingsMsg::ToggleDesktopAutoSuspend => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.desktop_auto_suspend = !cfg.desktop_auto_suspend;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.desktop_auto_suspend {
                        "Desktop Focus Auto-Suspend ON (0% CPU saat buka app)"
                    } else {
                        "Desktop Widgets Always On di wallpaper"
                    });
                    Task::batch([Self::save_config_task(cfg), self.sync_desktop_widgets_surface()])
                }
                SettingsMsg::OpenDesktopEdit => {
                    self.settings_studio.start_close();
                    self.desktop_widgets.edit_mode = true;
                    self.sync_desktop_widgets_surface()
                }
                SettingsMsg::ToggleRgbSync => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.rgb_sync_wallpaper = !cfg.rgb_sync_wallpaper;
                    self.apply_shell_config(cfg.clone());
                    self.wall_studio.snapshot.rgb_sync_wallpaper = cfg.rgb_sync_wallpaper;
                    self.settings_studio
                        .set_status("Wallpaper-Synced RGB Keyboard diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetBatLowPct(pct) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.battery_low_pct = pct;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Peringatan baterai lemah: {pct}%"));
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetThermalWarnC(c_deg) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.thermal_warn_c = c_deg;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Batas peringatan suhu CPU: {c_deg}°C"));
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleBtToast => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bt_connect_toast = !cfg.bt_connect_toast;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Toast koneksi Bluetooth diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::OpenWallpaperStudio => self.toggle_wallpapers(),
                SettingsMsg::CaptureDotfiles => {
                    self.settings_studio.set_status("Menjalankan wibu-setup capture...");
                    Task::perform(
                        async {
                            tokio::task::spawn_blocking(|| {
                                let ok = Command::new("wibu-setup")
                                    .arg("capture")
                                    .status()
                                    .map(|s| s.success())
                                    .unwrap_or(false);
                                if ok {
                                    "Dotfiles berhasil di-capture ke repo!".into()
                                } else {
                                    "Gagal menjalankan wibu-setup capture".into()
                                }
                            })
                            .await
                            .unwrap_or_else(|_| "Gagal menjalankan wibu-setup capture".into())
                        },
                        DaemonMsg::SettingsCmdDone,
                    )
                }
                SettingsMsg::ReloadNiri => {
                    let _ = Command::new("niri")
                        .args(["msg", "action", "load-config-file"])
                        .spawn();
                    self.settings_studio.set_status("Konfigurasi Niri dimuat ulang!");
                    Task::none()
                }
                SettingsMsg::RestartAudio => {
                    let _ = Command::new("systemctl")
                        .args(["--user", "restart", "pipewire", "wireplumber"])
                        .spawn();
                    self.settings_studio
                        .set_status("PipeWire & WirePlumber sedang di-restart...");
                    Task::none()
                }
            },
            DaemonMsg::ClipStudio(msg) => match msg {
                ClipStudioMsg::Noop => Task::none(),
                ClipStudioMsg::Close => {
                    self.clip_studio.start_close();
                    Task::none()
                }
                ClipStudioMsg::Refresh => Self::fetch_clipboard_studio_task(),
                ClipStudioMsg::QueryChanged(q) => {
                    self.clip_studio.query = q;
                    self.clip_studio.selected_idx = 0;
                    self.clip_studio.clamp_selection();
                    Task::none()
                }
                ClipStudioMsg::ClearQuery => {
                    self.clip_studio.query.clear();
                    self.clip_studio.selected_idx = 0;
                    focus(WidgetId::new(CLIP_SEARCH_ID))
                }
                ClipStudioMsg::SetFilter(f) => {
                    self.clip_studio.filter = f;
                    self.clip_studio.selected_idx = 0;
                    self.clip_studio.clamp_selection();
                    Task::none()
                }
                ClipStudioMsg::ToggleAutoPaste => {
                    self.clip_studio.auto_paste = !self.clip_studio.auto_paste;
                    self.clip_studio.set_hint(if self.clip_studio.auto_paste {
                        "Auto-Paste AKTIF — klik item langsung paste (Ctrl+V)"
                    } else {
                        "Copy Only — klik item hanya menyalin ke clipboard"
                    });
                    Task::none()
                }
                ClipStudioMsg::ClearUnpinnedClick => {
                    let armed = self
                        .clip_studio
                        .confirm_clear_at
                        .map(|t| t.elapsed() < Duration::from_secs(4))
                        .unwrap_or(false);
                    if armed {
                        self.clip_studio.confirm_clear_at = None;
                        self.clip_studio
                            .set_hint("Riwayat non-pin dibersihkan (Pinned aman!)");
                        Task::perform(
                            async {
                                tokio::task::spawn_blocking(|| {
                                    match rpc(&Request::ClipClearUnpinned) {
                                        Ok(Response::Clipboard(s)) => s,
                                        _ => ClipboardSnapshot::default(),
                                    }
                                })
                                .await
                                .unwrap_or_default()
                            },
                            DaemonMsg::ClipSnapshotLoaded,
                        )
                    } else {
                        self.clip_studio.confirm_clear_at = Some(Instant::now());
                        self.clip_studio
                            .set_hint("Klik WIPE? sekali lagi untuk hapus riwayat non-pin");
                        Task::none()
                    }
                }
                ClipStudioMsg::SelectIndex(idx) => {
                    self.clip_studio.selected_idx = idx;
                    Task::none()
                }
                ClipStudioMsg::ActivateItem {
                    id,
                    force_copy_only,
                } => {
                    let do_paste = self.clip_studio.auto_paste && !force_copy_only && !self.shift_held;
                    self.clip_studio.start_close();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::ClipCopy { id });
                                if do_paste {
                                    spawn_delayed_auto_paste();
                                }
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                ClipStudioMsg::PinToggle(id) => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || match rpc(&Request::ClipPinToggle { id }) {
                            Ok(Response::Clipboard(s)) => s,
                            _ => ClipboardSnapshot::default(),
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ClipSnapshotLoaded,
                ),
                ClipStudioMsg::DeleteItem(id) => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || match rpc(&Request::ClipDelete { id }) {
                            Ok(Response::Clipboard(s)) => s,
                            _ => ClipboardSnapshot::default(),
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ClipSnapshotLoaded,
                ),
                ClipStudioMsg::SnippetPaste(snip) => {
                    let do_paste = self.clip_studio.auto_paste && !self.shift_held;
                    self.clip_studio.start_close();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                copy_text_to_clipboard(&snip);
                                if do_paste {
                                    spawn_delayed_auto_paste();
                                }
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                ClipStudioMsg::ScratchAction(act) => {
                    let is_edit = act.is_edit();
                    self.clip_studio.scratch_content.perform(act);
                    if is_edit {
                        self.clip_studio.scratch_dirty = true;
                        let body = self.clip_studio.scratch_content.text();
                        return Task::perform(
                            async move {
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = rpc(&Request::ScratchpadSave { text: body });
                                })
                                .await;
                            },
                            |()| DaemonMsg::Noop,
                        );
                    }
                    Task::none()
                }
                ClipStudioMsg::ScratchCopyAll => {
                    let body = self.clip_studio.scratch_content.text();
                    if !body.trim().is_empty() {
                        copy_text_to_clipboard(&body);
                        self.clip_studio.set_hint("Seluruh catatan Scratchpad disalin!");
                    }
                    Task::none()
                }
                ClipStudioMsg::ScratchClear => {
                    self.clip_studio.scratch_content = iced::widget::text_editor::Content::new();
                    self.clip_studio.scratch_dirty = false;
                    self.clip_studio.set_hint("Scratchpad dibersihkan");
                    Task::perform(
                        async {
                            let _ = tokio::task::spawn_blocking(|| {
                                let _ = rpc(&Request::ScratchpadSave { text: String::new() });
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
            },
            DaemonMsg::Dock(msg) => {
                match msg {
                    DockMsg::Noop => {}
                    DockMsg::PointerEnter => {
                        self.dock.on_pointer_enter();
                        return self.sync_dock_input_region(false);
                    }
                    DockMsg::PointerExit => {
                        self.dock.on_pointer_exit();
                    }
                    DockMsg::HoverKey(k) => {
                        self.dock.hovered_key = k;
                    }
                    DockMsg::ToolSearch => {
                        return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "launcher".into(),
                            title: None,
                            value: None,
                        }));
                    }
                    DockMsg::ToolFiles => {
                        return self.open_dock_files_popup(FilesTab::QuickFiles);
                    }
                    DockMsg::FilesSelectTab(tab) => {
                        self.dock.files_tab = tab;
                        if tab == FilesTab::QuickFiles {
                            self.dock.refresh_quick_files();
                        }
                    }
                    DockMsg::FilesSelectFolder(folder) => {
                        self.dock.files_folder = folder;
                        self.dock.refresh_quick_files();
                    }
                    DockMsg::FilesOpenPath(path) => {
                        let _ = Command::new("xdg-open").arg(&path).spawn();
                        self.dock.close_popup_smooth();
                    }
                    DockMsg::FilesCopyUri(path) => {
                        copy_file_uris(std::slice::from_ref(&path));
                        let name = std::path::Path::new(&path)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or(path);
                        Self::send_toast_bg("URI Disalin".into(), name);
                    }
                    DockMsg::FilesPinToShelf { name, path } => {
                        self.dock.add_shelf_entry("file", name.clone(), path);
                        Self::send_toast_bg("Wibu Shelf".into(), format!("Disimpan: {name}"));
                    }
                    DockMsg::FilesOpenThunar => {
                        let dir = self.dock.files_folder.dir_path();
                        let _ = Command::new("thunar").arg(dir).spawn();
                        self.dock.close_popup_smooth();
                    }
                    DockMsg::ShelfAddClipboard => {
                        if let Ok(out) = Command::new("wl-paste").arg("--no-newline").output() {
                            let raw = String::from_utf8_lossy(&out.stdout).to_string();
                            if let Some((kind, label, payload)) =
                                classify_clipboard_for_shelf(&raw)
                            {
                                self.dock.add_shelf_entry(kind, label.clone(), payload);
                                Self::send_toast_bg(
                                    "Wibu Shelf".into(),
                                    format!("Ditambahkan: {label}"),
                                );
                            }
                        }
                    }
                    DockMsg::ShelfCopyAllUri => {
                        let files: Vec<String> = self
                            .dock
                            .shelf_items
                            .iter()
                            .filter(|s| s.kind == "file")
                            .map(|s| s.payload.clone())
                            .collect();
                        if files.is_empty() {
                            Self::send_toast_bg(
                                "Wibu Shelf".into(),
                                "Belum ada item file di Shelf.".into(),
                            );
                        } else {
                            let n = files.len();
                            copy_file_uris(&files);
                            Self::send_toast_bg(
                                "Wibu Shelf".into(),
                                format!("{n} file URI disalin (siap paste ke Discord/Browser)"),
                            );
                        }
                    }
                    DockMsg::ShelfCopyItem(kind, payload) => {
                        if kind == "file" {
                            copy_file_uris(&[payload]);
                        } else {
                            copy_text_to_clipboard(&payload);
                        }
                        Self::send_toast_bg("Wibu Shelf".into(), "Item disalin ke clipboard.".into());
                    }
                    DockMsg::ShelfOpenItem(payload) => {
                        if payload.starts_with('/')
                            || payload.starts_with("http://")
                            || payload.starts_with("https://")
                        {
                            let _ = Command::new("xdg-open").arg(&payload).spawn();
                            self.dock.close_popup_smooth();
                        } else {
                            copy_text_to_clipboard(&payload);
                            Self::send_toast_bg("Wibu Shelf".into(), "Catatan disalin.".into());
                        }
                    }
                    DockMsg::ShelfRemove(id) => {
                        self.dock.remove_shelf_item(id);
                    }
                    DockMsg::ShelfClear => {
                        self.dock.clear_shelf();
                    }
                    DockMsg::ToolMcTablet => {
                        return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "mc".into(),
                            title: None,
                            value: None,
                        }));
                    }
                    DockMsg::ToolPocketPhone => {
                        return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "pocket".into(),
                            title: None,
                            value: None,
                        }));
                    }
                    DockMsg::ToolClipboard => {
                        return self.toggle_clipboard_studio();
                    }
                    DockMsg::ToolTimer => {
                        let close_others = self.close_competing_overlays("dock_popup");
                        let was_active = self.dock.has_popup();
                        self.dock.set_popup(DockPopup::Timer);
                        let mut tasks = vec![close_others];
                        if !was_active && self.dock.has_popup() {
                            tasks.push(self.sync_dock_popup_surface());
                        }
                        return Task::batch(tasks);
                    }
                    DockMsg::ClosePopup => {
                        self.dock.close_popup_smooth();
                        return Task::none();
                    }
                    DockMsg::ClipRefresh => {
                        return Self::fetch_cliphist_task();
                    }
                    DockMsg::ClipCopy { id, is_image } => {
                        copy_cliphist_entry(&id, is_image);
                        self.dock.close_popup_smooth();
                        Self::send_toast_bg(
                            "Clipboard".into(),
                            if is_image {
                                "Gambar disalin kembali ke clipboard.".into()
                            } else {
                                "Teks disalin kembali ke clipboard.".into()
                            },
                        );
                        return Task::none();
                    }
                    DockMsg::ClipDelete(id) => {
                        delete_cliphist_entry(&id);
                        self.dock.clip_entries.retain(|e| e.id != id);
                    }
                    DockMsg::TimerSelectTab(tab) => {
                        self.dock.timer.tab = tab;
                    }
                    DockMsg::TimerSetPreset(mins) => {
                        self.dock.timer.timer_running = false;
                        self.dock.timer.timer_total_secs = mins * 60;
                        self.dock.timer.timer_left_ms = mins * 60 * 1000;
                    }
                    DockMsg::TimerToggle => {
                        if self.dock.timer.timer_left_ms == 0 {
                            self.dock.timer.timer_left_ms = self.dock.timer.timer_total_secs * 1000;
                        }
                        self.dock.timer.timer_running = !self.dock.timer.timer_running;
                    }
                    DockMsg::TimerReset => {
                        self.dock.timer.timer_running = false;
                        self.dock.timer.timer_left_ms = self.dock.timer.timer_total_secs * 1000;
                    }
                    DockMsg::SwToggle => {
                        self.dock.timer.sw_running = !self.dock.timer.sw_running;
                    }
                    DockMsg::SwLap => {
                        if self.dock.timer.sw_elapsed_ms > 0 {
                            self.dock.timer.sw_laps.push(self.dock.timer.sw_elapsed_ms);
                        }
                    }
                    DockMsg::SwReset => {
                        self.dock.timer.sw_running = false;
                        self.dock.timer.sw_elapsed_ms = 0;
                        self.dock.timer.sw_laps.clear();
                    }
                    DockMsg::PomoToggle => {
                        if self.dock.timer.pomo_left_ms == 0 {
                            self.dock.timer.pomo_left_ms = self.dock.timer.pomo_phase.secs() * 1000;
                        }
                        self.dock.timer.pomo_running = !self.dock.timer.pomo_running;
                    }
                    DockMsg::PomoSkip => {
                        self.dock.timer.pomo_running = false;
                        self.dock.timer.pomo_phase = match self.dock.timer.pomo_phase {
                            PomoPhase::Focus => PomoPhase::ShortBreak,
                            PomoPhase::ShortBreak | PomoPhase::LongBreak => PomoPhase::Focus,
                        };
                        self.dock.timer.pomo_left_ms = self.dock.timer.pomo_phase.secs() * 1000;
                    }
                    DockMsg::PomoReset => {
                        self.dock.timer.pomo_running = false;
                        self.dock.timer.pomo_phase = PomoPhase::Focus;
                        self.dock.timer.pomo_left_ms = PomoPhase::Focus.secs() * 1000;
                    }
                    DockMsg::ClickApp {
                        window_ids,
                        launch_id,
                        ..
                    } => {
                        if let Some(&wid) = window_ids.first() {
                            let focused = self
                                .niri
                                .windows
                                .iter()
                                .find(|w| w.is_focused)
                                .map(|w| w.id);
                            let target = if window_ids.len() > 1
                                && let Some(cur) = focused
                                && let Some(pos) = window_ids.iter().position(|&id| id == cur)
                            {
                                window_ids[(pos + 1) % window_ids.len()]
                            } else {
                                wid
                            };
                            return self.handle_view_action(ViewAction::FocusWindow(target));
                        }
                        if let Some(id) = launch_id {
                            return Self::launch_app_async(id);
                        }
                    }
                    DockMsg::TogglePin => {
                        self.dock.toggle_pin();
                        let ez = self.dock.exclusive_zone(self.dock_vis);
                        let region = self.sync_dock_input_region(true);
                        return Task::batch([
                            Task::done(DaemonMsg::ExclusiveZoneChange {
                                id: self.dock_id,
                                zone_size: ez,
                            }),
                            region,
                        ]);
                    }
                    DockMsg::MediaToggle => {
                        return self.handle_view_action(ViewAction::MediaToggle);
                    }
                    DockMsg::MediaPrev => {
                        return self.handle_view_action(ViewAction::MediaPrev);
                    }
                    DockMsg::MediaNext => {
                        return self.handle_view_action(ViewAction::MediaNext);
                    }
                }
                Task::none()
            }
            DaemonMsg::NotifyTick => {
                if self.notify_vis {
                    let (_changed, empty) = self.notify.tick(Instant::now());
                    if empty {
                        return self.hide_notify();
                    }
                    let h = self.notify.used_height();
                    if h != self.notify_region_h {
                        self.notify_region_h = h;
                        if let Some(nid) = self.notify_id {
                            return Task::done(DaemonMsg::SetInputRegion {
                                id: nid,
                                callback: top_region(NOTIFY_SZ.0 as i32, h),
                            });
                        }
                    }
                }
                Task::none()
            }
            DaemonMsg::NotificationsLoaded(snap) => {
                let has_toasts = self.notify.sync_snapshot(snap, &self.launcher.apps);
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                if has_toasts {
                    let h = self.notify.used_height();
                    self.notify_region_h = h;
                    if !self.notify_vis || self.notify_id.is_none() {
                        self.notify_vis = true;
                        let (id, show) = spawn_overlay(
                            NOTIFY_SZ,
                            Anchor::Top | Anchor::Right,
                            (64, 14, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::None,
                            false,
                        );
                        self.notify_id = Some(id);
                        return show;
                    }
                    if let Some(nid) = self.notify_id {
                        return Task::done(DaemonMsg::SetInputRegion {
                            id: nid,
                            callback: top_region(NOTIFY_SZ.0 as i32, h),
                        });
                    }
                } else if self.notify_vis && self.notify.is_empty() {
                    return self.hide_notify();
                }
                Task::none()
            }
            DaemonMsg::Notify(msg) => {
                match msg {
                    NotifyMsg::DismissToast(id) => {
                        self.notify.dismiss_toast(id);
                    }
                    NotifyMsg::HoverToast(id, hov) => {
                        self.notify.set_hover(id, hov);
                    }
                }
                Task::none()
            }
            DaemonMsg::PolkitLoaded(opt) => {
                if opt.is_some() {
                    self.polkit.set_prompt(opt);
                    if !self.polkit_vis || self.polkit_id.is_none() {
                        self.polkit_vis = true;
                        let (id, show) = spawn_overlay(
                            POLKIT_SZ,
                            Anchor::empty(),
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::Exclusive,
                            false,
                        );
                        self.polkit_id = Some(id);
                        return Task::batch([show, PolkitUiState::focus_input()]);
                    }
                    return PolkitUiState::focus_input();
                } else if self.polkit_vis && !self.polkit.is_closing() {
                    self.polkit.start_close_animation();
                }
                Task::none()
            }
            DaemonMsg::Polkit(msg) => match msg {
                PolkitMsg::InputChanged(v) => {
                    self.polkit.password = v;
                    Task::none()
                }
                PolkitMsg::Submit => {
                    let Some(cookie) = self.polkit.info.as_ref().map(|i| i.cookie.clone()) else {
                        return Task::none();
                    };
                    let response = std::mem::take(&mut self.polkit.password);
                    if let Some(info) = self.polkit.info.as_mut() {
                        info.busy = true;
                    }
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::PolkitRespond { cookie, response });
                                match rpc(&Request::PolkitStatus) {
                                    Ok(Response::PolkitStatus { prompt }) => prompt,
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        DaemonMsg::PolkitLoaded,
                    )
                }
                PolkitMsg::Cancel => {
                    let cookie = self
                        .polkit
                        .info
                        .as_ref()
                        .map(|i| i.cookie.clone())
                        .unwrap_or_default();
                    self.polkit.start_close_animation();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::PolkitCancel { cookie });
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
            },
            DaemonMsg::EqTick => {
                self.eq_phase += 0.125;
                self.dock.eq_phase = self.eq_phase;
                Task::none()
            }
            DaemonMsg::SpectrumSample(bars) => {
                // Fast-attack / slow-release audio envelope for music-reactive Media bloom.
                let sum: f32 = bars.iter().copied().sum();
                let level = (sum / (bars.len().max(1) as f32) * 2.2).clamp(0.0, 1.0);
                if level > self.audio_env {
                    self.audio_env += 0.28 * (level - self.audio_env);
                } else {
                    self.audio_env *= 0.90;
                    if self.audio_env < 0.01 {
                        self.audio_env = 0.0;
                    }
                }
                self.spectrum.apply_sample(bars);
                Task::none()
            }
            DaemonMsg::MetricsTick => {
                if self.launcher_vis {
                    self.launcher.tick_metrics(&self.palette);
                }
                Task::none()
            }
            DaemonMsg::RefreshHub => Task::batch([fetch_all_task(), Self::fetch_smart_modes_task()]),
            DaemonMsg::RefreshSysCtl => Self::fetch_sysctl_task(),
            DaemonMsg::RefreshExtras => self.refresh_extras_task(),
            DaemonMsg::RefreshWeather => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        refresh_weather_cache_if_stale();
                        gather_extras()
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::ExtrasLoaded,
            ),
            DaemonMsg::RefreshWaveA => Self::fetch_wave_a_task(),
            DaemonMsg::WaveALoaded(t, p, u) => {
                self.tray = t;
                self.sync_tray_icon_cache();
                self.privacy = p;
                self.updates = u;
                Task::none()
            }
            DaemonMsg::TrayLoaded(t) => {
                self.tray = t;
                self.sync_tray_icon_cache();
                Task::none()
            }
            DaemonMsg::TrayMenuLoaded(svc, mpath, entries) => {
                if let Some((cur_s, cur_m, _)) = &self.tray_menu_target
                    && cur_s == &svc
                    && cur_m == &mpath
                {
                    self.tray_menu_entries = entries;
                }
                Task::none()
            }
            DaemonMsg::UpdatesLoaded(u) => {
                self.updates = u;
                Task::none()
            }
            DaemonMsg::ThemeChanged => Task::batch([
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| match rpc(&Request::ThemePalette) {
                            Ok(Response::ThemePalette(p)) => Some(p),
                            _ => None,
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    |opt| match opt {
                        Some(p) => DaemonMsg::ThemeLoaded(p),
                        None => DaemonMsg::Noop,
                    },
                ),
                Self::fetch_config_task(),
            ]),
            DaemonMsg::ThemeLoaded(p) => {
                let changed_visual = p.primary != self.palette.primary
                    || p.theme_mode != self.palette.theme_mode
                    || p.theme_preset != self.palette.theme_preset;
                if !p.theme_preset.is_empty() {
                    self.wall_studio.theme_preset = p.theme_preset.clone();
                    self.shell_cfg.theme_preset = p.theme_preset.clone();
                    self.settings_studio.config.theme_preset = p.theme_preset.clone();
                }
                if !p.theme_mode.is_empty() {
                    self.wall_studio.theme_mode = p.theme_mode.clone();
                    self.shell_cfg.theme_mode = p.theme_mode.clone();
                    self.settings_studio.config.theme_mode = p.theme_mode.clone();
                }
                self.palette = p;
                self.wall_studio.busy = false;
                if self.launcher_vis {
                    self.launcher.redraw_screen(&self.palette);
                    self.launcher_cache.clear();
                }
                if self.hub_vis {
                    self.redraw_hub();
                    self.hub_cache.clear();
                }
                if self.power_vis {
                    self.power.redraw(&self.palette, &self.laptop);
                    self.power_cache.clear();
                }
                if self.pocket_vis {
                    self.redraw_pocket();
                    self.pocket_cache.clear();
                }
                if self.mc_vis {
                    self.mc_cache.clear();
                }
                if self.osd_vis {
                    self.osd_cache.clear();
                }
                if changed_visual {
                    return self.trigger_transition(None);
                }
                Task::none()
            }
            DaemonMsg::NiriEvent => {
                if !self.bar_vis
                    && !self.bar_auto_hidden
                    && !self.shell_cfg.bar_auto_hide
                    && !self.hub_vis
                    && !self.dock_vis
                    && !self.shell_cfg.desktop_widgets_enabled
                    && !self.desktop_vis
                {
                    return Task::none();
                }
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            match rpc(&Request::NiriSnapshot) {
                                Ok(Response::NiriSnapshot(n)) => Some(n),
                                _ => None,
                            }
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    |opt| match opt {
                        Some(n) => DaemonMsg::NiriLoaded(n),
                        None => DaemonMsg::Noop,
                    },
                )
            }
            DaemonMsg::NiriLoaded(n) => {
                self.niri = n;
                self.record_window_mru();
                if self.switcher_vis {
                    self.switcher.sync_windows(
                        &self.niri,
                        &self.window_mru,
                        &self.launcher.apps,
                        false,
                    );
                }
                self.launcher.niri = self.niri.clone();
                self.refresh_active_icon();
                self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                if self.launcher_vis {
                    if self.launcher.is_transitioning() {
                        self.launcher_dirty = true;
                    } else {
                        self.launcher.redraw_screen(&self.palette);
                    }
                }
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                let bar_t = self.sync_bar_mode();
                let dock_t = self.sync_dock_input_region(false);
                let desk_t = self.sync_desktop_widgets_surface();
                Task::batch([bar_t, dock_t, desk_t])
            }
            DaemonMsg::DataLoaded(p, l, n) => {
                self.palette = p;
                self.laptop = l;
                self.niri = n;
                self.launcher.niri = self.niri.clone();
                self.refresh_active_icon();
                self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                if self.launcher_vis {
                    if self.launcher.is_transitioning() {
                        self.launcher_dirty = true;
                    } else {
                        self.launcher.redraw_screen(&self.palette);
                    }
                }
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                if self.power_vis {
                    if self.power.is_transitioning() {
                        self.power_dirty = true;
                    } else {
                        self.power.redraw(&self.palette, &self.laptop);
                    }
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                if self.osd_vis {
                    self.osd_cache.clear();
                }
                let bar_t = self.sync_bar_mode();
                let dock_t = self.sync_dock_input_region(false);
                let desk_t = self.sync_desktop_widgets_surface();
                Task::batch([bar_t, dock_t, desk_t])
            }
            DaemonMsg::AudioLoaded(a) => {
                self.audio = a;
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                Task::none()
            }
            DaemonMsg::SysControlLoaded(s) => {
                self.sysctl = s;
                self.hub.busy_banner = None;
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                Task::none()
            }
            DaemonMsg::ExtrasLoaded(ex) => {
                if ex.media_art_path != self.album_art_key {
                    self.album_art_key = ex.media_art_path.clone();
                    self.album_art = ex.media_art_path.as_deref().and_then(|p| {
                        std::fs::read(p)
                            .ok()
                            .filter(|b| b.len() > 256)
                            .map(iced::widget::image::Handle::from_bytes)
                    });
                    self.album_accent = ex
                        .media_art_path
                        .as_deref()
                        .and_then(crate::album_accent::extract_album_accent_path);
                }
                if !ex.media_playing {
                    self.audio_env = 0.0;
                }
                self.extras = ex;
                self.media_pos_at = Instant::now();
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                let dock_task = self.sync_dock_input_region(false);
                let want_lyrics = self.lyrics_hud_vis
                    || (self.desktop_vis && self.desktop_widgets.is_enabled(WidgetKind::Lyrics))
                    || (self.bar_popup_anim.is_active()
                        && self.bar_popup_anim.visible() == Some(BarPopup::Media)
                        && self.media_lyrics_open);
                if want_lyrics {
                    let lyr = self.maybe_fetch_lyrics(false);
                    return Task::batch([dock_task, lyr]);
                }
                dock_task
            }
            DaemonMsg::AppsRefreshed(apps) => {
                if self.launcher.is_transitioning() {
                    self.launcher.apps = apps;
                    self.launcher_dirty = true;
                } else {
                    self.launcher.set_apps(apps, &self.palette);
                    self.active_icon_cache.clear();
                    self.dock.clear_icon_cache();
                    self.switcher.clear_icon_cache();
                    self.refresh_active_icon();
                    self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                }
                Task::none()
            }
            DaemonMsg::Action(act) => self.handle_view_action(act),
            DaemonMsg::PhoneUi(ev) => {
                if !self.launcher_vis {
                    return Task::none();
                }
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.launcher.handle_hover(face, &self.palette);
                    }
                    PhoneUiEvent::ScrollWheel(dy) => {
                        self.launcher.handle_scroll(dy);
                    }
                    PhoneUiEvent::ClickOutside => {
                        if !self.launcher.is_closing() {
                            self.launcher.start_close_animation();
                            self.launcher_cache.clear();
                        }
                        return self.sync_scrim();
                    }
                    PhoneUiEvent::DragFace(_) | PhoneUiEvent::Release => {}
                    PhoneUiEvent::ClickFace(fx, fy) => match self.launcher.hit_test_face(fx, fy) {
                        PhoneHit::FilterWeb => {
                            self.launcher.filter = self.launcher.filter.toggle(LauncherFilter::Web);
                            self.launcher.selected_idx = 0;
                            self.launcher.target_scroll_y = 0.0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.clamp_selection();
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::FilterNiri => {
                            self.launcher.filter = self.launcher.filter.toggle(LauncherFilter::Panel);
                            self.launcher.selected_idx = 0;
                            self.launcher.target_scroll_y = 0.0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.clamp_selection();
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::ClearSearch => {
                            self.launcher.query.clear();
                            self.launcher.selected_idx = 0;
                            self.launcher.target_scroll_y = 0.0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.key_nav = false;
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::OmniBanner => {
                            if let Some(act) = self.launcher.omni_banner().and_then(|b| b.action) {
                                return self.execute_omni_action(act);
                            }
                            if parse_translate_query(&self.launcher.query).is_some() {
                                return self.maybe_trigger_translate();
                            }
                        }
                        PhoneHit::OmniRow(idx) => {
                            self.launcher.selected_idx = idx;
                            if let Some(act) = self.launcher.selected_omni_action() {
                                return self.execute_omni_action(act);
                            }
                        }
                        PhoneHit::AppTile(idx) => {
                            self.launcher.selected_idx = idx;
                            if let Some(id) = self.launcher.selected_entry().map(|e| e.id.clone()) {
                                self.launcher.start_close_animation();
                                self.launcher_cache.clear();
                                return Task::batch([self.sync_scrim(), Self::launch_app_async(id)]);
                            }
                        }
                        PhoneHit::SearchBox | PhoneHit::None => {}
                    },
                }
                Task::none()
            }
            DaemonMsg::HubUi(ev) => {
                if !self.hub_vis {
                    return Task::none();
                }
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.hub_last_hover_fx = face.map(|(fx, _)| fx);
                        self.hub.handle_hover(
                            face,
                            HubData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                niri: &self.niri,
                                extras: &self.extras,
                                audio: &self.audio,
                                sysctl: &self.sysctl,
                                notifs: &self.notify.snapshot,
                            },
                        );
                        Task::none()
                    }
                    PhoneUiEvent::ScrollWheel(dy) => {
                        let fx = self.hub_last_hover_fx;
                        self.hub.handle_scroll(
                            dy,
                            fx,
                            HubData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                niri: &self.niri,
                                extras: &self.extras,
                                audio: &self.audio,
                                sysctl: &self.sysctl,
                                notifs: &self.notify.snapshot,
                            },
                        );
                        Task::none()
                    }
                    PhoneUiEvent::ClickOutside => {
                        if !self.hub.is_closing() {
                            self.hub.start_close_animation();
                            self.hub_cache.clear();
                        }
                        self.sync_scrim()
                    }
                    PhoneUiEvent::Release => {
                        self.hub.end_drag();
                        Task::none()
                    }
                    PhoneUiEvent::DragFace(fx) => {
                        let hit = self.hub.handle_drag(fx);
                        self.dispatch_hub_hit(hit, true)
                    }
                    PhoneUiEvent::ClickFace(fx, fy) => {
                        let hit = self.hub.begin_click(
                            HubData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                niri: &self.niri,
                                extras: &self.extras,
                                audio: &self.audio,
                                sysctl: &self.sysctl,
                                notifs: &self.notify.snapshot,
                            },
                            fx,
                            fy,
                        );
                        self.dispatch_hub_hit(hit, false)
                    }
                }
            }
            DaemonMsg::PowerUi(ev) => {
                if !self.power_vis {
                    return Task::none();
                }
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.power.handle_hover(face, &self.palette, &self.laptop);
                        Task::none()
                    }
                    PhoneUiEvent::ScrollWheel(_) => Task::none(),
                    PhoneUiEvent::ClickOutside => {
                        if !self.power.is_closing() {
                            self.power.start_close_animation();
                            self.power_cache.clear();
                        }
                        self.sync_scrim()
                    }
                    PhoneUiEvent::DragFace(_) | PhoneUiEvent::Release => Task::none(),
                    PhoneUiEvent::ClickFace(fx, fy) => {
                        if let Some(idx) = PowerPhoneState::tile_at(fx, fy)
                            && let Some(act) = self.power.trigger_index(idx, &self.palette, &self.laptop)
                        {
                            return self.handle_view_action(ViewAction::Power(act));
                        }
                        Task::none()
                    }
                }
            }
            DaemonMsg::PocketUi(ev) => {
                if !self.pocket_vis {
                    return Task::none();
                }
                let pdata = PocketData {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    extras: &self.extras,
                    sysctl: &self.sysctl,
                    audio: &self.audio,
                    notifs: &self.notify.snapshot,
                    shell_cfg: &self.shell_cfg,
                    niri: &self.niri,
                };
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.pocket.handle_hover(face, pdata);
                        Task::none()
                    }
                    PhoneUiEvent::ScrollWheel(dy) => {
                        self.pocket.handle_scroll(dy, pdata);
                        Task::none()
                    }
                    PhoneUiEvent::ClickOutside => {
                        if !self.pocket.is_closing() {
                            self.pocket.start_close_animation();
                            self.pocket_cache.clear();
                        }
                        self.sync_scrim()
                    }
                    PhoneUiEvent::DragFace(_) | PhoneUiEvent::Release => Task::none(),
                    PhoneUiEvent::ClickFace(fx, fy) => {
                        let act = self.pocket.handle_click(fx, fy, pdata);
                        self.handle_pocket_action(act)
                    }
                }
            }
            DaemonMsg::Mc(msg) => {
                if !self.mc_vis {
                    return Task::none();
                }
                let is_close = matches!(msg, McMsg::Close);
                let out = self.mc.handle_msg(msg, &self.palette);
                self.mc_cache.clear();
                let res = self.run_mc_outcome(out);
                if is_close {
                    Task::batch([self.sync_scrim(), res])
                } else {
                    res
                }
            }
            DaemonMsg::McStream(ev) => {
                if !self.mc_vis {
                    return Task::none();
                }
                let need_scroll = self.mc.apply_stream(ev, &self.palette);
                if need_scroll {
                    McTabletState::scroll_console_to_bottom()
                } else {
                    Task::none()
                }
            }
            DaemonMsg::McJobDone(res) => {
                if !self.mc_vis {
                    return Task::none();
                }
                let follow_up = self.mc.apply_job_result(res, &self.palette);
                Task::batch(follow_up.into_iter().map(Self::spawn_mc_job))
            }
            DaemonMsg::McTimerTick => {
                if self.mc_vis {
                    self.mc.expire_timers();
                }
                Task::none()
            }
            DaemonMsg::ShotCaptured(cap, default_act, preselect_full) => {
                let Some(cap) = cap else {
                    Self::send_toast_bg("Screenshot gagal".into(), "Gagal mengambil frame layar (grim)".into());
                    return Task::none();
                };
                self.shot.open_with(cap, default_act);
                if preselect_full {
                    self.shot.select_fullscreen();
                }
                self.shot_vis = true;
                let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                let (id, show) = spawn_overlay(
                    self.shot.surface_size(),
                    full_anchor,
                    (0, 0, 0, 0),
                    Layer::Overlay,
                    KeyboardInteractivity::Exclusive,
                    false,
                );
                self.shot_id = Some(id);
                show
            }
            DaemonMsg::Shot(msg) => {
                if !self.shot_vis {
                    return Task::none();
                }
                match msg {
                    ShotMsg::PressLeft(p) => {
                        self.shot.on_press_left(p);
                        Task::none()
                    }
                    ShotMsg::PressRight(p) => {
                        self.shot.on_press_right(p);
                        Task::none()
                    }
                    ShotMsg::Move(p) => {
                        self.shot.on_move(p);
                        Task::none()
                    }
                    ShotMsg::ReleaseLeft => {
                        self.shot.on_release_left();
                        Task::none()
                    }
                    ShotMsg::ReleaseRight => {
                        if let Some(act) = self.shot.on_release_right() {
                            self.run_shot_action(act)
                        } else {
                            self.hide_shot()
                        }
                    }
                    ShotMsg::SelectFullscreen => {
                        self.shot.select_fullscreen();
                        Task::none()
                    }
                    ShotMsg::RunAction(act) => {
                        self.shot.lit_action = act;
                        self.run_shot_action(act)
                    }
                    ShotMsg::Cancel => self.hide_shot(),
                }
            }
            DaemonMsg::ShotActionDone(res) => {
                if res.show_preview {
                    self.shot_preview.show(res);
                    self.shot_preview_vis = true;
                    let (id, show) = spawn_overlay(
                        SHOT_PREVIEW_SZ,
                        Anchor::Bottom | Anchor::Right,
                        (0, 18, 18, 0),
                        Layer::Overlay,
                        KeyboardInteractivity::None,
                        false,
                    );
                    self.shot_preview_id = Some(id);
                    show
                } else {
                    Task::none()
                }
            }
            DaemonMsg::ShotPreview(msg) => {
                if !self.shot_preview_vis {
                    return Task::none();
                }
                match msg {
                    PreviewMsg::Hover(h) => {
                        self.shot_preview.set_hover(h);
                        Task::none()
                    }
                    PreviewMsg::Annotate => {
                        if let Some(path) = self.shot_preview.path.clone() {
                            std::thread::spawn(move || reuse_preview_annotate(&path));
                        }
                        self.shot_preview.start_dismiss();
                        Task::none()
                    }
                    PreviewMsg::Copy => {
                        if let Some(path) = self.shot_preview.path.clone() {
                            std::thread::spawn(move || reuse_preview_copy(&path));
                        }
                        Task::none()
                    }
                    PreviewMsg::Save => {
                        if self.shot_preview.saved {
                            return Task::none();
                        }
                        if let Some(path) = self.shot_preview.path.clone() {
                            return Task::perform(
                                async move {
                                    tokio::task::spawn_blocking(move || reuse_preview_save(&path))
                                        .await
                                        .unwrap_or(false)
                                },
                                DaemonMsg::ShotPreviewSaved,
                            );
                        }
                        Task::none()
                    }
                    PreviewMsg::Close => {
                        self.shot_preview.start_dismiss();
                        Task::none()
                    }
                }
            }
            DaemonMsg::ShotPreviewSaved(ok) => {
                if ok {
                    self.shot_preview.saved = true;
                }
                Task::none()
            }
            DaemonMsg::ShotPreviewTick => {
                if self.shot_preview_vis && self.shot_preview.tick(Instant::now()) {
                    return self.hide_shot_preview();
                }
                Task::none()
            }
            DaemonMsg::IcedEvent(ev) => {
                if let iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) = &ev {
                    self.shift_held = m.shift();
                }
                if self.hud_vis && self.hud_edit.edit_mode {
                    match &ev {
                        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position })
                            if self.hud_edit.dragging =>
                        {
                            self.hud_edit.move_drag(*position);
                            return Task::none();
                        }
                        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                            iced::mouse::Button::Left,
                        )) if self.hud_edit.dragging => {
                            self.hud_edit.end_drag();
                            return Task::none();
                        }
                        _ => {}
                    }
                }
                if self.desktop_vis && self.desktop_widgets.edit_mode {
                    match &ev {
                        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position })
                            if self.desktop_widgets.is_dragging() =>
                        {
                            self.desktop_widgets.on_cursor_moved(*position);
                            return Task::none();
                        }
                        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                            iced::mouse::Button::Left,
                        )) if self.desktop_widgets.is_dragging() => {
                            self.desktop_widgets.on_pointer_released();
                            return Task::none();
                        }
                        _ => {}
                    }
                }
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) = ev
                {
                    if self.hud_vis && self.hud_edit.edit_mode {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                            | keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                return self.set_hud_edit_mode(false);
                            }
                            keyboard::Key::Character("r") | keyboard::Key::Character("R") => {
                                self.hud_edit.reset();
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.desktop_vis && self.desktop_widgets.edit_mode {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.desktop_widgets.handle_msg(DesktopMsg::ExitEditMode);
                                return self.sync_desktop_widgets_surface();
                            }
                            keyboard::Key::Character("z") | keyboard::Key::Character("Z")
                                if modifiers.control() =>
                            {
                                self.desktop_widgets.handle_msg(DesktopMsg::Undo);
                                return Task::none();
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.keybinds_vis {
                        if matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                        ) {
                            self.keybinds_studio.start_close();
                        }
                        return Task::none();
                    }
                    if self.emoji_vis {
                        if matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                        ) {
                            self.emoji_picker.start_close();
                        }
                        return Task::none();
                    }
                    if self.picker_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                return self.update(DaemonMsg::Picker(PickerMsg::Cancel));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                return self.update(DaemonMsg::Picker(PickerMsg::CycleFormat));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                return self.update(DaemonMsg::Picker(PickerMsg::Pick));
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.stash_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.stash.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                                self.stash.step_sel(1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                                self.stash.step_sel(-1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                let slot = (self.stash.selected as u8) + 1;
                                return self.update(DaemonMsg::Stash(StashMsg::ToggleSlot(slot)));
                            }
                            keyboard::Key::Character(ch) => {
                                if let Some(d) = ch.chars().next().and_then(|c| c.to_digit(10))
                                    && (1..=3).contains(&d)
                                {
                                    return self
                                        .update(DaemonMsg::Stash(StashMsg::ToggleSlot(d as u8)));
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.wheel_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.wheel.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter)
                            | keyboard::Key::Named(keyboard::key::Named::Space) => {
                                if let Some(action) = self.wheel.selected_action() {
                                    return self.update(DaemonMsg::Wheel(WheelMsg::Activate(action)));
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight)
                            | keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                                self.wheel.step_sel(1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft)
                            | keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                                self.wheel.step_sel(-1);
                            }
                            keyboard::Key::Character(ch) => {
                                if let Some(d) = ch.chars().next().and_then(|c| c.to_digit(10))
                                    && (1..=8).contains(&d)
                                {
                                    let action = WheelAction::ALL[(d - 1) as usize];
                                    return self.update(DaemonMsg::Wheel(WheelMsg::Activate(action)));
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.switcher_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.switcher.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                return self
                                    .update(DaemonMsg::Switcher(SwitcherMsg::ActivateSelected));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                self.switcher.step(1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                self.switcher.step(-1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                self.switcher.step(if self.shift_held { -1 } else { 1 });
                            }
                            keyboard::Key::Named(keyboard::key::Named::Delete) => {
                                return self
                                    .update(DaemonMsg::Switcher(SwitcherMsg::CloseSelected));
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.sysmon_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.sys_monitor.start_close();
                            }
                            keyboard::Key::Character(s)
                                if modifiers.control() && s.eq_ignore_ascii_case("f") =>
                            {
                                return focus(WidgetId::new(SYSMON_SEARCH_ID));
                            }
                            keyboard::Key::Character(s)
                                if modifiers.control() && s.eq_ignore_ascii_case("r") =>
                            {
                                return self.update(DaemonMsg::SysMon(SysMonMsg::Refresh));
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.welcome_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.welcome_tour.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                self.welcome_tour.next_slide();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                self.welcome_tour.prev_slide();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                if self.welcome_tour.slide + 1 >= crate::welcome_tour::TOTAL_SLIDES {
                                    return self.update(DaemonMsg::Welcome(WelcomeMsg::Finish));
                                }
                                self.welcome_tour.next_slide();
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.eq_pad_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.eq_pad.start_close();
                                return Task::none();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::StepBand(-1)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::StepBand(1)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                                return self
                                    .update(DaemonMsg::EqPad(EqPadMsg::NudgeSelectedGain(1.0)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                                return self
                                    .update(DaemonMsg::EqPad(EqPadMsg::NudgeSelectedGain(-1.0)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Space) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::ToggleBypass));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::ToggleScreenTab));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::ResetSelectedBand));
                            }
                            keyboard::Key::Character("[") => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::CyclePreset(-1)));
                            }
                            keyboard::Key::Character("]") => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::CyclePreset(1)));
                            }
                            keyboard::Key::Character("0") => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::ResetSelectedBand));
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.clip_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.clip_studio.start_close();
                                return Task::none();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown)
                                if self.clip_studio.filter != ClipFilter::Notes =>
                            {
                                self.clip_studio.move_selection(1);
                                return Task::none();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp)
                                if self.clip_studio.filter != ClipFilter::Notes =>
                            {
                                self.clip_studio.move_selection(-1);
                                return Task::none();
                            }
                            keyboard::Key::Character("p") | keyboard::Key::Character("P")
                                if modifiers.control()
                                    && self.clip_studio.filter != ClipFilter::Notes =>
                            {
                                if let Some(id) = self.clip_studio.selected_item_id() {
                                    return self.update(DaemonMsg::ClipStudio(
                                        ClipStudioMsg::PinToggle(id),
                                    ));
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.wall_vis {
                        if matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                        ) {
                            self.wall_studio.start_close();
                        }
                        return Task::none();
                    }
                    if self.settings_vis {
                        if matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                        ) {
                            self.settings_studio.start_close();
                        }
                        return Task::none();
                    }
                    if self.shot_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                return self.hide_shot();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                if self.shot.has_sel {
                                    return self.run_shot_action(self.shot.lit_action);
                                }
                            }
                            keyboard::Key::Character(ch)
                                if !modifiers.control() && !modifiers.alt() && !modifiers.logo() =>
                            {
                                let low = ch.to_ascii_lowercase();
                                if low == "f" {
                                    self.shot.select_fullscreen();
                                } else {
                                    let picked = match low.as_str() {
                                        "c" => Some(ShotAction::Copy),
                                        "s" => Some(ShotAction::Save),
                                        "a" => Some(ShotAction::Annotate),
                                        "t" | "x" => Some(ShotAction::Ocr),
                                        "q" => Some(ShotAction::Qr),
                                        "v" => Some(ShotAction::VisualSearch),
                                        "r" if modifiers.shift() => Some(ShotAction::RecordAudio),
                                        "r" => Some(ShotAction::Record),
                                        "m" => Some(ShotAction::RecordAudio),
                                        _ => None,
                                    };
                                    if let Some(act) = picked {
                                        self.shot.lit_action = act;
                                        if self.shot.has_sel {
                                            return self.run_shot_action(act);
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.polkit_vis {
                        if matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::Escape)) {
                            return self.update(DaemonMsg::Polkit(PolkitMsg::Cancel));
                        }
                        return Task::none();
                    }
                    if self.mc_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                if !self.mc.is_closing() {
                                    self.mc.start_close_animation(&self.palette);
                                    self.mc_cache.clear();
                                }
                                return self.sync_scrim();
                            }
                            keyboard::Key::Character(ch)
                                if modifiers.control() && ch.eq_ignore_ascii_case("v") =>
                            {
                                return Task::perform(
                                    async {
                                        tokio::task::spawn_blocking(
                                            crate::mc_tablet::read_wayland_clipboard_text,
                                        )
                                        .await
                                        .ok()
                                        .flatten()
                                    },
                                    |opt| match opt {
                                        Some(s) => DaemonMsg::Mc(McMsg::PasteText(s)),
                                        None => DaemonMsg::Noop,
                                    },
                                );
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) if modifiers.alt() => {
                                self.mc.nudge_pose(-7.0, 0.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) if modifiers.alt() => {
                                self.mc.nudge_pose(7.0, 0.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) if modifiers.alt() => {
                                self.mc.nudge_pose(0.0, -4.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) if modifiers.alt() => {
                                self.mc.nudge_pose(0.0, 4.0, &self.palette);
                            }
                            keyboard::Key::Character("0") if modifiers.alt() => {
                                self.mc.reset_pose();
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.power_vis {
                        if let Some(act) = handle_power_key(
                            &mut self.power,
                            &self.palette,
                            &self.laptop,
                            key.as_ref(),
                            modifiers,
                        ) {
                            return self.handle_view_action(act);
                        }
                        return Task::none();
                    }
                    if self.pocket_vis {
                        let act = self.pocket.handle_key(
                            key.as_ref(),
                            modifiers,
                            text.as_deref(),
                            PocketData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                extras: &self.extras,
                                sysctl: &self.sysctl,
                                audio: &self.audio,
                                notifs: &self.notify.snapshot,
                                shell_cfg: &self.shell_cfg,
                                niri: &self.niri,
                            },
                        );
                        return self.handle_pocket_action(act);
                    }
                    if self.launcher_vis {
                        let is_enter = matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Enter)
                        );
                        if is_enter {
                            if parse_translate_query(&self.launcher.query).is_some()
                                && self
                                    .launcher
                                    .tr_cache
                                    .as_ref()
                                    .map(|(cq, _)| cq != self.launcher.query.trim())
                                    .unwrap_or(true)
                            {
                                return self.maybe_trigger_translate();
                            }
                            if let Some(act) = self.launcher.selected_omni_action() {
                                return self.execute_omni_action(act);
                            }
                        }
                        let launch_id = if is_enter {
                            self.launcher.selected_entry().map(|e| e.id.clone())
                        } else {
                            None
                        };
                        let banner_act = if is_enter && launch_id.is_none() {
                            self.launcher.omni_banner().and_then(|b| b.action)
                        } else {
                            None
                        };
                        let prev_q = self.launcher.query.clone();
                        if let Some(true) = handle_launcher_key(
                            &mut self.launcher,
                            &self.palette,
                            key.as_ref(),
                            modifiers,
                            text.as_deref(),
                            false,
                        ) {
                            if let Some(act) = banner_act {
                                return self.execute_omni_action(act);
                            }
                            self.launcher.start_close_animation();
                            self.launcher_cache.clear();
                            let scrim = self.sync_scrim();
                            if let Some(id) = launch_id {
                                return Task::batch([scrim, Self::launch_app_async(id)]);
                            }
                            return scrim;
                        }
                        if self.launcher.query != prev_q
                            && parse_translate_query(&self.launcher.query).is_some()
                        {
                            // Keep translation snappy only on explicit Enter or >=4 chars? Trigger on Enter so we never spam API on every keystroke!
                            self.launcher.tr_loading = false;
                        }
                        return Task::none();
                    }
                    if self.hub_vis {
                        if self.hub.is_typing_wifi_pw() {
                            match key.as_ref() {
                                keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                    return self.dispatch_hub_hit(HubHit::WifiPwCancel, false);
                                }
                                keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                    return self.dispatch_hub_hit(HubHit::WifiPwSubmit, false);
                                }
                                keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                                    self.hub.wifi_pw_input.pop();
                                    self.redraw_hub();
                                    return Task::none();
                                }
                                _ => {
                                    if !modifiers.control()
                                        && !modifiers.alt()
                                        && !modifiers.logo()
                                        && let Some(t) = text.as_deref()
                                    {
                                        let added: String =
                                            t.chars().filter(|c| !c.is_control()).collect();
                                        if !added.is_empty() {
                                            self.hub.wifi_pw_input.push_str(&added);
                                            self.redraw_hub();
                                        }
                                    }
                                    return Task::none();
                                }
                            }
                        }
                        match handle_hub_key(&mut self.hub, key.as_ref(), modifiers) {
                            Some(true) => {
                                self.hub.start_close_animation();
                                self.hub_cache.clear();
                                return self.sync_scrim();
                            }
                            Some(false) => {
                                self.redraw_hub();
                                if self.hub.tab == HubTab::Audio {
                                    return Self::fetch_audio_task();
                                } else if self.hub.tab == HubTab::Net {
                                    return Self::fetch_sysctl_task();
                                }
                                return Task::none();
                            }
                            None => {}
                        }
                    }
                    if self.bar_vis
                        && self.bar_popup_anim.is_open_or_opening()
                        && matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::Escape))
                    {
                        return self.handle_view_action(ViewAction::CloseBarPopup);
                    }
                    if self.dock_vis
                        && self.dock.popup_anim.is_open_or_opening()
                        && matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::Escape))
                    {
                        self.dock.close_popup_smooth();
                        return Task::none();
                    }
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn dispatch_hub_hit(&mut self, hit: HubHit, dragging: bool) -> Task<DaemonMsg> {
        match hit {
            HubHit::None => Task::none(),
            HubHit::SelectTab(tab) => {
                self.hub.set_tab(
                    tab,
                    HubData {
                        palette: &self.palette,
                        laptop: &self.laptop,
                        niri: &self.niri,
                        extras: &self.extras,
                        audio: &self.audio,
                        sysctl: &self.sysctl,
                        notifs: &self.notify.snapshot,
                    },
                );
                match tab {
                    HubTab::Audio => Self::fetch_audio_task(),
                    HubTab::Net => Self::fetch_sysctl_task(),
                    HubTab::Quick => Task::batch([Self::fetch_audio_task(), Self::fetch_sysctl_task()]),
                    HubTab::Power => Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                        DaemonMsg::DataLoaded(p, l, n)
                    }),
                }
            }
            HubHit::OpenLauncher => self.handle_view_action(ViewAction::OpenLauncher),
            HubHit::OpenPowerMenu => self.handle_view_action(ViewAction::OpenPowerMenu),
            HubHit::OpenMcTablet => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "mc".into(),
                title: None,
                value: None,
            })),
            HubHit::OpenDockClipboard => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "dock-clipboard".into(),
                title: None,
                value: None,
            })),
            HubHit::OpenMediaEq => {
                self.media_eq_open = true;
                self.media_eq_tab = 0;
                self.handle_view_action(ViewAction::ToggleBarPopup(BarPopup::Media))
            }
            HubHit::OpenEasyEffects => {
                let _ = Command::new("easyeffects").spawn();
                self.hub.start_close_animation();
                self.hub_cache.clear();
                self.sync_scrim()
            }
            HubHit::ToggleWifi => {
                let next = !self.sysctl.wifi_enabled;
                self.sysctl.wifi_enabled = next;
                self.hub.busy_banner = Some(if next { "Mengaktifkan Wi-Fi..." } else { "Mematikan Wi-Fi..." }.into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::WifiSetEnabled { enabled: next })
            }
            HubHit::WifiScan => {
                self.hub.busy_banner = Some("Memindai Wi-Fi sekitar...".into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::WifiScan)
            }
            HubHit::WifiSelect(ssid, secured, saved) => {
                if !secured || saved {
                    self.hub.busy_banner = Some(format!("Menghubungkan {ssid}..."));
                    self.redraw_hub();
                    Self::sysctl_rpc_task(Request::WifiConnect {
                        ssid,
                        password: None,
                    })
                } else {
                    self.hub.open_wifi_pw(
                        ssid,
                        HubData {
                            palette: &self.palette,
                            laptop: &self.laptop,
                            niri: &self.niri,
                            extras: &self.extras,
                            audio: &self.audio,
                            sysctl: &self.sysctl,
                            notifs: &self.notify.snapshot,
                        },
                    );
                    if let Some(hid) = self.hub_id {
                        Task::done(DaemonMsg::KeyboardInteractivityChange {
                            id: hid,
                            keyboard_interactivity: KeyboardInteractivity::Exclusive,
                        })
                    } else {
                        Task::none()
                    }
                }
            }
            HubHit::WifiPwToggleShow => {
                self.hub.wifi_pw_show = !self.hub.wifi_pw_show;
                self.redraw_hub();
                Task::none()
            }
            HubHit::WifiPwCancel => {
                self.hub.cancel_wifi_pw(HubData {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    niri: &self.niri,
                    extras: &self.extras,
                    audio: &self.audio,
                    sysctl: &self.sysctl,
                    notifs: &self.notify.snapshot,
                });
                if let Some(hid) = self.hub_id {
                    Task::done(DaemonMsg::KeyboardInteractivityChange {
                        id: hid,
                        keyboard_interactivity: KeyboardInteractivity::OnDemand,
                    })
                } else {
                    Task::none()
                }
            }
            HubHit::WifiPwSubmit => {
                let Some(ssid) = self.hub.wifi_pw_ssid.take() else {
                    return Task::none();
                };
                let pw = std::mem::take(&mut self.hub.wifi_pw_input);
                self.hub.wifi_pw_show = false;
                self.hub.busy_banner = Some(format!("Menghubungkan {ssid}..."));
                self.redraw_hub();
                let mut tasks = vec![Self::sysctl_rpc_task(Request::WifiConnect {
                    ssid,
                    password: Some(pw),
                })];
                if let Some(hid) = self.hub_id {
                    tasks.push(Task::done(DaemonMsg::KeyboardInteractivityChange {
                        id: hid,
                        keyboard_interactivity: KeyboardInteractivity::OnDemand,
                    }));
                }
                Task::batch(tasks)
            }
            HubHit::WifiDisconnect => {
                self.hub.busy_banner = Some("Memutus Wi-Fi...".into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::WifiDisconnect)
            }
            HubHit::WifiForget(ssid) => {
                self.hub.busy_banner = Some(format!("Menghapus profil {ssid}..."));
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::WifiForget { ssid })
            }
            HubHit::ToggleBt => {
                let next = !self.sysctl.bt_enabled;
                self.sysctl.bt_enabled = next;
                self.hub.busy_banner = Some(if next { "Mengaktifkan Bluetooth..." } else { "Mematikan Bluetooth..." }.into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::BtSetEnabled { enabled: next })
            }
            HubHit::BtScanToggle => {
                let next = !self.sysctl.bt_scanning;
                self.sysctl.bt_scanning = next;
                if next {
                    self.sysctl.bt_enabled = true;
                }
                self.hub.busy_banner = Some(if next { "Memindai Bluetooth sekitar..." } else { "Menghentikan scan..." }.into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::BtScan { enabled: next })
            }
            HubHit::BtToggleDevice(mac, connect) => {
                self.hub.busy_banner = Some(if connect { "Menghubungkan Bluetooth..." } else { "Memutus Bluetooth..." }.into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::BtToggleDevice { mac, connect })
            }
            HubHit::BtRemoveDevice(mac) => {
                self.hub.busy_banner = Some("Menghapus perangkat BT...".into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::BtRemoveDevice { mac })
            }
            HubHit::ToggleNightLight => {
                let next = !self.sysctl.night_light_on;
                let temp = if self.sysctl.night_light_temp >= 6500 || self.sysctl.night_light_temp == 0 {
                    4200
                } else {
                    self.sysctl.night_light_temp
                };
                self.sysctl.night_light_on = next;
                self.sysctl.night_light_temp = temp;
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::NightLightSet {
                    enabled: next,
                    temp_k: temp,
                })
            }
            HubHit::SetNightLight(enabled, temp_k) => {
                self.sysctl.night_light_on = enabled;
                self.sysctl.night_light_temp = temp_k;
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::NightLightSet { enabled, temp_k })
            }
            HubHit::ToggleCaffeine => {
                let next = !self.sysctl.caffeine_on;
                self.sysctl.caffeine_on = next;
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::CaffeineSet { enabled: next })
            }
            HubHit::ToggleAirplane => {
                let next = !self.sysctl.airplane_on;
                self.sysctl.airplane_on = next;
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::AirplaneSet { enabled: next })
            }
            HubHit::ToggleDnd => {
                self.notify.snapshot.dnd = !self.notify.snapshot.dnd;
                self.redraw_hub();
                self.handle_view_action(ViewAction::NotifyToggleDnd)
            }
            HubHit::ToggleDspBypass => {
                let next = !self.audio.easyeffects.bypassed;
                self.audio.easyeffects.bypassed = next;
                self.redraw_hub();
                Self::audio_rpc_task(Request::AudioSetEasyEffectsBypass { bypassed: next })
            }
            HubHit::ToggleMic => {
                self.extras.mic_muted = !self.extras.mic_muted;
                self.audio.source_muted = self.extras.mic_muted;
                self.redraw_hub();
                self.handle_view_action(ViewAction::ToggleMic)
            }
            HubHit::ToggleWebcam => {
                let next = !self.laptop.webcam.enabled;
                self.laptop.webcam.enabled = next;
                self.redraw_hub();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetWebcam { enabled: next });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            HubHit::ToggleDock => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "dock".into(),
                title: None,
                value: None,
            })),
            HubHit::ThemeSync => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| match rpc(&Request::ThemeSync) {
                        Ok(Response::ThemePalette(p)) => Some(p),
                        _ => None,
                    })
                    .await
                    .ok()
                    .flatten()
                },
                |opt| match opt {
                    Some(p) => DaemonMsg::ThemeLoaded(p),
                    None => DaemonMsg::Noop,
                },
            ),
            HubHit::PowerMode(m) => self.handle_view_action(ViewAction::SetPowerMode(m)),
            HubHit::FanMode(f) => self.handle_view_action(ViewAction::SetFanMode(f)),
            HubHit::SetCharge(s, e) => self.handle_view_action(ViewAction::SetCharge(s, e)),
            HubHit::KbdRgb(br, r, g, b) => {
                self.handle_view_action(ViewAction::SetKbdRgb(br, r, g, b))
            }
            HubHit::SetKbdBrightness(br) => {
                let r = self.laptop.keyboard.red.clamp(0, 255) as u8;
                let g = self.laptop.keyboard.green.clamp(0, 255) as u8;
                let b = self.laptop.keyboard.blue.clamp(0, 255) as u8;
                self.laptop.keyboard.brightness = i64::from(br);
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(60)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                self.handle_view_action(ViewAction::SetKbdRgb(br, r, g, b))
            }
            HubHit::ToggleFnLock => self.handle_view_action(ViewAction::ToggleFnLock),
            HubHit::SetBrightness(pct) => {
                self.laptop.backlight.percent = i64::from(pct);
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(55)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetBrightness { percent: pct });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            HubHit::SetVolume(pct) => {
                self.extras.volume_pct = pct;
                self.extras.volume_muted = pct == 0;
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(55)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                let pct_str = format!("{pct}%");
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let _ = Command::new("wpctl")
                                .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &pct_str])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            HubHit::ToggleMute => {
                self.extras.volume_muted = !self.extras.volume_muted;
                self.redraw_hub();
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("wpctl")
                                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            HubHit::SetMicVolume(pct) => {
                self.audio.source_vol_pct = pct;
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(65)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                Self::audio_rpc_task(Request::AudioSetSourceVolume { percent: pct })
            }
            HubHit::SetStreamVolume(id, pct) => {
                if let Some(st) = self.audio.streams.iter_mut().find(|s| s.id == id) {
                    st.volume_pct = pct;
                }
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(65)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                Self::audio_rpc_task(Request::AudioSetStreamVolume { id, percent: pct })
            }
            HubHit::ToggleStreamMute(id) => {
                if let Some(st) = self.audio.streams.iter_mut().find(|s| s.id == id) {
                    st.muted = !st.muted;
                }
                self.redraw_hub();
                Self::audio_rpc_task(Request::AudioToggleStreamMute { id })
            }
            HubHit::SelectSink(name) => {
                Self::audio_rpc_task(Request::AudioSetDefaultSink { name })
            }
            HubHit::SelectSource(name) => {
                Self::audio_rpc_task(Request::AudioSetDefaultSource { name })
            }
            HubHit::LoadPreset(name) => {
                self.audio.easyeffects.active_preset = name.clone();
                self.audio.easyeffects.bypassed = false;
                self.redraw_hub();
                Self::audio_rpc_task(Request::AudioLoadEasyEffectsPreset { name })
            }
            HubHit::ApplyCurve(curve) => self.handle_view_action(ViewAction::MediaApplyCurve(curve)),
            HubHit::MediaToggle => self.handle_view_action(ViewAction::MediaToggle),
            HubHit::MediaPrev => self.handle_view_action(ViewAction::MediaPrev),
            HubHit::MediaNext => self.handle_view_action(ViewAction::MediaNext),
            HubHit::RunCommand(cmd) => {
                if cmd == "ocr" {
                    return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                        panel: "screenshot".into(),
                        title: Some("ocr".into()),
                        value: None,
                    }));
                }
                self.handle_view_action(ViewAction::RunCommand(cmd))
            }
            HubHit::FocusWorkspace(id) => self.handle_view_action(ViewAction::FocusWorkspace(id)),
            HubHit::FocusWindow(id) => self.handle_view_action(ViewAction::FocusWindow(id)),
        }
    }

    fn handle_view_action(&mut self, act: ViewAction) -> Task<DaemonMsg> {
        match act {
            ViewAction::Noop => Task::none(),
            ViewAction::CloseBarPopup => {
                self.tray_menu_target = None;
                self.tray_menu_entries.clear();
                self.bar_popup_anim.close(Instant::now());
                Task::none()
            }
            ViewAction::SetPowerMode(m) => {
                self.laptop.mode = m.clone();
                self.redraw_hub();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetMode { mode: m });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetFanMode(f) => {
                self.laptop.fan_mode = f.clone();
                self.redraw_hub();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetFan { fan_mode: f });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetKbdRgb(brightness, r, g, b) => {
                self.laptop.keyboard.brightness = brightness as i64;
                self.laptop.keyboard.red = r as i64;
                self.laptop.keyboard.green = g as i64;
                self.laptop.keyboard.blue = b as i64;
                self.redraw_hub();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetKbd { brightness, r, g, b });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::ToggleFnLock => {
                let next = !self.laptop.keyboard.fn_lock;
                self.laptop.keyboard.fn_lock = next;
                self.redraw_hub();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetFnLock { enabled: next });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetCharge(start, end) => {
                self.laptop.battery.charge_start = start as i64;
                self.laptop.battery.charge_end = end as i64;
                self.redraw_hub();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetCharge { start, end });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::FocusWorkspace(id) => {
                // Optimistic instant highlight before RPC completes
                for ws in &mut self.niri.workspaces {
                    ws.is_focused = ws.id == id;
                    ws.is_active = ws.id == id;
                }
                self.refresh_active_icon();
                if self.hub_vis {
                    self.redraw_hub();
                }
                Task::perform(
                    async move {
                        let _ = rpc(&Request::NiriFocusWorkspace { id });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::FocusWindow(id) => {
                for w in &mut self.niri.windows {
                    w.is_focused = w.id == id;
                }
                self.refresh_active_icon();
                if self.hub_vis {
                    self.redraw_hub();
                }
                Task::perform(
                    async move {
                        let _ = rpc(&Request::NiriFocusWindow { id });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::CloseWindow(id) => {
                self.niri.windows.retain(|w| w.id != id);
                self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                self.refresh_active_icon();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::NiriCloseWindow { id });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::MediaToggle => {
                self.extras.media_playing = !self.extras.media_playing;
                self.redraw_hub();
                let pref = self.media_player_pref.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut cmd = Command::new("playerctl");
                            if let Some(p) = pref.as_deref().filter(|s| !s.is_empty()) {
                                cmd.args(["-p", p]);
                            }
                            let _ = cmd.arg("play-pause").status();
                            gather_extras_for_player(pref.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::MediaPrev => {
                let pref = self.media_player_pref.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut cmd = Command::new("playerctl");
                            if let Some(p) = pref.as_deref().filter(|s| !s.is_empty()) {
                                cmd.args(["-p", p]);
                            }
                            let _ = cmd.arg("previous").status();
                            std::thread::sleep(Duration::from_millis(80));
                            gather_extras_for_player(pref.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::MediaNext => {
                let pref = self.media_player_pref.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut cmd = Command::new("playerctl");
                            if let Some(p) = pref.as_deref().filter(|s| !s.is_empty()) {
                                cmd.args(["-p", p]);
                            }
                            let _ = cmd.arg("next").status();
                            std::thread::sleep(Duration::from_millis(80));
                            gather_extras_for_player(pref.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::MediaSeek(frac) => {
                if self.extras.media_len_secs == 0 {
                    return Task::none();
                }
                let target_secs = ((self.extras.media_len_secs as f32) * frac.clamp(0.0, 1.0))
                    .round() as u64;
                self.extras.media_pos_secs = target_secs;
                let pref = self.media_player_pref.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut cmd = Command::new("playerctl");
                            if let Some(p) = pref.as_deref().filter(|s| !s.is_empty()) {
                                cmd.args(["-p", p]);
                            }
                            let _ = cmd
                                .args(["position", &target_secs.to_string()])
                                .status();
                            gather_extras_for_player(pref.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::MediaCyclePlayer => {
                if self.extras.media_players.len() > 1 {
                    let cur = self
                        .media_player_pref
                        .as_deref()
                        .unwrap_or(&self.extras.media_player);
                    let idx = self
                        .extras
                        .media_players
                        .iter()
                        .position(|p| p == cur || p.starts_with(cur))
                        .unwrap_or(0);
                    let next = self.extras.media_players[(idx + 1) % self.extras.media_players.len()].clone();
                    self.media_player_pref = Some(next);
                    return self.refresh_extras_task();
                }
                Task::none()
            }
            ViewAction::MediaSelectPlayer(p) => {
                self.media_player_pref = Some(p);
                self.refresh_extras_task()
            }
            ViewAction::MediaToggleEq => {
                self.media_eq_open = !self.media_eq_open;
                if self.media_eq_open {
                    self.media_lyrics_open = false;
                    return Self::fetch_audio_task();
                }
                Task::none()
            }
            ViewAction::MediaToggleLyrics => {
                self.media_lyrics_open = !self.media_lyrics_open;
                if self.media_lyrics_open {
                    self.media_eq_open = false;
                    return self.maybe_fetch_lyrics(false);
                }
                Task::none()
            }
            ViewAction::MediaLyricsRefresh => self.maybe_fetch_lyrics(true),
            ViewAction::MediaLyricsNudge(delta_ms) => {
                let track_key = self.lyrics.track_key.clone();
                if track_key.is_empty() {
                    return Task::none();
                }
                self.lyrics.offset_ms = (self.lyrics.offset_ms + delta_ms).clamp(-15_000, 15_000);
                Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = rpc(&Request::LyricsNudge {
                                track_key,
                                delta_ms,
                            });
                        })
                        .await;
                    },
                    |()| DaemonMsg::Noop,
                )
            }
            ViewAction::MediaToggleFloatingLyrics => {
                let next = !self.lyrics_hud_vis;
                self.set_lyrics_hud_visible(next)
            }
            ViewAction::MediaRecognizeSong => {
                if self.shazam_busy {
                    return Task::none();
                }
                self.shazam_busy = true;
                Self::send_toast_bg(
                    "Music Recognition".into(),
                    "Mendengarkan audio desktop selama 7 detik...".into(),
                );
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| match rpc(&Request::MusicRecognize) {
                            Ok(Response::Ok { message }) => Ok(message),
                            Ok(Response::Error { message }) => Err(message),
                            _ => Err("Gagal menghubungi daemon audio".into()),
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    DaemonMsg::ShazamDone,
                )
            }
            ViewAction::MediaSetEqTab(tab) => {
                self.media_eq_tab = tab;
                Self::fetch_audio_task()
            }
            ViewAction::MediaToggleBypass => {
                let next = !self.audio.easyeffects.bypassed;
                self.audio.easyeffects.bypassed = next;
                Self::audio_rpc_task(Request::AudioSetEasyEffectsBypass { bypassed: next })
            }
            ViewAction::MediaLoadPreset(name) => {
                self.audio.easyeffects.active_preset = name.clone();
                self.audio.easyeffects.bypassed = false;
                Self::audio_rpc_task(Request::AudioLoadEasyEffectsPreset { name })
            }
            ViewAction::MediaSetBand(idx, gain, commit) => {
                if self.audio.easyeffects.bands.len() < 10 {
                    let defs = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
                    self.audio.easyeffects.bands = defs
                        .into_iter()
                        .map(|freq| wibu_proto::EqBand { freq, gain: 0.0, q: 1.414 })
                        .collect();
                }
                if let Some(b) = self.audio.easyeffects.bands.get_mut(idx) {
                    b.gain = gain.clamp(-12.0, 12.0);
                }
                let now = Instant::now();
                if commit || now.saturating_duration_since(self.eq_last_push) >= Duration::from_millis(180) {
                    self.eq_last_push = now;
                    return Self::audio_rpc_task(Request::AudioApplyEq {
                        input_gain: self.audio.easyeffects.input_gain,
                        bands: self.audio.easyeffects.bands.clone(),
                        save_as: None,
                    });
                }
                Task::none()
            }
            ViewAction::MediaSetPreamp(db, commit) => {
                self.audio.easyeffects.input_gain = db.clamp(-6.0, 6.0);
                let now = Instant::now();
                if commit || now.saturating_duration_since(self.eq_last_push) >= Duration::from_millis(180) {
                    self.eq_last_push = now;
                    return Self::audio_rpc_task(Request::AudioApplyEq {
                        input_gain: self.audio.easyeffects.input_gain,
                        bands: self.audio.easyeffects.bands.clone(),
                        save_as: None,
                    });
                }
                Task::none()
            }
            ViewAction::MediaApplyCurve(curve) => {
                let (gains, preamp) = curve.gains_and_preamp();
                let defs = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
                let bands: Vec<wibu_proto::EqBand> = defs
                    .into_iter()
                    .enumerate()
                    .map(|(i, freq)| wibu_proto::EqBand {
                        freq,
                        gain: gains[i],
                        q: 1.414,
                    })
                    .collect();
                self.audio.easyeffects.active_preset = "Wibu Live EQ".into();
                self.audio.easyeffects.input_gain = preamp;
                self.audio.easyeffects.bands = bands.clone();
                self.audio.easyeffects.bypassed = false;
                if self.hub_vis {
                    self.redraw_hub();
                }
                Self::audio_rpc_task(Request::AudioApplyEq {
                    input_gain: preamp,
                    bands,
                    save_as: None,
                })
            }
            ViewAction::MediaPresetSearch(q) => {
                self.media_preset_query = q;
                Task::none()
            }
            ViewAction::MediaPresetCategory(cat) => {
                self.media_preset_cat = cat;
                Task::none()
            }
            ViewAction::MediaOpenEasyEffects => {
                let _ = Command::new("easyeffects").spawn();
                self.bar_popup_anim.close(Instant::now());
                self.spectrum.clear();
                Task::none()
            }
            ViewAction::MediaToggleAutoEq => {
                let next_enabled = !self.audio.auto_eq.enabled;
                self.audio.auto_eq.enabled = next_enabled;
                let rules = self.audio.auto_eq.rules.clone();
                Self::audio_rpc_task(Request::AudioSetAutoEq {
                    enabled: next_enabled,
                    rules,
                })
            }
            ViewAction::MediaBindAutoEqCurrent => {
                let active_key = self.audio.auto_eq.active_device_key.clone();
                let active_label = self.audio.auto_eq.active_device_label.clone();
                let cur_preset = self.audio.easyeffects.active_preset.clone();
                if !active_key.is_empty() && !cur_preset.trim().is_empty() {
                    let mut rules = self.audio.auto_eq.rules.clone();
                    if let Some(slot) = rules.iter_mut().find(|r| r.match_key == active_key) {
                        slot.preset = cur_preset.clone();
                    } else {
                        rules.push(wibu_proto::AutoEqRule {
                            match_key: active_key,
                            label: active_label,
                            preset: cur_preset.clone(),
                        });
                    }
                    self.audio.auto_eq.enabled = true;
                    self.audio.auto_eq.rules = rules.clone();
                    return Self::audio_rpc_task(Request::AudioSetAutoEq {
                        enabled: true,
                        rules,
                    });
                }
                Task::none()
            }
            ViewAction::ToggleMic => {
                self.extras.mic_muted = !self.extras.mic_muted;
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("wpctl")
                                .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::CyclePowerMode => {
                let next = match self.laptop.mode.as_str() {
                    "battery" => "balanced",
                    "balanced" => "performance",
                    _ => "battery",
                }
                .to_string();
                self.handle_view_action(ViewAction::SetPowerMode(next))
            }
            ViewAction::ToggleBarPopup(next) => {
                let now = Instant::now();
                if next == BarPopup::None {
                    self.bar_popup_anim.close(now);
                    return Task::none();
                }
                let close_others = self.close_competing_overlays("bar_popup");
                let was_active = self.bar_popup_anim.is_active();
                let opened = self.bar_popup_anim.toggle(next, now);
                let mut tasks = vec![close_others];
                if !was_active && self.bar_popup_anim.is_active() {
                    tasks.push(self.expand_bar_for_popup());
                }
                if let Some(target) = opened {
                    tasks.push(self.fetch_bar_popup_data(target));
                }
                Task::batch(tasks)
            }
            ViewAction::NotifyToggleDnd => {
                let next = !self.notify.snapshot.dnd;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            match rpc(&Request::NotifySetDnd { enabled: next }) {
                                Ok(Response::Notifications(s)) => s,
                                _ => NotificationSnapshot::default(),
                            }
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::NotificationsLoaded,
                )
            }
            ViewAction::NotifyClear => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| match rpc(&Request::NotifyClear) {
                        Ok(Response::Notifications(s)) => s,
                        _ => NotificationSnapshot::default(),
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::NotificationsLoaded,
            ),
            ViewAction::NotifyDismiss(id) => Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || match rpc(&Request::NotifyDismiss { id }) {
                        Ok(Response::Notifications(s)) => s,
                        _ => NotificationSnapshot::default(),
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::NotificationsLoaded,
            ),
            ViewAction::WeatherSetTab(t) => {
                self.weather_tab = t;
                Task::none()
            }
            ViewAction::WeatherSetHourly(h) => {
                self.weather_hourly = h;
                Task::none()
            }
            ViewAction::WeatherRefresh => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        refresh_weather_cache(true);
                        gather_extras()
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::ExtrasLoaded,
            ),
            ViewAction::CalMonthDelta(delta) => {
                self.cal_month_offset = (self.cal_month_offset + delta).clamp(-60, 60);
                Task::none()
            }
            ViewAction::CalMonthReset => {
                self.cal_month_offset = 0;
                Task::none()
            }
            ViewAction::TrayActivate {
                service,
                path,
                secondary,
            } => {
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = rpc(&Request::TrayActivate {
                                service,
                                path,
                                secondary,
                            });
                        })
                        .await;
                    },
                    |()| DaemonMsg::Noop,
                )
            }
            ViewAction::TrayOpenMenu {
                service,
                menu_path,
                title,
            } => {
                self.tray_menu_target = Some((service.clone(), menu_path.clone(), title));
                self.tray_menu_entries.clear();
                let mut tasks = Vec::new();
                if self.bar_popup_anim.highlighted() != Some(BarPopup::Tray) {
                    tasks.push(self.handle_view_action(ViewAction::ToggleBarPopup(BarPopup::Tray)));
                }
                let s2 = service.clone();
                let m2 = menu_path.clone();
                tasks.push(Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || match rpc(&Request::TrayGetMenu {
                            service: s2.clone(),
                            menu_path: m2.clone(),
                        }) {
                            Ok(Response::TrayMenu {
                                service,
                                menu_path,
                                entries,
                            }) => (service, menu_path, entries),
                            _ => (s2, m2, Vec::new()),
                        })
                        .await
                        .unwrap_or_else(|_| (service, menu_path, Vec::new()))
                    },
                    |(s, m, e)| DaemonMsg::TrayMenuLoaded(s, m, e),
                ));
                Task::batch(tasks)
            }
            ViewAction::TrayMenuClick {
                service,
                menu_path,
                id,
            } => {
                self.tray_menu_target = None;
                self.tray_menu_entries.clear();
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = rpc(&Request::TrayMenuClick {
                                service,
                                menu_path,
                                id,
                            });
                        })
                        .await;
                    },
                    |()| DaemonMsg::Noop,
                )
            }
            ViewAction::TrayMenuBack => {
                self.tray_menu_target = None;
                self.tray_menu_entries.clear();
                Task::none()
            }
            ViewAction::TrayTogglePin(id) => Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || match rpc(&Request::TrayTogglePin { id }) {
                        Ok(Response::Tray(t)) => t,
                        _ => TraySnapshot::default(),
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::TrayLoaded,
            ),
            ViewAction::UpdatesRefresh => {
                self.updates.check_state = "checking".into();
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| match rpc(&Request::UpdatesRefresh) {
                            Ok(Response::Updates(u)) => u,
                            _ => UpdatesSnapshot::default(),
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::UpdatesLoaded,
                )
            }
            ViewAction::UpdatesUpgrade => {
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                let _ = Command::new("alacritty")
                    .args([
                        "-e",
                        "sh",
                        "-c",
                        "if command -v paru >/dev/null 2>&1; then paru -Syu; elif command -v yay >/dev/null 2>&1; then yay -Syu; else sudo pacman -Syu; fi; wibu-ctl updates refresh >/dev/null 2>&1 || true; echo ''; printf 'Selesai — tekan Enter untuk menutup... '; read _",
                    ])
                    .spawn();
                Task::none()
            }
            ViewAction::UpdatesSelfUpdate => {
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                let _ = Command::new("alacritty")
                    .args([
                        "-e",
                        "sh",
                        "-c",
                        "wibu-setup update; echo ''; printf 'Selesai — tekan Enter untuk menutup... '; read _",
                    ])
                    .spawn();
                Task::none()
            }
            ViewAction::SwitchKbLayout => Task::perform(
                async {
                    let _ = tokio::task::spawn_blocking(|| {
                        let _ = rpc(&Request::NiriSwitchLayout {
                            next: true,
                            index: None,
                        });
                    })
                    .await;
                },
                |()| DaemonMsg::NiriEvent,
            ),
            ViewAction::OpenEqPad => self.toggle_eq_pad(),
            ViewAction::RunCommand(cmd) => {
                if cmd == "screenshot" {
                    return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                        panel: "screenshot".into(),
                        title: None,
                        value: None,
                    }));
                }
                run_desktop_cmd(cmd);
                Task::none()
            }
            ViewAction::Power(p) => {
                run_power_action(p);
                if self.power_vis {
                    self.power.start_close_animation();
                    self.power_cache.clear();
                }
                self.sync_scrim()
            }
            ViewAction::OpenLauncher => {
                self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "launcher".into(),
                    title: None,
                    value: None,
                }))
            }
            ViewAction::OpenHub => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "control".into(),
                title: None,
                value: None,
            })),
            ViewAction::OpenHubNet => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "control".into(),
                title: Some("net".into()),
                value: None,
            })),
            ViewAction::OpenWallpaperStudio => self.toggle_wallpapers(),
            ViewAction::OpenSettings => self.toggle_settings(),
            ViewAction::AdjustVolume(delta) => {
                let next = (self.extras.volume_pct as i16 + i16::from(delta)).clamp(0, 150) as u8;
                self.extras.volume_pct = next;
                self.extras.volume_muted = next == 0;
                let pct_str = format!("{next}%");
                let osd = self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "osd".into(),
                    title: Some("Volume".into()),
                    value: Some(next),
                }));
                let set = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let _ = Command::new("wpctl")
                                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
                                .status();
                            let _ = Command::new("wpctl")
                                .args(["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", &pct_str])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                );
                Task::batch([osd, set])
            }
            ViewAction::ToggleSpeakerMute => {
                let next_muted = !self.extras.volume_muted;
                self.extras.volume_muted = next_muted;
                let osd = self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "osd".into(),
                    title: Some(if next_muted { "Mute".into() } else { "Volume".into() }),
                    value: Some(if next_muted { 0 } else { self.extras.volume_pct }),
                }));
                let set = Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("wpctl")
                                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                );
                Task::batch([osd, set])
            }
            ViewAction::AdjustBrightness(delta) => {
                let next = (self.laptop.backlight.percent + i64::from(delta)).clamp(5, 100) as u8;
                self.laptop.backlight.percent = i64::from(next);
                let osd = self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "osd".into(),
                    title: Some("Brightness".into()),
                    value: Some(next),
                }));
                let set = Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetBrightness { percent: next });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                );
                Task::batch([osd, set])
            }
            ViewAction::StepWorkspace(delta) => {
                if self.niri.workspaces.is_empty() {
                    return Task::none();
                }
                let cur = self
                    .niri
                    .workspaces
                    .iter()
                    .position(|w| w.is_focused || w.is_active)
                    .unwrap_or(0);
                let len = self.niri.workspaces.len() as isize;
                let next_idx = ((cur as isize + isize::from(delta)).rem_euclid(len)) as usize;
                let target_id = self.niri.workspaces[next_idx].id;
                self.handle_view_action(ViewAction::FocusWorkspace(target_id))
            }
            ViewAction::OpenPowerMenu => {
                self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "powermenu".into(),
                    title: None,
                    value: None,
                }))
            }
            ViewAction::Close => {
                if self.power_vis {
                    self.power.start_close_animation();
                    self.power_cache.clear();
                }
                if self.hub_vis {
                    self.hub.start_close_animation();
                    self.hub_cache.clear();
                }
                self.sync_scrim()
            }
        }
    }

    fn view(&self, id: Id) -> Element<'_, DaemonMsg> {
        let dim_a = self.scrim_anim.alpha.clamp(0.0, 0.22);

        if self.launcher_id == Some(id) && self.launcher_vis {
            wrap_with_scrim(
                self.launcher
                    .view(&self.palette, &self.launcher_cache)
                    .map(DaemonMsg::PhoneUi),
                LAUNCHER_SZ,
                Alignment::Center,
                Alignment::End,
                Padding::ZERO,
                dim_a,
            )
        } else if self.hub_id == Some(id) && self.hub_vis {
            wrap_with_scrim(
                self.hub
                    .view(&self.palette, &self.hub_cache)
                    .map(DaemonMsg::HubUi),
                HUB_SZ,
                Alignment::End,
                Alignment::End,
                Padding {
                    top: 0.0,
                    right: 16.0,
                    bottom: 14.0,
                    left: 0.0,
                },
                dim_a,
            )
        } else if self.power_id == Some(id) && self.power_vis {
            wrap_with_scrim(
                self.power
                    .view(&self.palette, &self.power_cache)
                    .map(DaemonMsg::PowerUi),
                POWER_SZ,
                Alignment::Center,
                Alignment::Center,
                Padding::ZERO,
                dim_a,
            )
        } else if self.pocket_id == Some(id) && self.pocket_vis {
            let (ax, pad) = self.pocket.alignment();
            wrap_with_scrim(
                self.pocket
                    .view(&self.palette, &self.pocket_cache)
                    .map(DaemonMsg::PocketUi),
                POCKET_SZ,
                ax,
                Alignment::End,
                pad,
                dim_a,
            )
        } else if self.mc_id == Some(id) && self.mc_vis {
            wrap_with_scrim(
                self.mc
                    .view(&self.palette, &self.mc_cache)
                    .map(DaemonMsg::Mc),
                MC_LAYER_SZ,
                Alignment::Center,
                Alignment::End,
                Padding::ZERO,
                dim_a,
            )
        } else if id == self.dock_id && self.dock_vis {
            self.dock
                .view(&self.palette, &self.extras, self.album_art.as_ref())
                .map(DaemonMsg::Dock)
        } else if self.notify_id == Some(id) && self.notify_vis {
            self.notify.view_toasts(&self.palette).map(DaemonMsg::Notify)
        } else if self.polkit_id == Some(id) && self.polkit_vis {
            self.polkit.view(&self.palette).map(DaemonMsg::Polkit)
        } else if self.shot_id == Some(id) && self.shot_vis {
            self.shot.view(&self.palette).map(DaemonMsg::Shot)
        } else if self.shot_preview_id == Some(id) && self.shot_preview_vis {
            self.shot_preview
                .view(&self.palette)
                .map(DaemonMsg::ShotPreview)
        } else if self.clip_id == Some(id) && self.clip_vis {
            self.clip_studio
                .view(&self.palette)
                .map(DaemonMsg::ClipStudio)
        } else if self.wall_id == Some(id) && self.wall_vis {
            self.wall_studio
                .view(&self.palette)
                .map(DaemonMsg::WallStudio)
        } else if self.settings_id == Some(id) && self.settings_vis {
            self.settings_studio
                .view(&self.palette, &self.modes)
                .map(DaemonMsg::Settings)
        } else if self.keybinds_id == Some(id) && self.keybinds_vis {
            self.keybinds_studio
                .view(&self.palette)
                .map(DaemonMsg::Keybinds)
        } else if self.emoji_id == Some(id) && self.emoji_vis {
            self.emoji_picker
                .view(&self.palette)
                .map(DaemonMsg::Emoji)
        } else if self.eq_pad_id == Some(id) && self.eq_pad_vis {
            self.eq_pad
                .view(
                    &self.palette,
                    &self.audio,
                    &self.spectrum.bars,
                    &self.spectrum.peaks,
                    self.shazam_busy,
                )
                .map(DaemonMsg::EqPad)
        } else if self.picker_id == Some(id) && self.picker_vis {
            if let Some(ref picker) = self.color_picker {
                picker.view(&self.palette).map(DaemonMsg::Picker)
            } else {
                Space::new().into()
            }
        } else if self.switcher_id == Some(id) && self.switcher_vis {
            self.switcher.view(&self.palette).map(DaemonMsg::Switcher)
        } else if self.wheel_id == Some(id) && self.wheel_vis {
            self.wheel.view(&self.palette).map(DaemonMsg::Wheel)
        } else if self.stash_id == Some(id) && self.stash_vis {
            self.stash.view(&self.palette, &self.niri).map(DaemonMsg::Stash)
        } else if self.sysmon_id == Some(id) && self.sysmon_vis {
            self.sys_monitor.view(&self.palette).map(DaemonMsg::SysMon)
        } else if self.welcome_id == Some(id) && self.welcome_vis {
            self.welcome_tour
                .view(&self.palette)
                .map(DaemonMsg::Welcome)
        } else if self.transition_id == Some(id) && self.transition_vis {
            self.transition_fx.view(&self.palette)
        } else if self.hud_id == Some(id) && self.hud_vis {
            if self.hud_edit.edit_mode {
                view_game_hud_move(
                    &self.palette,
                    &self.laptop,
                    &self.extras,
                    &self.modes,
                    &self.hud_edit,
                )
                .map(DaemonMsg::Hud)
            } else {
                view_game_hud(
                    &self.palette,
                    &self.laptop,
                    &self.extras,
                    &self.modes,
                    self.hud_edit.x,
                )
            }
        } else if self.lyrics_hud_id == Some(id) && self.lyrics_hud_vis {
            view_lyrics_hud(
                &self.palette,
                &self.extras,
                &self.lyrics,
                self.current_media_pos_ms(),
            )
        } else if self.desktop_id == Some(id) && self.desktop_vis {
            self.desktop_widgets
                .view(
                    &self.palette,
                    &self.laptop,
                    &self.extras,
                    &self.lyrics,
                    self.album_art.as_ref(),
                    self.current_media_pos_ms(),
                    &self.spectrum.bars,
                    &self.spectrum.peaks,
                    self.shell_cfg.clock_24h,
                    self.shell_cfg.desktop_auto_suspend,
                )
                .map(DaemonMsg::Desktop)
        } else if self.osd_id == Some(id) && self.osd_vis {
            view_osd(&self.palette, &self.osd, &self.osd_cache)
        } else if self.bar_popup_id == Some(id) && self.bar_popup_anim.is_active() {
            let pop_vis = self.bar_popup_anim.visible().unwrap_or(BarPopup::None);
            let pop_hi = self.bar_popup_anim.highlighted().unwrap_or(BarPopup::None);
            let pop_y = self.bar_popup_anim.slide_y(-52.0);
            let pop_prog = self.bar_popup_anim.progress;
            view_bar_popup(
                BarViewArgs {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    niri: &self.niri,
                    extras: &self.extras,
                    notifications: &self.notify.snapshot,
                    active_icon: &self.active_icon,
                    album_art: self.album_art.as_ref(),
                    album_accent: self.album_accent,
                    audio_env: self.audio_env,
                    eq_phase: self.eq_phase,
                    popup_visible: pop_vis,
                    popup_highlighted: pop_hi,
                    popup_y: pop_y,
                    popup_progress: pop_prog,
                    audio: &self.audio,
                    spectrum_bars: &self.spectrum.bars,
                    spectrum_peaks: &self.spectrum.peaks,
                    caffeine_on: self.extras.caffeine_on,
                    night_light_on: self.extras.night_light_on,
                    modes: &self.modes,
                    clock_24h: self.shell_cfg.clock_24h,
                    clock_seconds: self.shell_cfg.clock_seconds,
                    media_eq_open: self.media_eq_open,
                    media_eq_tab: self.media_eq_tab,
                    media_preset_query: &self.media_preset_query,
                    media_preset_cat: self.media_preset_cat,
                    weather_tab: self.weather_tab,
                    weather_hourly: self.weather_hourly,
                    cal_month_offset: self.cal_month_offset,
                    tray: &self.tray,
                    tray_icons: &self.tray_icons,
                    tray_menu_target: self
                        .tray_menu_target
                        .as_ref()
                        .map(|(s, m, t)| (s.as_str(), m.as_str(), t.as_str())),
                    tray_menu_entries: &self.tray_menu_entries,
                    privacy: &self.privacy,
                    updates: &self.updates,
                    bar_show_updates: self.shell_cfg.bar_show_updates,
                    bar_show_kb_layout: self.shell_cfg.bar_show_kb_layout,
                    bar_style: &self.shell_cfg.bar_style,
                    lyrics: &self.lyrics,
                    media_pos_ms: self.current_media_pos_ms(),
                    media_lyrics_open: self.media_lyrics_open,
                    floating_lyrics_on: self.lyrics_hud_vis,
                    shazam_busy: self.shazam_busy,
                },
                DaemonMsg::Action,
            )
        } else if id == self.bar_id && self.bar_vis {
            let pop_hi = self.bar_popup_anim.highlighted().unwrap_or(BarPopup::None);
            let bar_el = view_bar(
                BarViewArgs {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    niri: &self.niri,
                    extras: &self.extras,
                    notifications: &self.notify.snapshot,
                    active_icon: &self.active_icon,
                    album_art: self.album_art.as_ref(),
                    album_accent: self.album_accent,
                    audio_env: self.audio_env,
                    eq_phase: self.eq_phase,
                    popup_visible: BarPopup::None,
                    popup_highlighted: pop_hi,
                    popup_y: 0.0,
                    popup_progress: 0.0,
                    audio: &self.audio,
                    spectrum_bars: &self.spectrum.bars,
                    spectrum_peaks: &self.spectrum.peaks,
                    caffeine_on: self.extras.caffeine_on,
                    night_light_on: self.extras.night_light_on,
                    modes: &self.modes,
                    clock_24h: self.shell_cfg.clock_24h,
                    clock_seconds: self.shell_cfg.clock_seconds,
                    media_eq_open: self.media_eq_open,
                    media_eq_tab: self.media_eq_tab,
                    media_preset_query: &self.media_preset_query,
                    media_preset_cat: self.media_preset_cat,
                    weather_tab: self.weather_tab,
                    weather_hourly: self.weather_hourly,
                    cal_month_offset: self.cal_month_offset,
                    tray: &self.tray,
                    tray_icons: &self.tray_icons,
                    tray_menu_target: None,
                    tray_menu_entries: &[],
                    privacy: &self.privacy,
                    updates: &self.updates,
                    bar_show_updates: self.shell_cfg.bar_show_updates,
                    bar_show_kb_layout: self.shell_cfg.bar_show_kb_layout,
                    bar_style: &self.shell_cfg.bar_style,
                    lyrics: &self.lyrics,
                    media_pos_ms: self.current_media_pos_ms(),
                    media_lyrics_open: self.media_lyrics_open,
                    floating_lyrics_on: self.lyrics_hud_vis,
                    shazam_busy: self.shazam_busy,
                },
                DaemonMsg::Action,
            );
            if self.bar_auto_hidden {
                if !self.bar_peek_hover && self.bar_y_spring.pos <= 0.015 {
                    mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                        .on_enter(DaemonMsg::BarEdgeEnter)
                        .into()
                } else {
                    let top_f = self.bar_active_top() as f32;
                    let dy = top_f + (1.0 - self.bar_y_spring.pos) * BAR_SLIDE_HIDDEN_Y;
                    let inner = float(bar_el).translate(move |_, _| Vector::new(0.0, dy));
                    mouse_area(inner)
                        .on_enter(DaemonMsg::BarEdgeEnter)
                        .on_exit(DaemonMsg::BarEdgeExit)
                        .into()
                }
            } else {
                let dy = (1.0 - self.bar_y_spring.pos) * BAR_SLIDE_HIDDEN_Y;
                if dy.abs() < 0.05 {
                    bar_el
                } else {
                    float(bar_el).translate(move |_, _| Vector::new(0.0, dy)).into()
                }
            }
        } else {
            Space::new().into()
        }
    }
}

fn wrap_with_scrim<'a>(
    inner: Element<'a, DaemonMsg>,
    sz: (u32, u32),
    ax: Alignment,
    ay: Alignment,
    pad: Padding,
    dim_a: f32,
) -> Element<'a, DaemonMsg> {
    let bg = mouse_area(
        container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
            container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                ..Default::default()
            }
        }),
    )
    .on_press(DaemonMsg::ClickOutside)
    .on_right_press(DaemonMsg::ClickOutside);

    let fg = container(
        container(inner)
            .width(Length::Fixed(sz.0 as f32))
            .height(Length::Fixed(sz.1 as f32)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(ax)
    .align_y(ay)
    .padding(pad);

    stack![bg, fg]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Watches matugen wallpaper palette AND `config.toml` so changing wallpaper or theme preset/mode
/// (from GUI or `wibu-ctl theme ...`) hot-reloads EVERY open surface instantly.
fn theme_watch_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        8,
        |mut tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let cache = std::env::var_os("XDG_CACHE_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| home.join(".cache"));
            let cfg_dir = std::env::var_os("XDG_CONFIG_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            let colors_path = cache.join("wibu-shell/matugen/colors.json");
            let config_path = cfg_dir.join("wibu-shell/config.toml");
            let sample = || {
                (
                    std::fs::metadata(&colors_path).ok().and_then(|m| m.modified().ok()),
                    std::fs::metadata(&config_path).ok().and_then(|m| m.modified().ok()),
                )
            };
            let mut last = sample();
            loop {
                tokio::time::sleep(Duration::from_millis(1000)).await;
                let now = sample();
                if now != last {
                    last = now;
                    if tx.send(DaemonMsg::ThemeChanged).await.is_err() {
                        break;
                    }
                }
            }
        },
    )
}

fn mc_ws_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        64,
        |tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            let (sync_tx, mut rx) = tokio::sync::mpsc::channel::<StreamEvent>(128);
            std::thread::spawn(move || {
                run_stream(move |ev| sync_tx.blocking_send(ev).is_ok());
            });
            let mut tx = tx;
            while let Some(ev) = rx.recv().await {
                if tx.send(DaemonMsg::McStream(ev)).await.is_err() {
                    break;
                }
            }
        },
    )
}

fn find_niri_socket() -> Option<String> {
    if let Ok(s) = std::env::var("NIRI_SOCKET")
        && !s.is_empty()
        && std::path::Path::new(&s).exists()
    {
        return Some(s);
    }
    let runtime = std::env::var("XDG_RUNTIME_DIR").ok()?;
    let entries = std::fs::read_dir(runtime).ok()?;
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("niri.") && name.ends_with(".sock") {
            let mtime = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime >= *t) {
                best = Some((mtime, e.path().to_string_lossy().to_string()));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Real-time push stream straight from Niri's IPC EventStream (coalesced 18ms so wibud's snapshot
/// is 100% up-to-date on bursts like WorkspaceActivated + WindowFocusChanged + UrgencyChanged).
fn niri_event_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        32,
        |mut tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            loop {
                let Some(path) = find_niri_socket() else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                };
                let Ok(stream) = tokio::net::UnixStream::connect(&path).await else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                };
                let (rx_half, mut tx_half) = stream.into_split();
                if tx_half.write_all(b"\"EventStream\"\n").await.is_err()
                    || tx_half.flush().await.is_err()
                {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                }
                let mut reader = BufReader::new(rx_half);
                let mut line = String::new();
                while let Ok(n) = reader.read_line(&mut line).await {
                    if n == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.starts_with("{\"Workspace") || trimmed.starts_with("{\"Window") {
                        // Brief yield lets wibud finish applying this event before we RPC NiriSnapshot.
                        tokio::time::sleep(Duration::from_millis(18)).await;
                        let _ = tx.send(DaemonMsg::NiriEvent).await;
                    }
                    line.clear();
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        },
    )
}

fn ui_ipc_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        64,
        |tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            let sock = ui_socket_path();
            if let Some(parent) = sock.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::remove_file(&sock);
            let Ok(listener) = UnixListener::bind(&sock) else {
                return;
            };
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let mut tx_client = tx.clone();
                tokio::spawn(async move {
                    let (rx_half, mut tx_half) = stream.into_split();
                    let mut reader = BufReader::new(rx_half);
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.is_ok()
                        && let Ok(req) = serde_json::from_str::<Request>(line.trim())
                    {
                        let _ = tx_client.send(DaemonMsg::IpcRequest(req)).await;
                        if let Ok(ok_json) = serde_json::to_string(&Response::Ok {
                            message: "ok".into(),
                        }) {
                            let _ = tx_half.write_all(ok_json.as_bytes()).await;
                            let _ = tx_half.write_all(b"\n").await;
                            let _ = tx_half.flush().await;
                        }
                    }
                });
            }
        },
    )
}

pub fn run_serve() -> Result<(), iced_layershell::Error> {
    let sock = ui_socket_path();
    if std::os::unix::net::UnixStream::connect(&sock).is_ok() {
        eprintln!("wibu-ui: resident UI service already running at {}", sock.display());
        return Ok(());
    }
    iced_layershell::disable_clipboard();
    daemon(
        WibuUiDaemon::new,
        WibuUiDaemon::namespace,
        WibuUiDaemon::update,
        WibuUiDaemon::view,
    )
    .style(|_app, _theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .subscription(WibuUiDaemon::subscription)
    .settings(Settings {
        id: Some("wibu-ui".into()),
        layer_settings: LayerShellSettings {
            start_mode: StartMode::Background,
            ..Default::default()
        },
        default_font: iced::Font {
            family: iced::font::Family::Name("Google Sans Flex"),
            weight: iced::font::Weight::Bold,
            ..Default::default()
        },
        antialiasing: true,
        ..Default::default()
    })
    .run()
}
