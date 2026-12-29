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
use crate::display_studio::{DisplayMsg, DisplayStudioState};
use crate::transition_fx::{
    PowerCurtainKind, TRANSITION_SZ, TransitionFxState, TransitionStep, TransitionStyle,
    lerp_palette,
};
use crate::wall_stage::{
    WallStageMsg, WallStageState, next_shader_id, next_speed_ms, shader_cinema_label,
};
use crate::wallpaper_studio::{
    CUSTOM_PALETTE_SHUFFLES, WALLHAVEN_SEARCH_ID, WallStudioMsg, WallStudioTab,
    WallpaperStudioState,
};
use crate::welcome_tour::{WelcomeMsg, WelcomeTourState};
use crate::radial_wheel::{
    RadialWheelState, WheelAction, WheelMode, WheelMsg,
};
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
    AppEntry, AudioSnapshot, ClipboardSnapshot, DisplayManagerSnapshot, LaptopStatus,
    LyricsSnapshot, NiriOutputInfo, NiriSnapshot, NotificationSnapshot, PolkitPromptInfo,
    PrivacySnapshot, Request, Response, ShellConfig, SmartModeSnapshot, SysMonitorSnapshot,
    SystemControlSnapshot, ThemePalette, TrayMenuEntry, TraySnapshot, UpdatesSnapshot,
    WallhavenSearchResult, WallpaperStudioSnapshot, ui_socket_path,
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
    WallStage(WallStageMsg),
    DisplayStudio(DisplayMsg),
    DisplayStateLoaded(Result<DisplayManagerSnapshot, String>, Option<String>),
    DisplayColorUpdated(Result<DisplayManagerSnapshot, String>, Option<String>),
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
    BootSyncFinished(Result<String, String>),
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
    DaemonEvent(String),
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
    wall_stage: WallStageState,
    display_studio: DisplayStudioState,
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
    wall_stage_id: Option<Id>,
    display_id: Option<Id>,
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
    wall_stage_vis: bool,
    display_vis: bool,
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
    palette_lerp: Option<(ThemePalette, ThemePalette, Instant)>,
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

fn replace_overlay(
    slot: &mut Option<Id>,
    size: (u32, u32),
    anchor: Anchor,
    margin: (i32, i32, i32, i32),
    layer: Layer,
    kbd: KeyboardInteractivity,
    events_transparent: bool,
) -> Task<DaemonMsg> {
    let close_old = close_overlay(slot);
    let (id, show) = spawn_overlay(size, anchor, margin, layer, kbd, events_transparent);
    *slot = Some(id);
    Task::batch([close_old, show])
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
        if ui_cfg.auto_show_dock {
            dock.start_boot_peek();
        }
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
                wall_stage: WallStageState::new(),
                display_studio: DisplayStudioState::new(),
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
                wall_stage_id: None,
                display_id: None,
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
                wall_stage_vis: false,
                display_vis: false,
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
                palette_lerp: None,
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
                bar_y_spring: {
                    let mut sp = Spring1D::new(0.0, 290.0, 25.0);
                    if auto_bar {
                        sp.set_target(1.0);
                    }
                    sp
                },
                bar_closing: false,
                bar_spring_ready: false,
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
        let reduced_motion = app.shell_cfg.reduced_motion;
        app.bar_popup_anim.set_reduced_motion(reduced_motion);
        app.dock.popup_anim.set_reduced_motion(reduced_motion);
        app.transition_fx.reduced_motion = reduced_motion;
        app.wall_stage.reduced_motion = reduced_motion;
        app.refresh_active_icon();
        let reveal_task = app.trigger_session_reveal();
        (app, Task::batch([init_tasks, reveal_task]))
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
            || (self.wall_stage_id == Some(id) && self.wall_stage_vis)
            || (self.display_id == Some(id) && self.display_vis)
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

    fn desktop_viz_live(&self) -> bool {
        self.desktop_vis
            && self.desktop_widgets.is_enabled(WidgetKind::Visualizer)
            && (self.extras.media_playing || self.desktop_widgets.edit_mode)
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
            || (self.wall_stage_vis && self.wall_stage.has_active_anim())
            || (self.display_vis && self.display_studio.has_active_anim())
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
            || self.palette_lerp.is_some()
            || (self.shot_preview_vis && self.shot_preview.has_active_animation())
    }

    fn subscription(&self) -> Subscription<DaemonMsg> {
        let mut subs = vec![
            Subscription::run(ui_ipc_stream),
            Subscription::run(daemon_event_stream),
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
            || self.wall_stage_vis
            || self.display_vis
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
        // Drives both overlay animations and the live desktop audio visualizer with zero extra 16ms timers.
        if self.has_any_active_anim() || self.desktop_viz_live() {
            subs.push(iced::window::frames().map(DaemonMsg::FrameTick));
            // Stalled-only safety fallback when compositor pauses frame callbacks while occluded (>65ms).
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
                4
            } else {
                30
            };
            subs.push(iced::time::every(Duration::from_secs(hub_secs)).map(|_| DaemonMsg::RefreshHub));
            let extras_ms = if self.extras.recording {
                1000
            } else if self.hud_vis {
                2000
            } else if self.hub_vis || self.bar_popup_anim.is_active() {
                3000
            } else {
                12_000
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
            let wave_secs = if wave_popup_open { 6 } else { 30 };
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

}

impl WibuUiDaemon {
    fn update(&mut self, message: DaemonMsg) -> Task<DaemonMsg> {
        match message {
            DaemonMsg::Noop | DaemonMsg::ClockTick | DaemonMsg::LyricsTick => Task::none(),
            DaemonMsg::FrameTick(now) => self.step_all_animations(now),
            DaemonMsg::WindowOpened(id) => self.handle_window_opened(id),
            DaemonMsg::IpcRequest(req) => self.handle_ipc_request(req),
            DaemonMsg::IcedEvent(ev) => self.handle_iced_event(ev),
            other @ (
                DaemonMsg::OsdTimeout(_)
                | DaemonMsg::FallbackTick
                | DaemonMsg::DockGraceTick
                | DaemonMsg::BarEdgeEnter
                | DaemonMsg::BarEdgeExit
                | DaemonMsg::PocketCallTick
                | DaemonMsg::ClickOutside
                | DaemonMsg::DockClockTick(_)
                | DaemonMsg::ClipLoaded(_)
                | DaemonMsg::ClipSnapshotLoaded(_)
                | DaemonMsg::TranslateLoaded(_, _)
                | DaemonMsg::ConfigLoaded(_)
                | DaemonMsg::SmartModeLoaded(_)
                | DaemonMsg::WallpapersLoaded(_)
                | DaemonMsg::WallhavenLoaded(_)
                | DaemonMsg::LyricsLoaded(_)
                | DaemonMsg::DesktopVizTick
            ) => self.handle_update_misc(other),
            other @ (
                DaemonMsg::Hud(_)
                | DaemonMsg::Desktop(_)
                | DaemonMsg::Keybinds(_)
                | DaemonMsg::Emoji(_)
                | DaemonMsg::EqPad(_)
                | DaemonMsg::GamepadTick
                | DaemonMsg::PickerCaptured(_)
                | DaemonMsg::Picker(_)
                | DaemonMsg::Stash(_)
                | DaemonMsg::Wheel(_)
                | DaemonMsg::Switcher(_)
                | DaemonMsg::SysMonTick
                | DaemonMsg::SysMonLoaded(_)
                | DaemonMsg::SysKillDone(_)
                | DaemonMsg::SysMon(_)
                | DaemonMsg::OutputsLoaded(_, _)
                | DaemonMsg::Welcome(_)
                | DaemonMsg::ShazamDone(_)
                | DaemonMsg::WallStudio(_)
                | DaemonMsg::WallStage(_)
                | DaemonMsg::DisplayStateLoaded(_, _)
                | DaemonMsg::DisplayColorUpdated(_, _)
                | DaemonMsg::DisplayStudio(_)
                | DaemonMsg::SettingsCmdDone(_)
                | DaemonMsg::BootSyncFinished(_)
                | DaemonMsg::Settings(_)
                | DaemonMsg::ClipStudio(_)
            ) => self.handle_update_studios(other),
            other => self.handle_update_devices(other),
        }
    }
}

mod actions;
mod anim;
mod rpc_helper;
use rpc_helper::{rpc_fire, rpc_task, sfx_task};
mod streams;
use streams::*;
mod update_devices;
mod update_events;
mod update_ipc;
mod update_studios;
mod view;
mod view_actions;

pub use streams::run_serve;
