use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn daemon_socket_path() -> PathBuf {
    runtime_dir().join("wibu-shell.sock")
}

pub fn ui_socket_path() -> PathBuf {
    runtime_dir().join("wibu-ui.sock")
}

pub fn events_socket_path() -> PathBuf {
    runtime_dir().join("wibud-events.sock")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Ping,
    NiriSnapshot,
    NiriFocusWorkspace { id: u64 },
    NiriFocusWindow { id: u64 },
    NiriCloseWindow { id: u64 },
    NiriOutputs,
    DisplayState,
    DisplayApplyBatch {
        outputs: Vec<DisplayOutputSpec>,
        #[serde(default)]
        persist: bool,
        #[serde(default)]
        save_profile_name: Option<String>,
    },
    DisplayDeleteProfile { id: String },
    DisplaySetHotplug {
        auto_hotplug: bool,
        auto_open_on_new: bool,
    },
    DisplaySetPrimary {
        name: String,
    },
    DisplaySetColor {
        name: String,
        #[serde(default)]
        brightness: Option<u8>,
        #[serde(default)]
        delta_brightness: Option<i16>,
        #[serde(default)]
        temp_k: Option<u32>,
    },
    PlaySfx {
        event: String,
    },
    NiriApplyOutput {
        name: String,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        scale: Option<f64>,
        #[serde(default)]
        x: Option<i32>,
        #[serde(default)]
        y: Option<i32>,
        #[serde(default)]
        transform: Option<String>,
        #[serde(default)]
        vrr: Option<String>,
        #[serde(default)]
        persist: bool,
    },
    NiriSwitchLayout {
        #[serde(default)]
        next: bool,
        #[serde(default)]
        index: Option<usize>,
    },
    SysMonitorStatus,
    SysKillProcess {
        pid: u32,
        #[serde(default)]
        force: bool,
    },
    LaptopStatus,
    LaptopSetMode { mode: String },
    LaptopSetFan { fan_mode: String },
    LaptopSetKbd { brightness: u8, r: u8, g: u8, b: u8 },
    LaptopSetFnLock { enabled: bool },
    LaptopSetCharge { start: u8, end: u8 },
    LaptopSetPowerLimit { pl1_w: u8, pl2_w: u8 },
    LaptopSetPowerLimitEx {
        pl1_w: u8,
        pl2_w: u8,
        #[serde(default)]
        tau_s: Option<u8>,
        #[serde(default)]
        mode: Option<String>,
    },
    LaptopSetBrightness { percent: u8 },
    LaptopSetWebcam { enabled: bool },
    AudioStatus,
    AudioSetEasyEffectsBypass { bypassed: bool },
    AudioLoadEasyEffectsPreset { name: String },
    AudioApplyEq {
        input_gain: f32,
        bands: Vec<EqBand>,
        save_as: Option<String>,
    },
    AudioSetDefaultSink { name: String },
    AudioSetDefaultSource { name: String },
    AudioSetSourceVolume { percent: u8 },
    AudioSetStreamVolume { id: u32, percent: u8 },
    AudioToggleStreamMute { id: u32 },
    AudioSetAutoEq {
        enabled: bool,
        rules: Vec<AutoEqRule>,
    },
    ClipList,
    ClipPinToggle { id: String },
    ClipCopy { id: String },
    ClipDelete { id: String },
    ClipClearUnpinned,
    ScratchpadSave { text: String },
    SmartModeStatus,
    SmartModeSet {
        cinema: Option<bool>,
        game: Option<bool>,
        hud: Option<bool>,
    },
    WallpaperList,
    WallpaperApply {
        path: String,
        #[serde(default)]
        output: Option<String>,
    },
    WallpaperRandom {
        #[serde(default)]
        output: Option<String>,
    },
    WallpaperStep {
        delta: i32,
        #[serde(default)]
        output: Option<String>,
    },
    WallpaperSetTransition {
        shader: String,
        duration_ms: u32,
    },
    ThemeSetStyle {
        scheme: String,
        contrast: f32,
        rgb_sync_wallpaper: bool,
    },
    ThemeSetPreset {
        preset: String,
        mode: String,
        #[serde(default)]
        custom_colors: Option<Vec<String>>,
    },
    LyricsFetch {
        artist: String,
        title: String,
        album: String,
        duration_secs: u64,
        #[serde(default)]
        force: bool,
    },
    LyricsNudge {
        track_key: String,
        delta_ms: i32,
    },
    WallhavenSearch {
        query: String,
        sort: String,
        category: String,
        page: u32,
    },
    WallhavenDownload {
        id: String,
        url: String,
    },
    MusicRecognize,
    ConfigGet,
    ConfigSave(ShellConfig),
    SysControlStatus,
    WifiSetEnabled { enabled: bool },
    WifiScan,
    WifiConnect {
        ssid: String,
        #[serde(default)]
        password: Option<String>,
    },
    WifiDisconnect,
    WifiForget { ssid: String },
    BtSetEnabled { enabled: bool },
    BtScan { enabled: bool },
    BtToggleDevice { mac: String, connect: bool },
    BtRemoveDevice { mac: String },
    NightLightSet { enabled: bool, temp_k: u16 },
    CaffeineSet { enabled: bool },
    AirplaneSet { enabled: bool },
    ThemePalette,
    ThemeSync,
    LauncherList,
    LauncherLaunch { id: String },
    NotifySend {
        app_name: String,
        summary: String,
        body: String,
        urgency: u8,
        expire_ms: i32,
    },
    NotifyList,
    NotifyDismiss { id: u32 },
    NotifyAction { id: u32, action_key: String },
    NotifyClear,
    NotifySetDnd { enabled: bool },
    SceneApply { id: String },
    PolkitStatus,
    PolkitRespond { cookie: String, response: String },
    PolkitCancel { cookie: String },
    PolkitDemo,
    TrayList,
    TrayActivate {
        service: String,
        path: String,
        secondary: bool,
    },
    TrayGetMenu {
        service: String,
        menu_path: String,
    },
    TrayMenuClick {
        service: String,
        menu_path: String,
        id: i32,
    },
    TrayTogglePin {
        id: String,
    },
    PrivacyStatus,
    UpdatesStatus,
    UpdatesRefresh,
    UiShow { panel: String, title: Option<String>, value: Option<u8> },
    UiClose { panel: Option<String> },
}

/// Parses a daemon `Request` JSON line while bypassing `#[serde(tag = "op")]`
/// Content-buffering failures on float-bearing variants when `serde_json/arbitrary_precision`
/// is enabled transitively across the workspace.
pub fn parse_request(raw: &str) -> Result<Request, serde_json::Error> {
    #[derive(Deserialize)]
    struct OpTag {
        op: String,
    }
    #[derive(Deserialize)]
    struct NiriApplyOutputBody {
        name: String,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        scale: Option<f64>,
        #[serde(default)]
        x: Option<i32>,
        #[serde(default)]
        y: Option<i32>,
        #[serde(default)]
        transform: Option<String>,
        #[serde(default)]
        vrr: Option<String>,
        #[serde(default)]
        persist: bool,
    }
    #[derive(Deserialize)]
    struct AudioApplyEqBody {
        input_gain: f32,
        bands: Vec<EqBand>,
        #[serde(default)]
        save_as: Option<String>,
    }
    #[derive(Deserialize)]
    struct ThemeSetStyleBody {
        scheme: String,
        contrast: f32,
        rgb_sync_wallpaper: bool,
    }
    #[derive(Deserialize)]
    struct DisplayApplyBatchBody {
        outputs: Vec<DisplayOutputSpec>,
        #[serde(default)]
        persist: bool,
        #[serde(default)]
        save_profile_name: Option<String>,
    }

    let tag: OpTag = serde_json::from_str(raw)?;
    match tag.op.as_str() {
        "display_apply_batch" => {
            let b: DisplayApplyBatchBody = serde_json::from_str(raw)?;
            Ok(Request::DisplayApplyBatch {
                outputs: b.outputs,
                persist: b.persist,
                save_profile_name: b.save_profile_name,
            })
        }
        "niri_apply_output" => {
            let b: NiriApplyOutputBody = serde_json::from_str(raw)?;
            Ok(Request::NiriApplyOutput {
                name: b.name,
                mode: b.mode,
                scale: b.scale,
                x: b.x,
                y: b.y,
                transform: b.transform,
                vrr: b.vrr,
                persist: b.persist,
            })
        }
        "audio_apply_eq" => {
            let b: AudioApplyEqBody = serde_json::from_str(raw)?;
            Ok(Request::AudioApplyEq {
                input_gain: b.input_gain,
                bands: b.bands,
                save_as: b.save_as,
            })
        }
        "theme_set_style" => {
            let b: ThemeSetStyleBody = serde_json::from_str(raw)?;
            Ok(Request::ThemeSetStyle {
                scheme: b.scheme,
                contrast: b.contrast,
                rgb_sync_wallpaper: b.rgb_sync_wallpaper,
            })
        }
        "config_save" => Ok(Request::ConfigSave(serde_json::from_str::<ShellConfig>(raw)?)),
        _ => serde_json::from_str::<Request>(raw),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Response {
    Pong { version: String, uptime_secs: u64 },
    NiriSnapshot(NiriSnapshot),
    NiriOutputs { outputs: Vec<NiriOutputInfo> },
    DisplayState(DisplayManagerSnapshot),
    SysMonitor(SysMonitorSnapshot),
    LaptopStatus(LaptopStatus),
    AudioStatus(AudioSnapshot),
    SysControlStatus(SystemControlSnapshot),
    ThemePalette(ThemePalette),
    LauncherApps { apps: Vec<AppEntry> },
    Clipboard(ClipboardSnapshot),
    SmartMode(SmartModeSnapshot),
    Wallpapers(WallpaperStudioSnapshot),
    Config(ShellConfig),
    Notifications(NotificationSnapshot),
    PolkitStatus { prompt: Option<PolkitPromptInfo> },
    Tray(TraySnapshot),
    TrayMenu {
        service: String,
        menu_path: String,
        entries: Vec<TrayMenuEntry>,
    },
    Privacy(PrivacySnapshot),
    Updates(UpdatesSnapshot),
    Lyrics(LyricsSnapshot),
    Wallhaven(WallhavenSearchResult),
    Ok { message: String },
    Error { message: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EqBand {
    pub freq: f32,
    pub gain: f32,
    pub q: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EasyEffectsState {
    pub running: bool,
    pub bypassed: bool,
    pub active_preset: String,
    pub base_preset: String,
    pub active_plugins: Vec<String>,
    pub most_used: Vec<String>,
    pub presets: Vec<String>,
    pub input_gain: f32,
    pub bands: Vec<EqBand>,
    pub sample_rate: u32,
    pub sample_format: String,
    pub quantum: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AudioDevice {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub port_label: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AudioStream {
    pub id: u32,
    pub app_name: String,
    pub media_name: String,
    pub volume_pct: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutoEqRule {
    pub match_key: String,
    pub label: String,
    pub preset: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutoEqConfig {
    pub enabled: bool,
    pub active_device_key: String,
    pub active_device_label: String,
    pub rules: Vec<AutoEqRule>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: String,
    pub preview: String,
    pub is_image: bool,
    pub pinned: bool,
    pub kind: String,
    pub thumb_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClipboardSnapshot {
    pub items: Vec<ClipboardItem>,
    pub watcher_active: bool,
    pub scratchpad: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AudioSnapshot {
    pub easyeffects: EasyEffectsState,
    pub sinks: Vec<AudioDevice>,
    pub sources: Vec<AudioDevice>,
    pub streams: Vec<AudioStream>,
    pub sink_vol_pct: u8,
    pub sink_muted: bool,
    pub source_vol_pct: u8,
    pub source_muted: bool,
    #[serde(default)]
    pub auto_eq: AutoEqConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub secured: bool,
    pub active: bool,
    #[serde(default)]
    pub saved: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub connected: bool,
    #[serde(default)]
    pub paired: bool,
    #[serde(default)]
    pub icon: String,
    pub battery_pct: Option<u8>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemControlSnapshot {
    pub wifi_enabled: bool,
    pub wifi_ssid: String,
    pub wifi_networks: Vec<WifiNetwork>,
    pub bt_enabled: bool,
    #[serde(default)]
    pub bt_scanning: bool,
    pub bt_devices: Vec<BtDevice>,
    pub night_light_on: bool,
    pub night_light_temp: u16,
    pub caffeine_on: bool,
    pub airplane_on: bool,
    #[serde(default)]
    pub status_msg: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NotificationAction {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NotificationItem {
    pub id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub summary: String,
    pub body: String,
    /// 0 = low, 1 = normal, 2 = critical
    pub urgency: u8,
    /// Unix epoch seconds
    pub timestamp: u64,
    /// Timeout in milliseconds (`<= 0` means default 5000ms)
    pub expire_ms: i32,
    pub read: bool,
    #[serde(default)]
    pub actions: Vec<NotificationAction>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NotificationSnapshot {
    pub dnd: bool,
    pub items: Vec<NotificationItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PolkitPromptInfo {
    pub cookie: String,
    pub action_id: String,
    pub message: String,
    pub icon_name: String,
    pub user: String,
    pub prompt: String,
    pub echo_on: bool,
    pub failed: bool,
    pub error: String,
    pub busy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    Desktop,
    Web,
    Panel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub kind: AppKind,
    pub icon_path: Option<String>,
    pub keywords: String,
    pub exec: Vec<String>,
    pub working_dir: Option<String>,
    pub launch_count: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NiriWorkspaceInfo {
    pub id: u64,
    pub idx: u8,
    pub name: Option<String>,
    pub output: Option<String>,
    pub is_active: bool,
    pub is_focused: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SmartModeSnapshot {
    pub cinema_active: bool,
    pub game_active: bool,
    pub hud_visible: bool,
    pub auto_cinema: bool,
    pub auto_game: bool,
    pub detected_app: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WallpaperEntry {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub thumb_path: Option<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WallpaperStudioSnapshot {
    pub items: Vec<WallpaperEntry>,
    pub current_path: String,
    pub scheme: String,
    pub contrast: f32,
    pub rgb_sync_wallpaper: bool,
    #[serde(default = "default_wallpaper_shader")]
    pub shader: String,
    #[serde(default = "default_wallpaper_duration_ms")]
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrayItem {
    pub service: String,
    pub path: String,
    pub id: String,
    pub title: String,
    pub status: String,
    pub icon_name: String,
    pub icon_path: Option<String>,
    pub menu_path: Option<String>,
    pub item_is_menu: bool,
    pub pinned: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrayMenuEntry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub is_separator: bool,
    pub toggle_type: String,
    pub toggle_state: i32,
    pub children: Vec<TrayMenuEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraySnapshot {
    pub items: Vec<TrayItem>,
    pub pinned_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrivacySnapshot {
    pub mic_apps: Vec<String>,
    pub audio_apps: Vec<String>,
    pub screen_apps: Vec<String>,
    pub mic_muted: bool,
    #[serde(default)]
    pub discord_voice: bool,
    #[serde(default)]
    pub discord_app: String,
}

impl PrivacySnapshot {
    pub fn any_live(&self) -> bool {
        !self.mic_apps.is_empty() || !self.audio_apps.is_empty() || !self.screen_apps.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageUpdate {
    pub name: String,
    pub old_ver: String,
    pub new_ver: String,
    pub is_aur: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LyricWord {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
    #[serde(default)]
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LyricsSnapshot {
    pub track_key: String,
    pub artist: String,
    pub title: String,
    pub source: String,
    pub state: String,
    pub synced: bool,
    pub offset_ms: i32,
    pub lines: Vec<LyricLine>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallhavenItem {
    pub id: String,
    pub url: String,
    pub thumb_url: String,
    pub thumb_path: Option<String>,
    pub resolution: String,
    pub category: String,
    pub downloaded: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WallhavenSearchResult {
    pub query: String,
    pub sort: String,
    pub category: String,
    pub page: u32,
    pub last_page: u32,
    pub total: u32,
    pub items: Vec<WallhavenItem>,
    pub error: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdatesSnapshot {
    pub check_state: String,
    pub repo_count: u32,
    pub aur_count: u32,
    pub total: u32,
    pub packages: Vec<PackageUpdate>,
    pub checked_at: u64,
    #[serde(default)]
    pub wibu_behind: u32,
    #[serde(default)]
    pub wibu_local_sha: String,
    #[serde(default)]
    pub wibu_latest_sha: String,
    #[serde(default)]
    pub wibu_dirty: bool,
    #[serde(default)]
    pub wibu_commits: Vec<String>,
}

const fn default_hud_coord() -> i32 {
    -1
}

fn default_wallpaper_shader() -> String {
    "chromatic-bloom".into()
}

const fn default_wallpaper_duration_ms() -> u32 {
    950
}

fn default_window_shader() -> String {
    "crt".into()
}

fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ShellConfig {
    pub depth_effect: String,
    pub osd_timeout_ms: u64,
    pub auto_show_bar: bool,
    #[serde(default)]
    pub bar_auto_hide: bool,
    pub auto_show_dock: bool,
    pub dock_position: String,
    pub bar_style: String,
    pub bar_show_updates: bool,
    pub bar_show_kb_layout: bool,
    pub updates_check_aur: bool,
    pub clock_24h: bool,
    pub clock_seconds: bool,
    pub desktop_widgets_enabled: bool,
    pub desktop_auto_suspend: bool,
    pub clip_auto_paste: bool,
    pub auto_cinema: bool,
    pub auto_game: bool,
    pub game_hud_on_game: bool,
    #[serde(default = "default_true_bool")]
    pub power_lock: bool,
    #[serde(default = "default_hud_coord")]
    pub hud_x: i32,
    #[serde(default = "default_hud_coord")]
    pub hud_y: i32,
    pub matugen_scheme: String,
    pub matugen_contrast: f32,
    pub rgb_sync_wallpaper: bool,
    pub theme_preset: String,
    pub theme_mode: String,
    pub custom_palette: Vec<String>,
    pub transition_style: String,
    #[serde(default = "default_wallpaper_shader")]
    pub wallpaper_shader: String,
    #[serde(default = "default_wallpaper_duration_ms")]
    pub wallpaper_duration_ms: u32,
    pub lock_style: String,
    #[serde(default = "default_true_bool")]
    pub ui_sfx_enabled: bool,
    #[serde(default = "default_true_bool")]
    pub idle_dim_enabled: bool,
    #[serde(default)]
    pub auto_night_light: bool,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default = "default_window_shader")]
    pub window_shader: String,
    pub battery_low_pct: u8,
    pub thermal_warn_c: u8,
    pub bt_connect_toast: bool,
    pub welcome_seen: bool,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            depth_effect: "2.5d".into(),
            osd_timeout_ms: 1600,
            auto_show_bar: true,
            bar_auto_hide: false,
            auto_show_dock: true,
            dock_position: "left".into(),
            bar_style: "float".into(),
            bar_show_updates: true,
            bar_show_kb_layout: false,
            updates_check_aur: true,
            clock_24h: true,
            clock_seconds: false,
            desktop_widgets_enabled: true,
            desktop_auto_suspend: true,
            clip_auto_paste: true,
            auto_cinema: true,
            auto_game: true,
            game_hud_on_game: true,
            power_lock: true,
            hud_x: -1,
            hud_y: -1,
            matugen_scheme: "scheme-tonal-spot".into(),
            matugen_contrast: 0.0,
            rgb_sync_wallpaper: false,
            theme_preset: "matugen".into(),
            theme_mode: "dark".into(),
            custom_palette: vec![
                "#555473".into(),
                "#04feee".into(),
                "#00ffcb".into(),
                "#b2c8e8".into(),
                "#232235".into(),
            ],
            transition_style: "iris".into(),
            wallpaper_shader: default_wallpaper_shader(),
            wallpaper_duration_ms: default_wallpaper_duration_ms(),
            lock_style: "gacha".into(),
            ui_sfx_enabled: true,
            idle_dim_enabled: true,
            auto_night_light: false,
            reduced_motion: false,
            window_shader: default_window_shader(),
            battery_low_pct: 20,
            thermal_warn_c: 92,
            bt_connect_toast: true,
            welcome_seen: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NiriWindowInfo {
    pub id: u64,
    pub title: Option<String>,
    pub app_id: Option<String>,
    pub workspace_id: Option<u64>,
    pub is_focused: bool,
    #[serde(default)]
    pub is_floating: bool,
    #[serde(default)]
    pub is_urgent: bool,
    #[serde(default)]
    pub is_fullscreen: bool,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
}

impl NiriWindowInfo {
    /// True when the window is true fullscreen OR a non-floating game window covering
    /// the workspace (e.g. borderless `1920x1024` under a 52px top bar).
    pub fn should_auto_hide_bar(&self) -> bool {
        if self.is_fullscreen {
            return true;
        }
        if self.is_floating || self.width < 1200 || self.height < 700 {
            return false;
        }
        let app = self.app_id.as_deref().unwrap_or("").to_ascii_lowercase();
        let title = self.title.as_deref().unwrap_or("").to_ascii_lowercase();
        app.starts_with("steam_app_")
            || app.contains("gamescope")
            || app.contains("minecraft")
            || app.contains("prism")
            || app.contains("lutris")
            || app.contains("heroic")
            || app.contains("retroarch")
            || app.contains("osu")
            || app.contains("genshin")
            || app.contains("wuthering")
            || app.ends_with(".exe")
            || (app == "wine" || app.starts_with("wine-"))
            || title.contains("minecraft")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NiriSnapshot {
    pub connected: bool,
    pub focused_output: Option<String>,
    pub overview_open: bool,
    pub workspaces: Vec<NiriWorkspaceInfo>,
    pub windows: Vec<NiriWindowInfo>,
    #[serde(default)]
    pub keyboard_layouts: Vec<String>,
    #[serde(default)]
    pub current_layout_idx: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct NiriOutputMode {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
    pub is_preferred: bool,
}

const fn default_true() -> bool {
    true
}

const fn default_one_f64() -> f64 {
    1.0
}

const fn default_100_u8() -> u8 {
    100
}

const fn default_6500_u32() -> u32 {
    6500
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct NiriOutputInfo {
    pub name: String,
    pub make: String,
    pub model: String,
    pub enabled: bool,
    pub modes: Vec<NiriOutputMode>,
    pub current_mode: Option<usize>,
    pub vrr_supported: bool,
    pub vrr_enabled: bool,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub logical_w: u32,
    pub logical_h: u32,
    pub transform: String,
    #[serde(default)]
    pub physical_w_mm: u32,
    #[serde(default)]
    pub physical_h_mm: u32,
    #[serde(default)]
    pub serial: String,
    #[serde(default = "default_100_u8")]
    pub brightness: u8,
    #[serde(default = "default_6500_u32")]
    pub temp_k: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DisplayOutputSpec {
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default = "default_one_f64")]
    pub scale: f64,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub transform: String,
    #[serde(default)]
    pub vrr: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DisplayProfile {
    pub id: String,
    pub name: String,
    pub fingerprint: String,
    pub outputs: Vec<DisplayOutputSpec>,
    #[serde(default)]
    pub primary_output: String,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DisplayManagerSnapshot {
    pub outputs: Vec<NiriOutputInfo>,
    pub profiles: Vec<DisplayProfile>,
    pub current_fingerprint: String,
    pub auto_hotplug: bool,
    pub auto_open_on_new: bool,
    #[serde(default)]
    pub primary_output: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cmd: String,
    pub cpu_pct: f32,
    pub mem_mb: f32,
    pub user_owned: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SysMonitorSnapshot {
    pub cpu_pct: f32,
    pub per_core: Vec<f32>,
    pub mem_used_mb: u64,
    pub mem_total_mb: u64,
    pub swap_used_mb: u64,
    pub swap_total_mb: u64,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_name: String,
    pub gpu_util_pct: Option<u8>,
    pub gpu_vram_used_mb: Option<u64>,
    pub gpu_vram_total_mb: Option<u64>,
    pub gpu_freq_mhz: Option<u32>,
    pub fan_rpm: Option<u32>,
    pub uptime_secs: u64,
    pub processes: Vec<ProcessEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaptopStatus {
    pub tccd_available: bool,
    pub tccd_version: String,
    pub mode: String,
    pub ppd_profile: String,
    pub epp: String,
    #[serde(rename = "cpuMaxGHz")]
    pub cpu_max_ghz: f64,
    #[serde(rename = "cpuHwMaxGHz")]
    pub cpu_hw_max_ghz: f64,
    pub active_profile_id: String,
    pub active_profile_name: String,
    pub odm_profile: String,
    pub fan_mode: String,
    pub fan_profile_name: String,
    pub fan_min_speed: i64,
    pub telemetry: TelemetryInfo,
    pub keyboard: KeyboardInfo,
    pub battery: BatteryThresholds,
    pub webcam: WebcamInfo,
    pub power_supply: PowerSupplyInfo,
    pub backlight: BacklightInfo,
    #[serde(default)]
    pub rapl: RaplInfo,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaplInfo {
    pub available: bool,
    pub writable: bool,
    pub pl1_w: i64,
    pub pl2_w: i64,
    #[serde(default)]
    pub tau_s: u8,
    #[serde(default)]
    pub tau_writable: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryInfo {
    pub cpu_temp: i64,
    pub cpu_fan: i64,
    pub cpu_power_w: f64,
    pub cpu_max_w: i64,
    pub gpu_temp: i64,
    pub gpu_fan: i64,
    pub gpu_power_w: f64,
    pub gpu_max_w: i64,
    #[serde(rename = "gpuClockMHz")]
    pub gpu_clock_mhz: i64,
    #[serde(rename = "gpuMaxClockMHz")]
    pub gpu_max_clock_mhz: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardInfo {
    pub available: bool,
    pub max_brightness: i64,
    pub brightness: i64,
    pub red: i64,
    pub green: i64,
    pub blue: i64,
    pub mode: i64,
    pub fn_lock_supported: bool,
    pub fn_lock: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryThresholds {
    pub charge_start: i64,
    pub charge_end: i64,
    pub start_choices: Vec<i64>,
    pub end_choices: Vec<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebcamInfo {
    pub available: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerSupplyInfo {
    pub ac_online: bool,
    pub battery_capacity: i64,
    pub battery_status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BacklightInfo {
    pub available: bool,
    pub percent: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemePalette {
    pub bg: String,
    pub surface: String,
    pub surface_mid: String,
    pub surface_high: String,
    pub fg: String,
    pub muted: String,
    pub muted_hi: String,
    pub border: String,
    pub primary: String,
    pub on_primary: String,
    pub primary_cont: String,
    pub secondary: String,
    pub secondary_cont: String,
    pub tertiary: String,
    pub red: String,
    pub green: String,
    pub yellow: String,
    pub blue: String,
    pub magenta: String,
    pub cyan: String,
    pub sticker_border: String,
    pub sticker_shadow: String,
    pub deep: String,
    pub light_surface: String,
    pub light_surface_var: String,
    pub light_accent: String,
    pub is_dark: bool,
    pub theme_mode: String,
    pub theme_preset: String,
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self {
            bg: "#090f0f".into(),
            surface: "#0e1514".into(),
            surface_mid: "#1a2120".into(),
            surface_high: "#252b2b".into(),
            fg: "#edf4f4".into(),
            muted: "#889392".into(),
            muted_hi: "#b7c2c1".into(),
            border: "#3f4948".into(),
            primary: "#80d5d3".into(),
            on_primary: "#003736".into(),
            primary_cont: "#00504f".into(),
            secondary: "#b0ccca".into(),
            secondary_cont: "#324b4a".into(),
            tertiary: "#b2c8e8".into(),
            red: "#e29197".into(),
            green: "#8fd9a8".into(),
            yellow: "#ebd194".into(),
            blue: "#b2c8e8".into(),
            magenta: "#d7a8e0".into(),
            cyan: "#80d5d3".into(),
            sticker_border: "#00504f".into(),
            sticker_shadow: "#003a39".into(),
            deep: "#002d2c".into(),
            light_surface: "#ffffff".into(),
            light_surface_var: "#dae5e3".into(),
            light_accent: "#9cf1ef".into(),
            is_dark: true,
            theme_mode: "dark".into(),
            theme_preset: "matugen".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polkit_status_response_serializes_some_and_none() {
        let none_resp = Response::PolkitStatus { prompt: None };
        let j1 = serde_json::to_string(&none_resp).expect("serialize none");
        let r1: Response = serde_json::from_str(&j1).expect("deserialize none");
        assert!(matches!(r1, Response::PolkitStatus { prompt: None }));

        let some_resp = Response::PolkitStatus {
            prompt: Some(PolkitPromptInfo {
                cookie: "c1".into(),
                user: "luxion".into(),
                ..Default::default()
            }),
        };
        let j2 = serde_json::to_string(&some_resp).expect("serialize some");
        let r2: Response = serde_json::from_str(&j2).expect("deserialize some");
        assert!(matches!(
            r2,
            Response::PolkitStatus {
                prompt: Some(PolkitPromptInfo { cookie, .. })
            } if cookie == "c1"
        ));

        let upd = Response::Updates(UpdatesSnapshot {
            check_state: "ok".into(),
            repo_count: 3,
            aur_count: 1,
            total: 4,
            packages: vec![],
            checked_at: 123,
            ..Default::default()
        });
        let ju = serde_json::to_string(&upd).expect("serialize updates");
        let ru: Response = serde_json::from_str(&ju).expect("deserialize updates");
        assert!(matches!(ru, Response::Updates(u) if u.check_state == "ok" && u.total == 4));

        let tr = Response::Tray(TraySnapshot::default());
        let jt = serde_json::to_string(&tr).expect("serialize tray");
        let rt: Response = serde_json::from_str(&jt).expect("deserialize tray");
        assert!(matches!(rt, Response::Tray(_)));

        let pr = Response::Privacy(PrivacySnapshot::default());
        let jp = serde_json::to_string(&pr).expect("serialize privacy");
        let rp: Response = serde_json::from_str(&jp).expect("deserialize privacy");
        assert!(matches!(rp, Response::Privacy(_)));

        let ly = Response::Lyrics(LyricsSnapshot {
            track_key: "k1".into(),
            state: "ready".into(),
            synced: true,
            lines: vec![LyricLine {
                time_ms: 1200,
                text: "Hello".into(),
                words: vec![],
            }],
            ..Default::default()
        });
        let jl = serde_json::to_string(&ly).expect("serialize lyrics");
        let rl: Response = serde_json::from_str(&jl).expect("deserialize lyrics");
        assert!(matches!(rl, Response::Lyrics(l) if l.state == "ready" && l.lines.len() == 1));

        let wh = Response::Wallhaven(WallhavenSearchResult {
            query: "anime".into(),
            page: 1,
            ..Default::default()
        });
        let jw = serde_json::to_string(&wh).expect("serialize wallhaven");
        let rw: Response = serde_json::from_str(&jw).expect("deserialize wallhaven");
        assert!(matches!(rw, Response::Wallhaven(w) if w.query == "anime"));
    }

    #[test]
    fn bar_autohide_matches_fullscreen_and_borderless_games_only() {
        let borderless_game = NiriWindowInfo {
            app_id: Some("steam_app_default".into()),
            title: Some("SilverPalace".into()),
            width: 1920,
            height: 1024,
            ..Default::default()
        };
        assert!(borderless_game.should_auto_hide_bar());

        let steam_splash = NiriWindowInfo {
            app_id: Some("steam_app_default".into()),
            is_floating: true,
            width: 160,
            height: 20,
            ..Default::default()
        };
        assert!(!steam_splash.should_auto_hide_bar());

        let launcher_tiled = NiriWindowInfo {
            app_id: Some("heroic".into()),
            width: 936,
            height: 992,
            ..Default::default()
        };
        assert!(!launcher_tiled.should_auto_hide_bar());

        let firefox_max = NiriWindowInfo {
            app_id: Some("firefox".into()),
            width: 1920,
            height: 1024,
            ..Default::default()
        };
        assert!(!firefox_max.should_auto_hide_bar());

        let firefox_fs = NiriWindowInfo {
            app_id: Some("firefox".into()),
            is_fullscreen: true,
            width: 1920,
            height: 1080,
            ..Default::default()
        };
        assert!(firefox_fs.should_auto_hide_bar());
    }

    #[test]
    fn parse_request_handles_float_bearing_variants_safely() {
        let j1 = serde_json::to_string(&Request::NiriApplyOutput {
            name: "HDMI-A-2".into(),
            mode: Some("3840x2160@29.970".into()),
            scale: Some(2.0),
            x: Some(1920),
            y: Some(0),
            transform: Some("normal".into()),
            vrr: None,
            persist: true,
        })
        .expect("ser apply_output");
        assert!(matches!(
            parse_request(&j1).expect("de apply_output"),
            Request::NiriApplyOutput { name, scale: Some(s), persist: true, .. }
                if name == "HDMI-A-2" && (s - 2.0).abs() < 1e-6
        ));

        let j2 = serde_json::to_string(&Request::ThemeSetStyle {
            scheme: "scheme-tonal-spot".into(),
            contrast: 0.25,
            rgb_sync_wallpaper: true,
        })
        .expect("ser theme_set_style");
        assert!(matches!(
            parse_request(&j2).expect("de theme_set_style"),
            Request::ThemeSetStyle { contrast, .. } if (contrast - 0.25).abs() < 1e-6
        ));

        let j3 = serde_json::to_string(&Request::ConfigSave(ShellConfig::default()))
            .expect("ser config_save");
        assert!(matches!(
            parse_request(&j3).expect("de config_save"),
            Request::ConfigSave(_)
        ));

        let j4 = serde_json::to_string(&Request::DisplayApplyBatch {
            outputs: vec![DisplayOutputSpec {
                name: "eDP-1".into(),
                enabled: true,
                mode: Some("1920x1080@144.000".into()),
                scale: 1.25,
                x: 0,
                y: 0,
                transform: "Normal".into(),
                vrr: "off".into(),
            }],
            persist: true,
            save_profile_name: Some("Laptop Solo".into()),
        })
        .expect("ser display_apply_batch");
        assert!(matches!(
            parse_request(&j4).expect("de display_apply_batch"),
            Request::DisplayApplyBatch { outputs, persist: true, .. }
                if outputs.len() == 1 && (outputs[0].scale - 1.25).abs() < 1e-6
        ));
    }
}
