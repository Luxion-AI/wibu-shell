//! WibuPhone OS 2.5 — Playful 2.5D Virtual Smartphone Gimmick (`wibu-ctl ui pocket` / `Mod+M`).
//!
//! Renders a complete interactive simulated smartphone OS inside the mirrored right-tilted
//! ROG Phone 9 3D chassis (`yaw = -33°`, bottom-left by default):
//! - Lock Screen, Status Bar, Dynamic Island, Pull-Down Quick Shade, Multitasking Recents Switcher
//! - Detailed Phone Settings (Wallpapers, Dark/Light, Carrier, Pose/Position, Storage, Battery,
//!   About Phone + 5-tap Developer Mode Easter Egg)
//! - Simulated Apps: WibuChat (NPC Messenger), Telepon (Dialer + USSD + Fake Call), SekaiGram,
//!   WibuGacha (1x/10x + Pity), Playable Neon Snake, Kamera + Mini Gallery, WibuStore,
//!   Kalkulator, and Persistent Catatan (Notes).

use crate::anim::ease_out_back;
use crate::desktop_info::DesktopExtras;
use crate::phone_math::{FACE_W, PhoneOrientation, PhonePose};
use crate::phone_renderer::{PhoneChassisCanvas, PhoneScreenShader, PhoneUiEvent};
use crate::phone_screen::init_font_system;
use crate::pocket_phone_render::render_pocket_screen;
use cosmic_text::{FontSystem, SwashCache};
use iced::keyboard;
use iced::widget::{canvas, shader, stack};
use iced::{Alignment, Element, Length, Padding};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wibu_proto::{LaptopStatus, ThemePalette};

pub const POCKET_SZ: (u32, u32) = (740, 840);
pub const POCKET_DEFAULT_YAW: f32 = -33.0;
pub const POCKET_DEFAULT_PITCH: f32 = 18.0;
const OPEN_SECS: f32 = 0.30;
const CLOSE_SECS: f32 = 0.22;
const ENTER_LIFT_PX: f32 = 580.0;
const EXIT_DROP_PX: f32 = 820.0;

pub const SNAKE_COLS: i32 = 14;
pub const SNAKE_ROWS: i32 = 16;

#[derive(Debug, Clone, Copy)]
pub struct HitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl HitRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PocketAction {
    None,
    ClosePhone,
    MediaToggle,
    MediaPrev,
    MediaNext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhoneWallpaper {
    DesktopSync,
    SekaiMint,
    SakuraPop,
    CyberGrid,
    MidnightOled,
    MatrixDev,
}

impl PhoneWallpaper {
    pub const ALL: [Self; 6] = [
        Self::DesktopSync,
        Self::SekaiMint,
        Self::SakuraPop,
        Self::CyberGrid,
        Self::MidnightOled,
        Self::MatrixDev,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::DesktopSync => "Desktop Sync",
            Self::SekaiMint => "Sekai Mint",
            Self::SakuraPop => "Sakura Pop",
            Self::CyberGrid => "Cyber Grid",
            Self::MidnightOled => "Midnight OLED",
            Self::MatrixDev => "Matrix Dev",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhonePosePreset {
    RightTilt,
    LeftTilt,
    Flat,
}

impl PhonePosePreset {
    pub const fn label(self) -> &'static str {
        match self {
            Self::RightTilt => "Miring Kanan",
            Self::LeftTilt => "Miring Kiri",
            Self::Flat => "Flat 2D",
        }
    }

    pub const fn pose(self) -> PhonePose {
        match self {
            Self::RightTilt => PhonePose {
                yaw: POCKET_DEFAULT_YAW,
                pitch: POCKET_DEFAULT_PITCH,
                roll: 0.0,
            },
            Self::LeftTilt => PhonePose {
                yaw: 33.0,
                pitch: POCKET_DEFAULT_PITCH,
                roll: 0.0,
            },
            Self::Flat => PhonePose {
                yaw: 0.0,
                pitch: 0.0,
                roll: 0.0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhonePosition {
    Left,
    Center,
    Right,
}

impl PhonePosition {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Kiri",
            Self::Center => "Tengah",
            Self::Right => "Kanan",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PocketApp {
    Settings,
    Chat,
    Dialer,
    SekaiGram,
    Gacha,
    Snake,
    Camera,
    Store,
    Calculator,
    Notes,
}

impl PocketApp {
    pub const HOME_APPS: [Self; 8] = [
        Self::Chat,
        Self::SekaiGram,
        Self::Gacha,
        Self::Snake,
        Self::Store,
        Self::Calculator,
        Self::Notes,
        Self::Settings,
    ];

    pub const DOCK_APPS: [Self; 4] = [Self::Dialer, Self::Chat, Self::Camera, Self::Settings];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Settings => "Pengaturan",
            Self::Chat => "WibuChat",
            Self::Dialer => "Telepon",
            Self::SekaiGram => "SekaiGram",
            Self::Gacha => "WibuGacha",
            Self::Snake => "Neon Snake",
            Self::Camera => "Kamera",
            Self::Store => "WibuStore",
            Self::Calculator => "Kalkulator",
            Self::Notes => "Catatan",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::Chat => "WibuChat",
            Self::Dialer => "Telepon",
            Self::SekaiGram => "SekaiGram",
            Self::Gacha => "Gacha",
            Self::Snake => "Snake",
            Self::Camera => "Kamera",
            Self::Store => "Store",
            Self::Calculator => "Calc",
            Self::Notes => "Catatan",
        }
    }

    pub const fn icon_cp(self) -> &'static str {
        match self {
            Self::Settings => "\u{e8b8}",
            Self::Chat => "\u{e0b7}",
            Self::Dialer => "\u{e0b0}",
            Self::SekaiGram => "\u{e412}",
            Self::Gacha => "\u{e838}",
            Self::Snake => "\u{e338}",
            Self::Camera => "\u{e3b0}",
            Self::Store => "\u{e8cc}",
            Self::Calculator => "\u{ea5f}",
            Self::Notes => "\u{e873}",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    Main,
    Display,
    Network,
    Storage,
    Battery,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PocketScreen {
    Locked,
    Home,
    App(PocketApp),
    Recents,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatBubble {
    pub from_me: bool,
    pub text: String,
    pub time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatThread {
    pub id: String,
    pub name: String,
    pub status: String,
    pub avatar_char: String,
    pub accent_idx: u8,
    pub unread: u8,
    pub messages: Vec<ChatBubble>,
}

#[derive(Debug, Clone)]
pub struct PendingReply {
    pub thread_idx: usize,
    pub reply_text: String,
    pub deliver_at: Instant,
}

#[derive(Debug, Clone)]
pub struct ActiveFakeCall {
    pub name: String,
    pub number: String,
    pub started_at: Instant,
    pub muted: bool,
    pub speaker: bool,
}

#[derive(Debug, Clone)]
pub struct GramPost {
    pub author: String,
    pub handle: String,
    pub caption: String,
    pub scene_kind: u8,
    pub likes: u32,
    pub liked: bool,
    pub saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GachaItem {
    pub name: String,
    pub stars: u8,
    pub tag: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnakeDir {
    Up,
    Down,
    Left,
    Right,
}

impl SnakeDir {
    fn is_opposite(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Up, Self::Down)
                | (Self::Down, Self::Up)
                | (Self::Left, Self::Right)
                | (Self::Right, Self::Left)
        )
    }
}

#[derive(Debug, Clone)]
pub struct SnakeGame {
    pub body: VecDeque<(i32, i32)>,
    pub dir: SnakeDir,
    pub next_dir: SnakeDir,
    pub food: (i32, i32),
    pub score: u32,
    pub playing: bool,
    pub game_over: bool,
    pub last_step: Instant,
}

impl Default for SnakeGame {
    fn default() -> Self {
        Self::new()
    }
}

impl SnakeGame {
    pub fn new() -> Self {
        let mut body = VecDeque::new();
        body.push_back((6, 8));
        body.push_back((5, 8));
        body.push_back((4, 8));
        Self {
            body,
            dir: SnakeDir::Right,
            next_dir: SnakeDir::Right,
            food: (10, 8),
            score: 0,
            playing: false,
            game_over: false,
            last_step: Instant::now(),
        }
    }

    pub fn reset(&mut self, start_now: bool) {
        *self = Self::new();
        self.playing = start_now;
        self.last_step = Instant::now();
    }

    pub fn set_dir(&mut self, d: SnakeDir) {
        if !self.dir.is_opposite(d) {
            self.next_dir = d;
        }
    }

    pub fn step(&mut self, rng: &mut u64) -> bool {
        if !self.playing || self.game_over {
            return false;
        }
        self.dir = self.next_dir;
        let Some(&(hx, hy)) = self.body.front() else {
            return false;
        };
        let (nx, ny) = match self.dir {
            SnakeDir::Up => (hx, hy - 1),
            SnakeDir::Down => (hx, hy + 1),
            SnakeDir::Left => (hx - 1, hy),
            SnakeDir::Right => (hx + 1, hy),
        };
        if !(0..SNAKE_COLS).contains(&nx)
            || !(0..SNAKE_ROWS).contains(&ny)
            || self.body.iter().any(|&(bx, by)| bx == nx && by == ny)
        {
            self.game_over = true;
            self.playing = false;
            return true;
        }
        self.body.push_front((nx, ny));
        if (nx, ny) == self.food {
            self.score += 10;
            // Spawn next food in a free cell
            for _ in 0..48 {
                let fx = (lcg_next(rng) as i32).rem_euclid(SNAKE_COLS);
                let fy = (lcg_next(rng) as i32).rem_euclid(SNAKE_ROWS);
                if !self.body.iter().any(|&(bx, by)| bx == fx && by == fy) {
                    self.food = (fx, fy);
                    break;
                }
            }
        } else {
            self.body.pop_back();
        }
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FakePhoto {
    pub title: String,
    pub filter: u8,
    pub zoom_idx: u8,
    pub accent_idx: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreAppItem {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub size_lbl: String,
    pub rating: String,
    pub installed: bool,
}

#[derive(Debug, Clone)]
pub struct FakeNotif {
    pub app: PocketApp,
    pub title: String,
    pub body: String,
    pub time: String,
}

#[derive(Debug, Clone)]
pub struct IslandBanner {
    pub icon: &'static str,
    pub title: String,
    pub subtitle: String,
    pub accent_kind: u8, // 0=mint, 1=gold, 2=coral, 3=lavender
    pub expires_at: Instant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PocketPersist {
    pub wallpaper: PhoneWallpaper,
    pub dark_mode: bool,
    pub lock_screen_enabled: bool,
    pub pose_preset: PhonePosePreset,
    pub position: PhonePosition,
    pub carrier: String,
    pub wifi: bool,
    pub data_5g: bool,
    pub bluetooth: bool,
    pub airplane: bool,
    pub brightness: f32,
    pub dev_mode: bool,
    pub cache_gb: f32,
    pub wibugems: u32,
    pub gacha_pity: u32,
    pub gacha_total: u32,
    pub gacha_ssr: Vec<String>,
    pub snake_high_score: u32,
    pub notes: Vec<String>,
    pub installed_store_ids: Vec<String>,
    pub photos: Vec<FakePhoto>,
    pub chats: Vec<ChatThread>,
}

impl Default for PocketPersist {
    fn default() -> Self {
        Self {
            wallpaper: PhoneWallpaper::DesktopSync,
            dark_mode: true,
            lock_screen_enabled: false,
            pose_preset: PhonePosePreset::RightTilt,
            position: PhonePosition::Left,
            carrier: "WibuTel 5G+".into(),
            wifi: true,
            data_5g: true,
            bluetooth: true,
            airplane: false,
            brightness: 0.96,
            dev_mode: false,
            cache_gb: 69.4,
            wibugems: 4800,
            gacha_pity: 12,
            gacha_total: 0,
            gacha_ssr: Vec::new(),
            snake_high_score: 0,
            notes: vec![
                "Jangan lupa minum air & istirahat mata!".into(),
                "Cek preset EasyEffects Harman buat IEM baru".into(),
                "Wibu-Shell 144Hz mulus banget cok".into(),
            ],
            installed_store_ids: Vec::new(),
            photos: vec![
                FakePhoto {
                    title: "Sunset Niri".into(),
                    filter: 1,
                    zoom_idx: 1,
                    accent_idx: 0,
                },
                FakePhoto {
                    title: "Setup 144Hz".into(),
                    filter: 2,
                    zoom_idx: 0,
                    accent_idx: 2,
                },
            ],
            chats: default_chat_threads(),
        }
    }
}

pub fn default_chat_threads() -> Vec<ChatThread> {
    vec![
        ChatThread {
            id: "ibuki".into(),
            name: "Ibuki".into(),
            status: "Online · Lagi gambar".into(),
            avatar_char: "I".into(),
            accent_idx: 0,
            unread: 1,
            messages: vec![
                ChatBubble {
                    from_me: false,
                    text: "Halo sensei! Wallpaper desktopnya keren banget~".into(),
                    time: "09:12".into(),
                },
                ChatBubble {
                    from_me: false,
                    text: "HP barunya miring ke kanan nih, udah coba Gacha belum?".into(),
                    time: "09:14".into(),
                },
            ],
        },
        ChatThread {
            id: "miku".into(),
            name: "Miku AI".into(),
            status: "Online · 48kHz Hi-Fi".into(),
            avatar_char: "M".into(),
            accent_idx: 1,
            unread: 1,
            messages: vec![ChatBubble {
                from_me: false,
                text: "Konbanwa! Jangan lupa aktifin EasyEffects pas denger lagu~".into(),
                time: "08:50".into(),
            }],
        },
        ChatThread {
            id: "niri".into(),
            name: "Grup Niri Ricing".into(),
            status: "42 anggota · 144 FPS".into(),
            avatar_char: "N".into(),
            accent_idx: 2,
            unread: 2,
            messages: vec![
                ChatBubble {
                    from_me: false,
                    text: "Rico: bro RAM shell lu berapa sekarang?".into(),
                    time: "08:30".into(),
                },
                ChatBubble {
                    from_me: false,
                    text: "Rico: gila 58 MB PSS doang native Rust 144Hz!".into(),
                    time: "08:31".into(),
                },
            ],
        },
        ChatThread {
            id: "kurir".into(),
            name: "Kurir Paket".into(),
            status: "Sedang di jalan".into(),
            avatar_char: "K".into(),
            accent_idx: 3,
            unread: 0,
            messages: vec![ChatBubble {
                from_me: false,
                text: "Permisi kak, paket IEM audiophile + keycap PBT otw ya!".into(),
                time: "07:45".into(),
            }],
        },
        ChatThread {
            id: "audio".into(),
            name: "Audiophile Club".into(),
            status: "FLAC 24-bit Enjoyer".into(),
            avatar_char: "A".into(),
            accent_idx: 4,
            unread: 0,
            messages: vec![ChatBubble {
                from_me: false,
                text: "Pro-Q 3 RTA spectrumnya udah smooth parah wak!".into(),
                time: "Kemarin".into(),
            }],
        },
    ]
}

pub fn default_gram_posts() -> Vec<GramPost> {
    vec![
        GramPost {
            author: "ArchChan Official".into(),
            handle: "@arch_btw".into(),
            caption: "I use CachyOS + Niri + Wibu-Shell btw. 58 MB PSS 144Hz!".into(),
            scene_kind: 0,
            likes: 1442,
            liked: false,
            saved: false,
        },
        GramPost {
            author: "AudioSensei".into(),
            handle: "@harman_target".into(),
            caption: "Sub-bass 32Hz naik +3.5dB pake EasyEffects = surga telinga.".into(),
            scene_kind: 1,
            likes: 892,
            liked: true,
            saved: false,
        },
        GramPost {
            author: "Ramen Midnight".into(),
            handle: "@ramen_dev".into(),
            caption: "Coding Rust jam 2 pagi ditemani mie kuah hangat & lo-fi.".into(),
            scene_kind: 2,
            likes: 2310,
            liked: false,
            saved: true,
        },
        GramPost {
            author: "SekaiPop Studio".into(),
            handle: "@dark_enamel".into(),
            caption: "Double white ring + hard shadow bikin UI makin berkarakter!".into(),
            scene_kind: 3,
            likes: 675,
            liked: false,
            saved: false,
        },
    ]
}

pub fn default_store_apps(installed_ids: &[String]) -> Vec<StoreAppItem> {
    let mk = |id: &str, name: &str, desc: &str, size: &str, rating: &str| StoreAppItem {
        id: id.into(),
        name: name.into(),
        desc: desc.into(),
        size_lbl: size.into(),
        rating: rating.into(),
        installed: installed_ids.iter().any(|x| x == id),
    };
    vec![
        mk(
            "ram64",
            "Download 64GB RAM",
            "Tambah RAM DDR5 instan via cloud (100% legit no tipu)",
            "4.2 MB",
            "5.0",
        ),
        mk(
            "grass",
            "Touch Grass Tracker",
            "Pengingat harian keluar kamar & melihat matahari",
            "12 MB",
            "4.9",
        ),
        mk(
            "rtx5090",
            "Free RTX 5090 Turbo",
            "Aktifkan 999 FPS DLSS Frame Gen 16x di HP ini",
            "69 MB",
            "4.8",
        ),
        mk(
            "waifu_alarm",
            "Waifu Wake-Up Alarm",
            "Bangun pagi disapa suara anime tiap jam 06:00",
            "28 MB",
            "5.0",
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PocketHit {
    None,
    StatusBar,
    Unlock,
    NavBack,
    NavHome,
    NavRecents,
    LockNow,
    MediaToggle,
    MediaPrev,
    MediaNext,
    OpenApp(PocketApp),
    RecentsFocus(PocketApp),
    RecentsClose(PocketApp),
    RecentsClearAll,
    // Quick shade
    ShadeClose,
    ShadeToggleWifi,
    ShadeToggleData,
    ShadeToggleBt,
    ShadeToggleFlashlight,
    ShadeToggleAirplane,
    ShadeToggleDark,
    ShadeBrightness(u8),
    ShadeNotif(usize),
    ShadeClearNotifs,
    // Settings
    SettingsOpen(SettingsPage),
    SettingsWallpaper(PhoneWallpaper),
    SettingsPose(PhonePosePreset),
    SettingsPosition(PhonePosition),
    SettingsToggleLockScreen,
    SettingsToggleDark,
    SettingsCarrier(usize),
    SettingsCleanCache,
    SettingsAboutTap,
    // Chat
    ChatOpenThread(usize),
    ChatBackList,
    ChatQuickReply(usize),
    ChatSend,
    // Dialer
    DialKey(char),
    DialBackspace,
    DialCall,
    DialQuickContact(usize),
    CallToggleMute,
    CallToggleSpeaker,
    CallHangup,
    // SekaiGram
    GramLike(usize),
    GramSave(usize),
    GramRefresh,
    // Gacha
    GachaPull1,
    GachaPull10,
    GachaClaimGems,
    // Snake
    SnakeStart,
    SnakeDir(SnakeDir),
    // Camera
    CameraLens(u8),
    CameraFilter(u8),
    CameraShutter,
    CameraFocusTap(u16, u16),
    // Store
    StoreAction(usize),
    // Calculator
    CalcKey(&'static str),
    // Notes
    NotesAdd,
    NotesDelete(usize),
}

#[derive(Clone, Copy)]
pub struct PocketData<'a> {
    pub palette: &'a ThemePalette,
    pub laptop: &'a LaptopStatus,
    pub extras: &'a DesktopExtras,
}

pub struct PocketPhoneState {
    pub font_system: FontSystem,
    pub swash_cache: SwashCache,
    pub persist: PocketPersist,
    pub screen: PocketScreen,
    pub open_apps: Vec<PocketApp>,
    pub settings_page: SettingsPage,
    pub about_taps: u8,
    pub shade_open: bool,
    pub shade_progress: f32,
    pub flashlight_on: bool,
    pub island: Option<IslandBanner>,
    pub notifs: Vec<FakeNotif>,
    // Chat state
    pub active_chat: Option<usize>,
    pub chat_input: String,
    pub pending_reply: Option<PendingReply>,
    // Dialer state
    pub dial_input: String,
    pub active_call: Option<ActiveFakeCall>,
    pub ussd_modal: Option<(String, String)>,
    // SekaiGram state
    pub gram_posts: Vec<GramPost>,
    pub gram_scroll: f32,
    // Gacha state
    pub gacha_last: Vec<GachaItem>,
    pub gacha_flash: f32,
    // Snake state
    pub snake: SnakeGame,
    // Camera state
    pub cam_zoom: u8,
    pub cam_filter: u8,
    pub cam_flash: f32,
    pub cam_focus: Option<(f32, f32, Instant)>,
    // Store state
    pub store_items: Vec<StoreAppItem>,
    pub store_installing: Option<(usize, f32)>,
    // Calculator state
    pub calc_expr: String,
    pub calc_result: String,
    // Notes state
    pub note_input: String,
    // 2.5D Pose & Animation state
    pub base_pose: PhonePose,
    pub target_pose: PhonePose,
    pub render_pose: PhonePose,
    pub y_lift: f32,
    open_pending: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    last_tick: Instant,
    rng: u64,
    pub hits: Vec<(HitRect, PocketHit)>,
    pub hover_hit: PocketHit,
    pub frame_pixels: Arc<Vec<u8>>,
    pub tex_gen: u64,
}

pub const CARRIERS: &[&str] = &["WibuTel 5G+", "SekaiNet 6G", "NiriMobile", "IndiWibu"];

impl PocketPhoneState {
    pub fn new(flat_default: bool) -> Self {
        let mut persist = load_persist();
        if flat_default {
            persist.pose_preset = PhonePosePreset::Flat;
        }
        let base_pose = persist.pose_preset.pose();
        let store_items = default_store_apps(&persist.installed_store_ids);
        let notifs = vec![
            FakeNotif {
                app: PocketApp::Chat,
                title: "Ibuki".into(),
                body: "HP barunya miring ke kanan nih, udah coba Gacha belum?".into(),
                time: "Baru saja".into(),
            },
            FakeNotif {
                app: PocketApp::Chat,
                title: "Grup Niri Ricing".into(),
                body: "Rico: gila 58 MB PSS doang native Rust 144Hz!".into(),
                time: "5m lalu".into(),
            },
            FakeNotif {
                app: PocketApp::Store,
                title: "WibuStore".into(),
                body: "Update tersedia: Download 64GB RAM v2.5".into(),
                time: "12m lalu".into(),
            },
        ];
        let seed = Instant::now().elapsed().as_nanos() as u64 ^ 0x517cc1b727220a95;
        Self {
            font_system: init_font_system(),
            swash_cache: SwashCache::new(),
            persist,
            screen: PocketScreen::Home,
            open_apps: vec![PocketApp::Chat, PocketApp::Settings],
            settings_page: SettingsPage::Main,
            about_taps: 0,
            shade_open: false,
            shade_progress: 0.0,
            flashlight_on: false,
            island: None,
            notifs,
            active_chat: None,
            chat_input: String::new(),
            pending_reply: None,
            dial_input: String::new(),
            active_call: None,
            ussd_modal: None,
            gram_posts: default_gram_posts(),
            gram_scroll: 0.0,
            gacha_last: Vec::new(),
            gacha_flash: 0.0,
            snake: SnakeGame::new(),
            cam_zoom: 1,
            cam_filter: 0,
            cam_flash: 0.0,
            cam_focus: None,
            store_items,
            store_installing: None,
            calc_expr: String::new(),
            calc_result: "0".into(),
            note_input: String::new(),
            base_pose,
            target_pose: base_pose,
            render_pose: base_pose,
            y_lift: 0.0,
            open_pending: false,
            open_started: None,
            close_started: None,
            last_tick: Instant::now(),
            rng: seed.max(1),
            hits: Vec::with_capacity(64),
            hover_hit: PocketHit::None,
            frame_pixels: Arc::new(Vec::new()),
            tex_gen: 0,
        }
    }

    pub fn alignment(&self) -> (Alignment, Padding) {
        match self.persist.position {
            PhonePosition::Left => (
                Alignment::Start,
                Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 0.0,
                    left: 34.0,
                },
            ),
            PhonePosition::Center => (Alignment::Center, Padding::ZERO),
            PhonePosition::Right => (
                Alignment::End,
                Padding {
                    top: 0.0,
                    right: 34.0,
                    bottom: 0.0,
                    left: 0.0,
                },
            ),
        }
    }

    pub fn start_open_animation(&mut self, data: PocketData<'_>, surface_ready: bool) {
        self.close_started = None;
        self.shade_open = false;
        self.shade_progress = 0.0;
        self.hover_hit = PocketHit::None;
        self.ussd_modal = None;
        if self.persist.lock_screen_enabled {
            self.screen = PocketScreen::Locked;
        } else if self.screen == PocketScreen::Locked {
            self.screen = PocketScreen::Home;
        }
        let now = Instant::now();
        if surface_ready {
            self.open_pending = false;
            self.open_started = Some(now);
        } else {
            self.open_started = None;
            self.open_pending = true;
        }
        self.last_tick = now;
        self.y_lift = ENTER_LIFT_PX;
        self.render_pose = PhonePose {
            yaw: self.base_pose.yaw + 15.0,
            pitch: self.base_pose.pitch + 9.0,
            roll: -9.0,
        };
        self.redraw(data);
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.open_pending && self.open_started.is_none() {
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
    }

    pub fn start_close_animation(&mut self) -> bool {
        if self.close_started.is_some() {
            return false;
        }
        self.open_pending = false;
        self.open_started = None;
        self.snake.playing = false;
        self.close_started = Some(Instant::now());
        self.last_tick = Instant::now();
        save_persist(&self.persist);
        true
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn is_transitioning(&self) -> bool {
        self.open_pending || self.open_started.is_some() || self.close_started.is_some()
    }

    pub fn has_active_animation(&self) -> bool {
        let shade_target = if self.shade_open { 1.0 } else { 0.0 };
        self.open_pending
            || self.open_started.is_some()
            || self.close_started.is_some()
            || (self.base_pose.yaw - self.target_pose.yaw).abs() > 0.08
            || (self.base_pose.pitch - self.target_pose.pitch).abs() > 0.08
            || (self.shade_progress - shade_target).abs() > 0.005
            || self.gacha_flash > 0.01
            || self.cam_flash > 0.01
            || self.store_installing.is_some()
            || self.pending_reply.is_some()
            || self.island.is_some()
            || (self.screen == PocketScreen::App(PocketApp::Snake) && self.snake.playing)
            || self.active_call.is_some()
    }

    pub fn step_animations(&mut self, now: Instant, data: PocketData<'_>) -> (bool, bool) {
        if self.open_pending && self.open_started.is_none() {
            if now.saturating_duration_since(self.last_tick) < Duration::from_millis(120) {
                return (false, false);
            }
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.04);
        self.last_tick = now;

        let prev_lift = self.y_lift;
        let prev_pose = self.render_pose;
        let was_moving = self.open_started.is_some() || self.close_started.is_some();
        let mut need_screen_redraw = false;

        let pose_alpha = 1.0 - (-dt * 14.0).exp();
        self.base_pose.yaw += (self.target_pose.yaw - self.base_pose.yaw) * pose_alpha;
        self.base_pose.pitch += (self.target_pose.pitch - self.base_pose.pitch) * pose_alpha;
        if (self.base_pose.yaw - self.target_pose.yaw).abs() <= 0.08 {
            self.base_pose.yaw = self.target_pose.yaw;
        }
        if (self.base_pose.pitch - self.target_pose.pitch).abs() <= 0.08 {
            self.base_pose.pitch = self.target_pose.pitch;
        }

        let mut finished_close = false;
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            let lift_k = ease_out_back(t, 0.92);
            let tilt_k = 1.0 - (1.0 - t).powi(3);
            self.y_lift = (1.0 - lift_k) * ENTER_LIFT_PX;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw + (1.0 - tilt_k) * 15.0,
                pitch: self.base_pose.pitch + (1.0 - tilt_k) * 9.0,
                roll: -(1.0 - tilt_k) * 9.0,
            };
            if t >= 1.0 {
                self.open_started = None;
                self.y_lift = 0.0;
                self.render_pose = self.base_pose;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            let drop_k = t * t * (0.45 + 0.55 * t);
            let tilt_k = 1.0 - (1.0 - t).powi(3);
            self.y_lift = drop_k * EXIT_DROP_PX;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw + tilt_k * 14.0,
                pitch: self.base_pose.pitch + tilt_k * 8.0,
                roll: -tilt_k * 11.0,
            };
            if t >= 1.0 {
                self.close_started = None;
                finished_close = true;
            }
        } else {
            self.y_lift = 0.0;
            self.render_pose = self.base_pose;
        }

        // Internal OS animations (only step screen visuals when not mid-flight open/close!)
        if !self.is_transitioning() {
            let shade_target = if self.shade_open { 1.0 } else { 0.0 };
            if (self.shade_progress - shade_target).abs() > 0.005 {
                let k = 1.0 - (-dt * 16.0).exp();
                self.shade_progress += (shade_target - self.shade_progress) * k;
                if (self.shade_progress - shade_target).abs() <= 0.005 {
                    self.shade_progress = shade_target;
                }
                need_screen_redraw = true;
            }
            if self.gacha_flash > 0.01 {
                self.gacha_flash = (self.gacha_flash - dt * 2.4).max(0.0);
                need_screen_redraw = true;
            }
            if self.cam_flash > 0.01 {
                self.cam_flash = (self.cam_flash - dt * 3.4).max(0.0);
                need_screen_redraw = true;
            }
            if let Some((_, _, t0)) = self.cam_focus
                && now.saturating_duration_since(t0) > Duration::from_millis(1200)
            {
                self.cam_focus = None;
                need_screen_redraw = true;
            }
            if let Some(ref isl) = self.island
                && now >= isl.expires_at
            {
                self.island = None;
                need_screen_redraw = true;
            }
            if let Some(pend) = self.pending_reply.as_ref()
                && now >= pend.deliver_at
            {
                let pend = self.pending_reply.take().expect("pending reply");
                if let Some(th) = self.persist.chats.get_mut(pend.thread_idx) {
                    let t_lbl = now_hm();
                    th.messages.push(ChatBubble {
                        from_me: false,
                        text: pend.reply_text.clone(),
                        time: t_lbl.clone(),
                    });
                    if self.screen != PocketScreen::App(PocketApp::Chat)
                        || self.active_chat != Some(pend.thread_idx)
                    {
                        th.unread = th.unread.saturating_add(1);
                    }
                    let sender = th.name.clone();
                    self.notifs.insert(
                        0,
                        FakeNotif {
                            app: PocketApp::Chat,
                            title: sender.clone(),
                            body: pend.reply_text.clone(),
                            time: t_lbl,
                        },
                    );
                    self.notifs.truncate(6);
                    self.show_island("\u{e0b7}", sender, pend.reply_text, 0);
                    save_persist(&self.persist);
                    need_screen_redraw = true;
                }
            }
            if let Some((idx, prog)) = self.store_installing {
                let next_p = (prog + dt * 0.65).min(1.0);
                if next_p >= 1.0 {
                    self.store_installing = None;
                    if let Some(it) = self.store_items.get_mut(idx) {
                        it.installed = true;
                        let id = it.id.clone();
                        let name = it.name.clone();
                        if !self.persist.installed_store_ids.contains(&id) {
                            self.persist.installed_store_ids.push(id);
                        }
                        self.show_island("\u{e86c}", "Terpasang!", name, 0);
                        save_persist(&self.persist);
                    }
                } else {
                    self.store_installing = Some((idx, next_p));
                }
                need_screen_redraw = true;
            }
            if self.screen == PocketScreen::App(PocketApp::Snake)
                && self.snake.playing
                && now.saturating_duration_since(self.snake.last_step) >= Duration::from_millis(135)
            {
                self.snake.last_step = now;
                let mut rng = self.rng;
                if self.snake.step(&mut rng) {
                    self.rng = rng;
                    if self.snake.score > self.persist.snake_high_score {
                        self.persist.snake_high_score = self.snake.score;
                        save_persist(&self.persist);
                    }
                    if self.snake.game_over {
                        self.show_island(
                            "\u{e338}",
                            "Game Over!",
                            format!("Skor {} · Best {}", self.snake.score, self.persist.snake_high_score),
                            2,
                        );
                    }
                    need_screen_redraw = true;
                }
            }
            if let Some(ref call) = self.active_call {
                // Redraw once per second for live call timer & rotating subtitles
                let sec = call.started_at.elapsed().as_secs();
                let prev_sec = now
                    .checked_sub(Duration::from_millis((dt * 1000.0) as u64))
                    .unwrap_or(call.started_at)
                    .saturating_duration_since(call.started_at)
                    .as_secs();
                if sec != prev_sec {
                    need_screen_redraw = true;
                }
            }
        }

        if need_screen_redraw {
            self.redraw(data);
        }

        let still_moving = self.open_started.is_some() || self.close_started.is_some();
        let changed_chassis = (self.y_lift - prev_lift).abs() > 0.05
            || (self.render_pose.yaw - prev_pose.yaw).abs() > 0.02
            || (self.render_pose.pitch - prev_pose.pitch).abs() > 0.02
            || (self.render_pose.roll - prev_pose.roll).abs() > 0.02
            || (was_moving && !still_moving);

        (changed_chassis, finished_close)
    }

    pub fn show_island(
        &mut self,
        icon: &'static str,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        accent_kind: u8,
    ) {
        self.island = Some(IslandBanner {
            icon,
            title: title.into(),
            subtitle: subtitle.into(),
            accent_kind,
            expires_at: Instant::now() + Duration::from_millis(2800),
        });
    }

    pub fn open_app(&mut self, app: PocketApp) {
        self.shade_open = false;
        self.ussd_modal = None;
        self.screen = PocketScreen::App(app);
        self.open_apps.retain(|&a| a != app);
        self.open_apps.insert(0, app);
        if app == PocketApp::Settings {
            self.settings_page = SettingsPage::Main;
        }
        if app == PocketApp::Snake && self.snake.game_over {
            self.snake.reset(false);
        }
    }

    pub fn go_back(&mut self) -> bool {
        if self.ussd_modal.is_some() {
            self.ussd_modal = None;
            return true;
        }
        if self.shade_open {
            self.shade_open = false;
            return true;
        }
        match self.screen {
            PocketScreen::Locked => false,
            PocketScreen::Home => false,
            PocketScreen::Recents => {
                self.screen = PocketScreen::Home;
                true
            }
            PocketScreen::App(PocketApp::Settings) if self.settings_page != SettingsPage::Main => {
                self.settings_page = SettingsPage::Main;
                true
            }
            PocketScreen::App(PocketApp::Chat) if self.active_chat.is_some() => {
                self.active_chat = None;
                true
            }
            PocketScreen::App(_) => {
                self.snake.playing = false;
                self.screen = PocketScreen::Home;
                true
            }
        }
    }

    pub fn hit_test(&self, fx: f32, fy: f32) -> PocketHit {
        for (rect, hit) in self.hits.iter().rev() {
            if rect.contains(fx, fy) {
                return hit.clone();
            }
        }
        PocketHit::None
    }

    pub fn handle_hover(&mut self, face: Option<(f32, f32)>, data: PocketData<'_>) {
        let next = face
            .map(|(fx, fy)| self.hit_test(fx, fy))
            .unwrap_or(PocketHit::None);
        if next != self.hover_hit {
            self.hover_hit = next;
            if !self.is_transitioning() {
                self.redraw(data);
            }
        }
    }

    pub fn handle_scroll(&mut self, dy: f32, data: PocketData<'_>) {
        if self.screen == PocketScreen::App(PocketApp::SekaiGram) {
            self.gram_scroll = (self.gram_scroll - dy * 48.0).clamp(0.0, 920.0);
            self.redraw(data);
        }
    }

    pub fn handle_click(&mut self, fx: f32, fy: f32, data: PocketData<'_>) -> PocketAction {
        let mut hit = self.hit_test(fx, fy);
        if matches!(hit, PocketHit::CameraFocusTap(_, _)) {
            hit = PocketHit::CameraFocusTap(fx.clamp(60.0, FACE_W - 60.0) as u16, fy.clamp(120.0, 740.0) as u16);
        }
        if hit == PocketHit::None {
            if self.ussd_modal.is_some() {
                self.ussd_modal = None;
                self.redraw(data);
            }
            return PocketAction::None;
        }
        let act = self.apply_hit(hit);
        self.redraw(data);
        act
    }

    fn apply_hit(&mut self, hit: PocketHit) -> PocketAction {
        match hit {
            PocketHit::None => {}
            PocketHit::StatusBar => {
                if self.screen != PocketScreen::Locked {
                    self.shade_open = !self.shade_open;
                }
            }
            PocketHit::Unlock => {
                self.screen = PocketScreen::Home;
                self.show_island("\u{e898}", "WibuOS Unlocked", "Selamat datang kembali!", 0);
            }
            PocketHit::NavBack => {
                let _ = self.go_back();
            }
            PocketHit::NavHome => {
                self.shade_open = false;
                self.ussd_modal = None;
                self.snake.playing = false;
                self.screen = PocketScreen::Home;
            }
            PocketHit::NavRecents => {
                self.shade_open = false;
                self.snake.playing = false;
                self.screen = if self.screen == PocketScreen::Recents {
                    PocketScreen::Home
                } else {
                    PocketScreen::Recents
                };
            }
            PocketHit::LockNow => {
                self.shade_open = false;
                self.snake.playing = false;
                self.screen = PocketScreen::Locked;
            }
            PocketHit::MediaToggle => return PocketAction::MediaToggle,
            PocketHit::MediaPrev => return PocketAction::MediaPrev,
            PocketHit::MediaNext => return PocketAction::MediaNext,
            PocketHit::OpenApp(app) => self.open_app(app),
            PocketHit::RecentsFocus(app) => self.open_app(app),
            PocketHit::RecentsClose(app) => {
                self.open_apps.retain(|&a| a != app);
                if self.open_apps.is_empty() {
                    self.screen = PocketScreen::Home;
                }
            }
            PocketHit::RecentsClearAll => {
                self.open_apps.clear();
                self.screen = PocketScreen::Home;
                self.show_island("\u{e0b8}", "RAM Bersih!", "Semua app simulasi ditutup", 0);
            }
            PocketHit::ShadeClose => {
                self.shade_open = false;
            }
            PocketHit::ShadeToggleWifi => {
                self.persist.wifi = !self.persist.wifi;
                if self.persist.wifi {
                    self.persist.airplane = false;
                }
                self.show_island(
                    "\u{e63e}",
                    "Wi-Fi",
                    if self.persist.wifi { "Tersambung: WibuNet_5G" } else { "Dimatikan" },
                    0,
                );
                save_persist(&self.persist);
            }
            PocketHit::ShadeToggleData => {
                self.persist.data_5g = !self.persist.data_5g;
                if self.persist.data_5g {
                    self.persist.airplane = false;
                }
                self.show_island(
                    "\u{e1d8}",
                    self.persist.carrier.clone(),
                    if self.persist.data_5g { "5G+ Ultra Cepat Aktif" } else { "Data Seluler OFF" },
                    0,
                );
                save_persist(&self.persist);
            }
            PocketHit::ShadeToggleBt => {
                self.persist.bluetooth = !self.persist.bluetooth;
                self.show_island(
                    "\u{e1a7}",
                    "Bluetooth",
                    if self.persist.bluetooth { "Moondrop TWS Tersambung" } else { "Dimatikan" },
                    3,
                );
                save_persist(&self.persist);
            }
            PocketHit::ShadeToggleFlashlight => {
                self.flashlight_on = !self.flashlight_on;
                self.show_island(
                    "\u{f00b}",
                    "Senter LED",
                    if self.flashlight_on { "Menyala Terang!" } else { "Dimatikan" },
                    1,
                );
            }
            PocketHit::ShadeToggleAirplane => {
                self.persist.airplane = !self.persist.airplane;
                if self.persist.airplane {
                    self.persist.wifi = false;
                    self.persist.data_5g = false;
                } else {
                    self.persist.wifi = true;
                    self.persist.data_5g = true;
                }
                self.show_island(
                    "\u{e195}",
                    "Mode Pesawat",
                    if self.persist.airplane { "Aktif · Sinyal Off" } else { "Nonaktif · Sinyal On" },
                    2,
                );
                save_persist(&self.persist);
            }
            PocketHit::ShadeToggleDark | PocketHit::SettingsToggleDark => {
                self.persist.dark_mode = !self.persist.dark_mode;
                self.show_island(
                    "\u{e51c}",
                    "Tema WibuOS",
                    if self.persist.dark_mode { "Mode Gelap Enamel" } else { "Mode Terang Crisp" },
                    0,
                );
                save_persist(&self.persist);
            }
            PocketHit::ShadeBrightness(pct) => {
                self.persist.brightness = (f32::from(pct) / 100.0).clamp(0.35, 1.0);
                save_persist(&self.persist);
            }
            PocketHit::ShadeNotif(idx) => {
                if idx < self.notifs.len() {
                    let app = self.notifs.remove(idx).app;
                    self.open_app(app);
                }
            }
            PocketHit::ShadeClearNotifs => {
                self.notifs.clear();
            }
            PocketHit::SettingsOpen(page) => {
                self.settings_page = page;
            }
            PocketHit::SettingsWallpaper(wp) => {
                self.persist.wallpaper = wp;
                self.show_island("\u{e3f4}", "Wallpaper HP", wp.label(), 0);
                save_persist(&self.persist);
            }
            PocketHit::SettingsPose(preset) => {
                self.persist.pose_preset = preset;
                self.target_pose = preset.pose();
                self.show_island("\u{e8d4}", "Sudut 3D HP", preset.label(), 0);
                save_persist(&self.persist);
            }
            PocketHit::SettingsPosition(pos) => {
                self.persist.position = pos;
                self.show_island("\u{e89f}", "Posisi Layar", pos.label(), 0);
                save_persist(&self.persist);
            }
            PocketHit::SettingsToggleLockScreen => {
                self.persist.lock_screen_enabled = !self.persist.lock_screen_enabled;
                save_persist(&self.persist);
            }
            PocketHit::SettingsCarrier(idx) => {
                if let Some(&c) = CARRIERS.get(idx) {
                    self.persist.carrier = c.to_string();
                    self.show_island("\u{e1d8}", "Operator", c, 0);
                    save_persist(&self.persist);
                }
            }
            PocketHit::SettingsCleanCache => {
                let freed = self.persist.cache_gb;
                self.persist.cache_gb = 0.4;
                self.show_island(
                    "\u{e872}",
                    "Cache Dibersihkan!",
                    format!("{freed:.1} GB meme dibersihkan"),
                    0,
                );
                save_persist(&self.persist);
            }
            PocketHit::SettingsAboutTap => {
                self.about_taps = self.about_taps.saturating_add(1);
                if self.about_taps >= 5 && !self.persist.dev_mode {
                    self.persist.dev_mode = true;
                    self.persist.wallpaper = PhoneWallpaper::MatrixDev;
                    self.show_island(
                        "\u{e86f}",
                        "Developer Mode Aktif!",
                        "Easter Egg WibuOS + Matrix Wallpaper!",
                        1,
                    );
                    save_persist(&self.persist);
                } else if !self.persist.dev_mode {
                    let left = 5u8.saturating_sub(self.about_taps);
                    self.show_island(
                        "\u{e86f}",
                        "WibuOS 2.5",
                        format!("Tap {left}x lagi untuk Developer Mode"),
                        3,
                    );
                }
            }
            PocketHit::ChatOpenThread(idx) => {
                if let Some(th) = self.persist.chats.get_mut(idx) {
                    th.unread = 0;
                    self.active_chat = Some(idx);
                    self.chat_input.clear();
                }
            }
            PocketHit::ChatBackList => {
                self.active_chat = None;
            }
            PocketHit::ChatQuickReply(idx) => {
                let text = quick_replies_for(self.active_chat.unwrap_or(0))
                    .get(idx)
                    .copied()
                    .unwrap_or("Oke gas!");
                self.send_chat_message(text.to_string());
            }
            PocketHit::ChatSend => {
                let txt = std::mem::take(&mut self.chat_input);
                if !txt.trim().is_empty() {
                    self.send_chat_message(txt.trim().to_string());
                }
            }
            PocketHit::DialKey(ch) => {
                if self.dial_input.len() < 16 {
                    self.dial_input.push(ch);
                }
            }
            PocketHit::DialBackspace => {
                self.dial_input.pop();
            }
            PocketHit::DialCall => {
                let num = self.dial_input.trim().to_string();
                self.trigger_dial(&num);
            }
            PocketHit::DialQuickContact(idx) => {
                let contacts = [
                    ("Ibuki", "0812-3456-IBUK"),
                    ("Miku AI", "0839-3939-MIKU"),
                    ("Kurir Paket", "0899-1337-JNE"),
                ];
                if let Some(&(name, num)) = contacts.get(idx) {
                    self.start_fake_call(name.into(), num.into());
                }
            }
            PocketHit::CallToggleMute => {
                if let Some(c) = self.active_call.as_mut() {
                    c.muted = !c.muted;
                }
            }
            PocketHit::CallToggleSpeaker => {
                if let Some(c) = self.active_call.as_mut() {
                    c.speaker = !c.speaker;
                }
            }
            PocketHit::CallHangup => {
                if let Some(c) = self.active_call.take() {
                    let secs = c.started_at.elapsed().as_secs();
                    self.show_island(
                        "\u{e0b1}",
                        "Panggilan Selesai",
                        format!("{} · {:02}:{:02}", c.name, secs / 60, secs % 60),
                        2,
                    );
                }
            }
            PocketHit::GramLike(idx) => {
                if let Some(p) = self.gram_posts.get_mut(idx) {
                    p.liked = !p.liked;
                    if p.liked {
                        p.likes += 1;
                    } else {
                        p.likes = p.likes.saturating_sub(1);
                    }
                }
            }
            PocketHit::GramSave(idx) => {
                if let Some(p) = self.gram_posts.get_mut(idx) {
                    p.saved = !p.saved;
                }
            }
            PocketHit::GramRefresh => {
                self.gram_posts.rotate_left(1);
                self.gram_scroll = 0.0;
                self.show_island("\u{e5d5}", "SekaiGram", "Feed diperbarui!", 0);
            }
            PocketHit::GachaPull1 => self.do_gacha_pulls(1),
            PocketHit::GachaPull10 => self.do_gacha_pulls(10),
            PocketHit::GachaClaimGems => {
                self.persist.wibugems = self.persist.wibugems.saturating_add(1600);
                self.show_island("\u{e838}", "+1600 WibuGem!", "Bonus harian diklaim!", 1);
                save_persist(&self.persist);
            }
            PocketHit::SnakeStart => {
                self.snake.reset(true);
            }
            PocketHit::SnakeDir(d) => {
                if !self.snake.playing && !self.snake.game_over {
                    self.snake.playing = true;
                }
                self.snake.set_dir(d);
            }
            PocketHit::CameraLens(z) => {
                self.cam_zoom = z.min(2);
            }
            PocketHit::CameraFilter(f) => {
                self.cam_filter = f.min(3);
            }
            PocketHit::CameraShutter => {
                self.cam_flash = 1.0;
                let n = self.persist.photos.len() + 1;
                let filter_name = ["Normal", "Anime", "CRT", "Mono"][self.cam_filter as usize];
                self.persist.photos.insert(
                    0,
                    FakePhoto {
                        title: format!("Foto #{n} ({filter_name})"),
                        filter: self.cam_filter,
                        zoom_idx: self.cam_zoom,
                        accent_idx: (lcg_next(&mut self.rng) % 5) as u8,
                    },
                );
                self.persist.photos.truncate(12);
                self.show_island("\u{e3b0}", "Cekrek!", format!("Foto #{n} disimpan ke Galeri"), 0);
                save_persist(&self.persist);
            }
            PocketHit::CameraFocusTap(x, y) => {
                self.cam_focus = Some((f32::from(x), f32::from(y), Instant::now()));
            }
            PocketHit::StoreAction(idx) => {
                if let Some(item) = self.store_items.get_mut(idx) {
                    if item.installed {
                        item.installed = false;
                        let id = item.id.clone();
                        let name = item.name.clone();
                        self.persist.installed_store_ids.retain(|x| x != &id);
                        self.show_island("\u{e872}", "Dihapus", name, 2);
                        save_persist(&self.persist);
                    } else if self.store_installing.is_none() {
                        let name = item.name.clone();
                        self.store_installing = Some((idx, 0.05));
                        self.show_island("\u{f090}", "Mengunduh...", name, 0);
                    }
                }
            }
            PocketHit::CalcKey(k) => self.apply_calc_key(k),
            PocketHit::NotesAdd => {
                let txt = std::mem::take(&mut self.note_input);
                if !txt.trim().is_empty() {
                    self.persist.notes.insert(0, txt.trim().to_string());
                    self.persist.notes.truncate(12);
                    self.show_island("\u{e873}", "Catatan Disimpan", "Tersimpan lokal di HP", 0);
                    save_persist(&self.persist);
                }
            }
            PocketHit::NotesDelete(idx) => {
                if idx < self.persist.notes.len() {
                    self.persist.notes.remove(idx);
                    save_persist(&self.persist);
                }
            }
        }
        PocketAction::None
    }

    pub fn send_chat_message(&mut self, msg: String) {
        let Some(idx) = self.active_chat else {
            return;
        };
        let Some(th) = self.persist.chats.get_mut(idx) else {
            return;
        };
        th.messages.push(ChatBubble {
            from_me: true,
            text: msg.clone(),
            time: now_hm(),
        });
        let contact_id = th.id.clone();
        let reply = generate_npc_reply(&contact_id, &msg, &mut self.rng);
        self.pending_reply = Some(PendingReply {
            thread_idx: idx,
            reply_text: reply,
            deliver_at: Instant::now() + Duration::from_millis(750),
        });
        save_persist(&self.persist);
    }

    pub fn trigger_dial(&mut self, num: &str) {
        match num {
            "" => {
                self.show_island("\u{e0b0}", "Telepon", "Ketik nomor atau pilih kontak!", 3);
            }
            "*#06#" => {
                self.ussd_modal = Some((
                    "Info IMEI WibuPhone 9 Pro".into(),
                    "IMEI 1: 1440-WIBU-0058-RUST\nIMEI 2: 2026-NIRI-SEKAI-PRO\nStatus: 100% Asli Gimmick".into(),
                ));
            }
            "*#1337#" => {
                self.persist.dev_mode = true;
                self.persist.wallpaper = PhoneWallpaper::MatrixDev;
                self.ussd_modal = Some((
                    "HACKER MODE UNLOCKED".into(),
                    "Akses root imajiner berhasil!\nMatrix Dev Wallpaper diaktifkan.".into(),
                ));
                save_persist(&self.persist);
            }
            "911" | "112" => {
                self.ussd_modal = Some((
                    "Polisi Wibu Siaga 24/7".into(),
                    "Laporan diterima! Tim patroli anti-slop\nsedang meluncur ke desktopmu.".into(),
                ));
            }
            other => {
                if self.persist.airplane {
                    self.show_island("\u{e195}", "Mode Pesawat Aktif", "Matikan dulu di Quick Shade!", 2);
                } else {
                    self.start_fake_call("Nomor Tidak Dikenal".into(), other.to_string());
                }
            }
        }
    }

    fn start_fake_call(&mut self, name: String, number: String) {
        self.active_call = Some(ActiveFakeCall {
            name: name.clone(),
            number,
            started_at: Instant::now(),
            muted: false,
            speaker: false,
        });
        self.show_island("\u{e0b0}", "Memanggil...", name, 0);
    }

    pub fn do_gacha_pulls(&mut self, count: u32) {
        let cost = count * 160;
        if self.persist.wibugems < cost {
            self.show_island(
                "\u{e838}",
                "WibuGem Kurang!",
                "Klik +1600 Claim buat isi ulang gratis!",
                2,
            );
            return;
        }
        self.persist.wibugems -= cost;
        let mut results = Vec::with_capacity(count as usize);
        let mut got_ssr = None;
        let mut got_sr = false;
        for i in 0..count {
            self.persist.gacha_pity += 1;
            self.persist.gacha_total += 1;
            let roll = (lcg_next(&mut self.rng) % 1000) as u32;
            let ssr_chance = if self.persist.gacha_pity >= 80 {
                1000
            } else if self.persist.gacha_pity >= 65 {
                120
            } else {
                25
            };
            let is_ssr = roll < ssr_chance;
            let is_sr = !is_ssr && (roll < 175 || (count == 10 && i == 9 && !got_sr));
            let item = if is_ssr {
                self.persist.gacha_pity = 0;
                let pool = [
                    ("Arch-Chan EX", "SSR · Distro"),
                    ("Miku 144Hz", "SSR · Audio"),
                    ("Ibuki Tactical", "SSR · Theme"),
                    ("Ferris Rust God", "SSR · Core"),
                ];
                let pick = pool[(lcg_next(&mut self.rng) as usize) % pool.len()];
                if !self.persist.gacha_ssr.iter().any(|s| s == pick.0) {
                    self.persist.gacha_ssr.push(pick.0.to_string());
                }
                got_ssr = Some(pick.0);
                GachaItem {
                    name: pick.0.into(),
                    stars: 5,
                    tag: pick.1.into(),
                }
            } else if is_sr {
                got_sr = true;
                let pool = [
                    ("Niri Tile Master", "4★ · WM"),
                    ("Matugen Prism", "4★ · Color"),
                    ("IEM Harman Pro", "4★ · Audio"),
                    ("Wayland Knight", "4★ · GPU"),
                ];
                let pick = pool[(lcg_next(&mut self.rng) as usize) % pool.len()];
                GachaItem {
                    name: pick.0.into(),
                    stars: 4,
                    tag: pick.1.into(),
                }
            } else {
                let pool = [
                    ("Kabel Type-C", "3★ · Gear"),
                    ("Thermal Paste", "3★ · Cool"),
                    ("Keycap PBT", "3★ · Tactile"),
                    ("Kopi Sachet", "3★ · Buff"),
                    ("Stiker Anime", "3★ · Deco"),
                ];
                let pick = pool[(lcg_next(&mut self.rng) as usize) % pool.len()];
                GachaItem {
                    name: pick.0.into(),
                    stars: 3,
                    tag: pick.1.into(),
                }
            };
            results.push(item);
        }
        self.gacha_last = results;
        self.gacha_flash = 1.0;
        if let Some(ssr) = got_ssr {
            self.show_island("\u{e838}", "5★ SSR JACKPOT!!", ssr, 1);
        }
        save_persist(&self.persist);
    }

    fn apply_calc_key(&mut self, k: &str) {
        match k {
            "C" => {
                self.calc_expr.clear();
                self.calc_result = "0".into();
            }
            "⌫" => {
                self.calc_expr.pop();
                if self.calc_expr.is_empty() {
                    self.calc_result = "0".into();
                } else if let Some(val) = crate::calc::evaluate_calc(&self.calc_expr) {
                    self.calc_result = val;
                }
            }
            "=" => {
                if let Some(val) = crate::calc::evaluate_calc(&self.calc_expr) {
                    self.calc_result = val.clone();
                    self.calc_expr = val;
                } else {
                    self.calc_result = "Error".into();
                }
            }
            other => {
                if self.calc_expr.len() < 24 {
                    self.calc_expr.push_str(other);
                    if let Some(val) = crate::calc::evaluate_calc(&self.calc_expr) {
                        self.calc_result = val;
                    }
                }
            }
        }
    }

    pub fn handle_key(
        &mut self,
        key: keyboard::Key<&str>,
        modifiers: keyboard::Modifiers,
        text: Option<&str>,
        data: PocketData<'_>,
    ) -> PocketAction {
        // 3D pose inspection hotkeys (matching App Launcher!)
        if modifiers.alt() {
            match key {
                keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                    self.target_pose.yaw = (self.target_pose.yaw - 10.0).clamp(-42.0, 42.0);
                    return PocketAction::None;
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                    self.target_pose.yaw = (self.target_pose.yaw + 10.0).clamp(-42.0, 42.0);
                    return PocketAction::None;
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                    self.target_pose.pitch = (self.target_pose.pitch - 6.0).clamp(0.0, 32.0);
                    return PocketAction::None;
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                    self.target_pose.pitch = (self.target_pose.pitch + 6.0).clamp(0.0, 32.0);
                    return PocketAction::None;
                }
                keyboard::Key::Character("0") => {
                    self.target_pose = self.persist.pose_preset.pose();
                    return PocketAction::None;
                }
                _ => {}
            }
        }

        // Ctrl+L = Physical Power button (lock/wake virtual phone!)
        if modifiers.control() && matches!(key, keyboard::Key::Character("l" | "L")) {
            self.screen = if self.screen == PocketScreen::Locked {
                PocketScreen::Home
            } else {
                self.shade_open = false;
                self.snake.playing = false;
                PocketScreen::Locked
            };
            self.redraw(data);
            return PocketAction::None;
        }

        if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
            if self.go_back() {
                self.redraw(data);
                return PocketAction::None;
            }
            return PocketAction::ClosePhone;
        }

        // App-specific keyboard controls
        match self.screen {
            PocketScreen::Locked => {
                if matches!(
                    key,
                    keyboard::Key::Named(keyboard::key::Named::Enter | keyboard::key::Named::Space)
                ) {
                    self.screen = PocketScreen::Home;
                    self.redraw(data);
                }
            }
            PocketScreen::App(PocketApp::Snake) => {
                let dir = match key {
                    keyboard::Key::Named(keyboard::key::Named::ArrowUp)
                    | keyboard::Key::Character("w" | "W") => Some(SnakeDir::Up),
                    keyboard::Key::Named(keyboard::key::Named::ArrowDown)
                    | keyboard::Key::Character("s" | "S") => Some(SnakeDir::Down),
                    keyboard::Key::Named(keyboard::key::Named::ArrowLeft)
                    | keyboard::Key::Character("a" | "A") => Some(SnakeDir::Left),
                    keyboard::Key::Named(keyboard::key::Named::ArrowRight)
                    | keyboard::Key::Character("d" | "D") => Some(SnakeDir::Right),
                    keyboard::Key::Named(keyboard::key::Named::Enter | keyboard::key::Named::Space) => {
                        if !self.snake.playing {
                            self.snake.reset(true);
                            self.redraw(data);
                        }
                        None
                    }
                    _ => None,
                };
                if let Some(d) = dir {
                    if !self.snake.playing && !self.snake.game_over {
                        self.snake.playing = true;
                    }
                    self.snake.set_dir(d);
                    self.redraw(data);
                }
            }
            PocketScreen::App(PocketApp::Chat) if self.active_chat.is_some() => match key {
                keyboard::Key::Named(keyboard::key::Named::Enter) => {
                    let _ = self.apply_hit(PocketHit::ChatSend);
                    self.redraw(data);
                }
                keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                    self.chat_input.pop();
                    self.redraw(data);
                }
                _ => {
                    if !modifiers.control()
                        && !modifiers.alt()
                        && !modifiers.logo()
                        && let Some(t) = text
                    {
                        let added: String = t.chars().filter(|c| !c.is_control()).collect();
                        if !added.is_empty() && self.chat_input.chars().count() < 64 {
                            self.chat_input.push_str(&added);
                            self.redraw(data);
                        }
                    }
                }
            },
            PocketScreen::App(PocketApp::Notes) => match key {
                keyboard::Key::Named(keyboard::key::Named::Enter) => {
                    let _ = self.apply_hit(PocketHit::NotesAdd);
                    self.redraw(data);
                }
                keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                    self.note_input.pop();
                    self.redraw(data);
                }
                _ => {
                    if !modifiers.control()
                        && !modifiers.alt()
                        && !modifiers.logo()
                        && let Some(t) = text
                    {
                        let added: String = t.chars().filter(|c| !c.is_control()).collect();
                        if !added.is_empty() && self.note_input.chars().count() < 60 {
                            self.note_input.push_str(&added);
                            self.redraw(data);
                        }
                    }
                }
            },
            PocketScreen::App(PocketApp::Dialer) => match key {
                keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                    self.dial_input.pop();
                    self.redraw(data);
                }
                keyboard::Key::Named(keyboard::key::Named::Enter) => {
                    let num = self.dial_input.trim().to_string();
                    self.trigger_dial(&num);
                    self.redraw(data);
                }
                _ => {
                    if let Some(t) = text {
                        for ch in t.chars() {
                            if (ch.is_ascii_digit() || ch == '*' || ch == '#')
                                && self.dial_input.len() < 16
                            {
                                self.dial_input.push(ch);
                            }
                        }
                        self.redraw(data);
                    }
                }
            },
            PocketScreen::App(PocketApp::Calculator) => match key {
                keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                    self.apply_calc_key("⌫");
                    self.redraw(data);
                }
                keyboard::Key::Named(keyboard::key::Named::Enter) => {
                    self.apply_calc_key("=");
                    self.redraw(data);
                }
                _ => {
                    if let Some(t) = text {
                        for ch in t.chars() {
                            let mapped = match ch {
                                '0' => Some("0"),
                                '1' => Some("1"),
                                '2' => Some("2"),
                                '3' => Some("3"),
                                '4' => Some("4"),
                                '5' => Some("5"),
                                '6' => Some("6"),
                                '7' => Some("7"),
                                '8' => Some("8"),
                                '9' => Some("9"),
                                '.' => Some("."),
                                '+' => Some("+"),
                                '-' => Some("-"),
                                '*' => Some("*"),
                                '/' => Some("/"),
                                '=' => Some("="),
                                'c' | 'C' => Some("C"),
                                _ => None,
                            };
                            if let Some(k) = mapped {
                                self.apply_calc_key(k);
                            }
                        }
                        self.redraw(data);
                    }
                }
            },
            _ => {}
        }
        PocketAction::None
    }

    pub fn redraw(&mut self, data: PocketData<'_>) {
        let pixels = render_pocket_screen(self, data);
        self.frame_pixels = Arc::new(pixels);
        self.tex_gen = self.tex_gen.wrapping_add(1);
    }

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        cache: &'a canvas::Cache,
    ) -> Element<'a, PhoneUiEvent> {
        let moving = self.is_transitioning();
        let chassis = canvas::Canvas::new(PhoneChassisCanvas {
            orientation: PhoneOrientation::Portrait,
            pose: self.render_pose,
            x_shift: 0.0,
            y_lift: self.y_lift,
            peek_fraction: 0.94,
            center_vertical: false,
            moving,
            palette,
            cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let screen = shader(PhoneScreenShader {
            orientation: PhoneOrientation::Portrait,
            pose: self.render_pose,
            x_shift: 0.0,
            y_lift: self.y_lift,
            peek_fraction: 0.94,
            center_vertical: false,
            tex_gen: self.tex_gen,
            pixels: Arc::clone(&self.frame_pixels),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        stack![chassis, screen]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

pub fn quick_replies_for(thread_idx: usize) -> &'static [&'static str] {
    match thread_idx {
        0 => &["Halo Ibuki!", "Udah gacha dong!", "Lagi ngoding Rust"],
        1 => &["Gas dengerin lagu!", "Harman EQ mantap", "Makasih Miku~"],
        2 => &["58 MB PSS doang!", "144Hz mulus parah", "Pake Rust + Iced!"],
        3 => &["Oke mas ditunggu!", "Taruh depan pintu ya", "Mantap cepet banget"],
        _ => &["Setuju banget!", "Pro-Q 3 auto halus", "FLAC 24-bit ftw"],
    }
}

fn generate_npc_reply(contact_id: &str, msg: &str, rng: &mut u64) -> String {
    let low = msg.to_ascii_lowercase();
    if low.contains("gacha") || low.contains("ssr") {
        return "Wih semoga hoki dapet 5★ SSR tanpa kena pity ya!! ✨".into();
    }
    if low.contains("halo") || low.contains("hai") || low.contains("pagi") {
        return match contact_id {
            "ibuki" => "Halooo sensei! Semangat terus ya hari ini~".into(),
            "miku" => "Halo!! Mau putar playlist favorit sekarang?".into(),
            _ => "Halo bro! Apa kabar desktop Niri hari ini?".into(),
        };
    }
    let pool: &[&str] = match contact_id {
        "ibuki" => &[
            "Wah keren banget sensei! Jangan lupa istirahat juga ya~",
            "Hehe HP virtualnya makin mirip HP beneran nih!",
            "Nanti ajarin Ibuki bikin theme Matugen juga dong!",
        ],
        "miku" => &[
            "Noted! 48kHz 32f PipeWire siap nemenin ngoding!",
            "Preset EasyEffects udah aktif, bass-nya empuk banget~",
            "Ayo lanjut dengerin musik bareng Miku!",
        ],
        "niri" => &[
            "Rico: njir smooth banget 144Hz beneran kayak flagship!",
            "Dika: drop dotfiles-nya dong bang Luxion!",
            "Rico: btw coba cek kode *#1337# di Telepon wak haha",
        ],
        "kurir" => &[
            "Siap kak, estimasi 5 menit lagi sampai depan pagar!",
            "Oke kak, paket aman dilapisi bubble wrap tebal 10 lapis!",
        ],
        _ => &[
            "Bener banget, staging-nya langsung lega setelah di-EQ!",
            "Auto-EQ pas colok IEM itu fitur wajib audiophile sih.",
        ],
    };
    pool[(lcg_next(rng) as usize) % pool.len()].to_string()
}

pub fn now_hm() -> String {
    let (hm, _) = crate::config::local_clock_formatted(true, false);
    hm
}

fn lcg_next(state: &mut u64) -> u64 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*state >> 32) ^ *state
}

fn persist_path() -> PathBuf {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        });
    data.join("wibu-shell/pocket-phone.json")
}

fn load_persist() -> PocketPersist {
    let p = persist_path();
    if let Ok(raw) = std::fs::read_to_string(p)
        && let Ok(mut st) = serde_json::from_str::<PocketPersist>(&raw)
    {
        if st.chats.is_empty() {
            st.chats = default_chat_threads();
        }
        return st;
    }
    PocketPersist::default()
}

fn save_persist(p: &PocketPersist) {
    #[cfg(test)]
    {
        let _ = p;
    }
    #[cfg(not(test))]
    {
        let path = persist_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(p) {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_opens_apps_tracks_recents_and_goes_back() {
        let mut st = PocketPhoneState::new(false);
        assert_eq!(st.persist.pose_preset, PhonePosePreset::RightTilt);
        assert_eq!(st.persist.position, PhonePosition::Left);
        assert!((st.base_pose.yaw - POCKET_DEFAULT_YAW).abs() < 0.01);

        st.open_app(PocketApp::Settings);
        assert_eq!(st.screen, PocketScreen::App(PocketApp::Settings));
        assert_eq!(st.open_apps[0], PocketApp::Settings);

        st.settings_page = SettingsPage::Display;
        assert!(st.go_back());
        assert_eq!(st.settings_page, SettingsPage::Main);
        assert!(st.go_back());
        assert_eq!(st.screen, PocketScreen::Home);
        assert!(!st.go_back());
    }

    #[test]
    fn chat_reply_gacha_pity_and_ussd_codes() {
        let mut st = PocketPhoneState::new(false);
        st.active_chat = Some(0);
        let before = st.persist.chats[0].messages.len();
        st.send_chat_message("Halo Ibuki!".into());
        assert_eq!(st.persist.chats[0].messages.len(), before + 1);
        assert!(st.pending_reply.is_some());

        // USSD *#06# and *#1337#
        st.trigger_dial("*#06#");
        assert!(st.ussd_modal.is_some());
        st.trigger_dial("*#1337#");
        assert!(st.persist.dev_mode);

        // Gacha pity guarantees 5★ SSR at pull 80
        st.persist.wibugems = 1600;
        st.persist.gacha_pity = 79;
        st.do_gacha_pulls(1);
        assert_eq!(st.gacha_last.len(), 1);
        assert_eq!(st.gacha_last[0].stars, 5);
        assert_eq!(st.persist.gacha_pity, 0);
    }

    #[test]
    fn snake_movement_food_and_gameover() {
        let mut g = SnakeGame::new();
        g.playing = true;
        g.food = (7, 8);
        let mut rng = 42u64;
        assert!(g.step(&mut rng));
        assert_eq!(g.score, 10);
        assert_eq!(g.body.len(), 4);

        // Drive into top wall -> game over
        g.set_dir(SnakeDir::Up);
        for _ in 0..20 {
            if g.game_over {
                break;
            }
            g.step(&mut rng);
        }
        assert!(g.game_over);
        assert!(!g.playing);
    }

    #[test]
    fn settings_persistence_json_roundtrip() {
        let p = PocketPersist {
            carrier: "SekaiNet 6G".into(),
            dev_mode: true,
            snake_high_score: 180,
            ..Default::default()
        };
        let raw = serde_json::to_string(&p).expect("serialize");
        let back: PocketPersist = serde_json::from_str(&raw).expect("deserialize");
        assert_eq!(back.carrier, "SekaiNet 6G");
        assert!(back.dev_mode);
        assert_eq!(back.snake_high_score, 180);
    }
}
