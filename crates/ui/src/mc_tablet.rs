use crate::phone_math::{TAB_H, TAB_W};
use crate::ptero::{
    Backup, FileEntry, Job, JobResult, McTelemetry, PteroConfig, Refresh, Resources, Schedule,
    ServerInfo, Startup, StreamEvent, fmt_bytes, fmt_iso, fmt_uptime, load_config,
};
use crate::sekai::{SekaiPalette, sekai_diamond, sekai_glossy_tile, sekai_slanted_gauge};
use crate::theme::hex_color;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::operation::snap_to;
use iced::widget::scrollable::RelativeOffset;
use iced::widget::{
    Id as WidgetId, Space, button, column, container, float, mouse_area, row, scrollable, stack,
    text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Gradient, Length, Point, Radians, Rectangle,
    Shadow, Size, Task, Vector,
};
use std::collections::VecDeque;
use std::time::Instant;
use wibu_proto::ThemePalette;

/// Full monitor height (`1080`) so the tablet slides cleanly up from below the bottom edge
/// and drops straight back beneath it with zero mid-air clipping.
pub const MC_LAYER_SZ: (u32, u32) = (1460, 1080);
/// Center vertically in the usable workspace below the 56px Top Bar: (56 + 1080)/2 - 1080/2 = +28.
const BASE_Y_OFF: f32 = 28.0;
const TAB_LEFT: f32 = (MC_LAYER_SZ.0 as f32 - TAB_W) * 0.5;
const TAB_REST_TOP: f32 = (MC_LAYER_SZ.1 as f32 - TAB_H) * 0.5 + BASE_Y_OFF;

const SLIDE_OFF_Y: f32 = 880.0;
const OPEN_SECS: f32 = 0.44;
const CLOSE_SECS: f32 = 0.30;
const TAB_ANIM_SECS: f32 = 0.18;
const MAX_CONSOLE_LINES: usize = 350;
const MAX_HIST: usize = 60;
const CONSOLE_SCROLL_ID: &str = "mc_console_scroll";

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

const MONO_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("FantasqueSansM Nerd Font Mono"),
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

/// Theme tokens derived strictly from the live Wibu-Shell `ThemePalette` via `SekaiPalette`.
#[derive(Clone, Copy)]
struct McTheme {
    sekai: SekaiPalette,
    rim: Color,
    shadow: Color,
    deep: Color,
    surface: Color,
    surface_tile: Color,
    surface_hover: Color,
    divider: Color,
    primary: Color,
    on_accent: Color,
    accent_hi: Color,
    ring: Color,
    ink: Color,
    ink_sub: Color,
    term_bg: Color,
    term_fg: Color,
    ok: Color,
    warn: Color,
    danger: Color,
    info: Color,
}

impl McTheme {
    fn from_palette(p: &ThemePalette) -> Self {
        let s = SekaiPalette::from_theme(p);
        let bg = hex_color(&p.bg);
        let deep = hex_color(&p.deep);
        Self {
            sekai: s,
            rim: s.line,
            shadow: s.line_shadow,
            deep: if p.theme_mode == "light" {
                s.surface_hover
            } else {
                s.chip_fill
            },
            surface: s.surface,
            surface_tile: s.surface_tile,
            surface_hover: s.surface_hover,
            divider: s.surface_divider,
            primary: s.accent_cyan,
            on_accent: s.on_accent,
            accent_hi: s.accent_mint,
            ring: s.ring_white,
            ink: s.ink,
            ink_sub: s.ink_sub,
            term_bg: if p.theme_mode == "light" {
                s.chip_fill
            } else {
                mix(bg, deep, 0.34)
            },
            term_fg: if p.theme_mode == "light" {
                s.ring_white
            } else {
                s.ink
            },
            ok: s.green,
            warn: s.yellow,
            danger: s.coral,
            info: s.accent_alt,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McTab {
    Console,
    Stats,
    Files,
    Backups,
    Control,
    Setup,
}

impl McTab {
    pub const ALL: [McTab; 6] = [
        McTab::Console,
        McTab::Stats,
        McTab::Files,
        McTab::Backups,
        McTab::Control,
        McTab::Setup,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            McTab::Console => "Console",
            McTab::Stats => "Stats",
            McTab::Files => "Files",
            McTab::Backups => "Backups",
            McTab::Control => "Control",
            McTab::Setup => "Setup",
        }
    }
}

#[derive(Debug, Clone)]
pub enum McMsg {
    SetTab(McTab),
    ToggleHud,
    Toggle3d,
    Close,
    CopyAddress,
    Power(&'static str),
    QuickCmd(&'static str),
    DayClear,
    CmdInputChanged(String),
    CmdSubmit,
    PasteClipboard,
    PasteText(String),
    ToggleAutoScroll,
    ClearConsole,
    BackupNameChanged(String),
    BackupCreate,
    BackupRefresh,
    BackupLock(String),
    BackupRestore(String),
    BackupDelete(String),
    BackupDownload(String),
    FileOpenDir(String),
    FileUpDir,
    FileRead(String),
    FileCopyPath,
    ScheduleRefresh,
    ScheduleRun(u64),
    StartupRefresh,
    SetupUrlChanged(String),
    SetupKeyChanged(String),
    SetupServerChanged(String),
    SetupSave,
    SelectServer(String, String),
    ServersRefresh,
    TiltMove(Point),
    TiltExit,
    Noop,
}

pub enum McOutcome {
    None,
    RunJob(Job),
    RunJobs(Vec<Job>),
    ScrollConsoleBottom,
}

pub struct McTabletState {
    pub cfg: PteroConfig,
    pub server: ServerInfo,
    pub servers: Vec<ServerInfo>,
    pub res: Resources,
    pub telemetry: McTelemetry,
    pub ws_connected: bool,
    pub ws_error: Option<String>,
    pub tab: McTab,
    pub game_hud: bool,
    pub tilt_3d: bool,
    pub auto_scroll: bool,
    pub console: VecDeque<String>,
    pub cmd_input: String,
    pub cpu_hist: VecDeque<f32>,
    pub ram_hist: VecDeque<f32>,
    pub backups: Vec<Backup>,
    pub backup_name: String,
    pub backups_loading: bool,
    pub cur_dir: String,
    pub files: Vec<FileEntry>,
    pub files_loading: bool,
    pub open_file_path: String,
    pub open_file_content: String,
    pub open_file_binary: bool,
    pub schedules: Vec<Schedule>,
    pub startup: Startup,
    pub setup_url: String,
    pub setup_key: String,
    pub setup_server: String,
    pub busy: bool,
    pub toast: Option<(String, bool, Instant)>,
    pub confirm_kill: Option<Instant>,
    pub confirm_restore: Option<(String, Instant)>,
    pub confirm_delete: Option<(String, Instant)>,
    // Smooth parallax & 3D side-wall peek (UI stays 100% live native widgets — never morphs!)
    pub side_x: f32,
    pub target_side_x: f32,
    pub side_y: f32,
    pub target_side_y: f32,
    pub x_shift: f32,
    pub target_x_shift: f32,
    pub y_lift: f32,
    pub tilt_y: f32,
    pub target_tilt_y: f32,
    open_pending: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    tab_started: Option<Instant>,
    tab_offset_y: f32,
    sheen_pos: f32,
    last_tick: Instant,
    flat_mode: bool,
}

impl McTabletState {
    pub fn new(flat_mode: bool) -> Self {
        let cfg = load_config();
        let setup_url = if cfg.url.is_empty() {
            "https://panel.alstore.space".into()
        } else {
            cfg.url.clone()
        };
        let setup_server = cfg.server_id.clone();
        let tab = if cfg.configured() {
            McTab::Console
        } else {
            McTab::Setup
        };
        let mut s = Self {
            cfg,
            server: ServerInfo::default(),
            servers: Vec::new(),
            res: Resources::default(),
            telemetry: McTelemetry::default(),
            ws_connected: false,
            ws_error: None,
            tab,
            game_hud: true,
            tilt_3d: !flat_mode,
            auto_scroll: true,
            console: VecDeque::with_capacity(MAX_CONSOLE_LINES),
            cmd_input: String::new(),
            cpu_hist: VecDeque::with_capacity(MAX_HIST),
            ram_hist: VecDeque::with_capacity(MAX_HIST),
            backups: Vec::new(),
            backup_name: String::new(),
            backups_loading: false,
            cur_dir: "/".into(),
            files: Vec::new(),
            files_loading: false,
            open_file_path: String::new(),
            open_file_content: String::new(),
            open_file_binary: false,
            schedules: Vec::new(),
            startup: Startup::default(),
            setup_url,
            setup_key: String::new(),
            setup_server,
            busy: false,
            toast: None,
            confirm_kill: None,
            confirm_restore: None,
            confirm_delete: None,
            side_x: 0.0,
            target_side_x: 0.0,
            side_y: 0.0,
            target_side_y: 0.0,
            x_shift: 0.0,
            target_x_shift: 0.0,
            y_lift: 0.0,
            tilt_y: 0.0,
            target_tilt_y: 0.0,
            open_pending: false,
            open_started: None,
            close_started: None,
            tab_started: None,
            tab_offset_y: 0.0,
            sheen_pos: -1.0,
            last_tick: Instant::now(),
            flat_mode,
        };
        s.console
            .push_back("[MC Tablet] Waiting for Wings WebSocket connection...".into());
        s
    }

    pub fn initial_jobs(&self) -> Vec<Job> {
        if !self.cfg.configured() {
            return Vec::new();
        }
        vec![Job::Status, Job::Servers]
    }

    pub fn start_open_animation(&mut self, _palette: &ThemePalette, surface_ready: bool) {
        self.cfg = load_config();
        if !self.cfg.configured() {
            self.tab = McTab::Setup;
        }
        self.confirm_kill = None;
        self.confirm_restore = None;
        self.confirm_delete = None;
        self.close_started = None;
        self.side_x = 0.0;
        self.target_side_x = 0.0;
        self.side_y = 0.0;
        self.target_side_y = 0.0;
        self.x_shift = 0.0;
        self.target_x_shift = 0.0;
        self.tilt_y = 0.0;
        self.target_tilt_y = 0.0;
        self.tab_started = None;
        self.tab_offset_y = 0.0;
        self.sheen_pos = -0.25;
        self.last_tick = Instant::now();
        if self.flat_mode {
            self.y_lift = 0.0;
            self.open_pending = false;
            self.open_started = None;
        } else {
            self.y_lift = SLIDE_OFF_Y;
            // Always wait for the first AnimTick after Layer::Overlay remap so zero time is lost
            // before the compositor finishes mapping the surface (eliminates instant pop-in!).
            self.open_pending = true;
            self.open_started = None;
        }
        let _ = surface_ready;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.open_pending {
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
    }

    pub fn start_close_animation(&mut self, _palette: &ThemePalette) {
        if self.close_started.is_some() {
            return;
        }
        self.open_pending = false;
        self.open_started = None;
        self.target_side_x = 0.0;
        self.target_side_y = 0.0;
        self.target_x_shift = 0.0;
        self.target_tilt_y = 0.0;
        self.close_started = Some(Instant::now());
        self.tab_started = None;
        self.tab_offset_y = 0.0;
        self.sheen_pos = -0.25;
        self.last_tick = Instant::now();
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn is_direct(&self) -> bool {
        false
    }

    pub fn is_flat_ready(&self) -> bool {
        self.open_pending.eq(&false) && self.open_started.is_none() && self.close_started.is_none()
    }

    pub fn has_active_animation(&self) -> bool {
        if self.open_pending
            || self.open_started.is_some()
            || self.close_started.is_some()
            || self.tab_started.is_some()
        {
            return true;
        }
        (self.target_side_x - self.side_x).abs() > 0.08
            || (self.target_side_y - self.side_y).abs() > 0.08
            || (self.target_x_shift - self.x_shift).abs() > 0.1
            || (self.target_tilt_y - self.tilt_y).abs() > 0.1
    }

    pub fn has_pending_timers(&self) -> bool {
        self.toast.is_some()
            || self.confirm_kill.is_some()
            || self.confirm_restore.is_some()
            || self.confirm_delete.is_some()
    }

    pub fn expire_timers(&mut self) {
        if let Some((_, _, t0)) = &self.toast
            && t0.elapsed().as_secs_f32() > 3.6
        {
            self.toast = None;
        }
        if let Some(t0) = self.confirm_kill
            && t0.elapsed().as_secs_f32() > 4.0
        {
            self.confirm_kill = None;
        }
        if let Some((_, t0)) = &self.confirm_restore
            && t0.elapsed().as_secs_f32() > 5.0
        {
            self.confirm_restore = None;
        }
        if let Some((_, t0)) = &self.confirm_delete
            && t0.elapsed().as_secs_f32() > 5.0
        {
            self.confirm_delete = None;
        }
    }

    /// Returns `(changed_chassis, finished_close)`.
    pub fn step_animations(&mut self, now: Instant, _palette: &ThemePalette) -> (bool, bool) {
        if self.open_pending {
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
            self.y_lift = SLIDE_OFF_Y;
            return (true, false);
        }
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_tick = now;
        self.expire_timers();

        // Smooth bottom-edge spring entrance + sleek 3D metallic edge sweep!
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            // Damped ease-out back (plush subtle settle, never jerky)
            let k = 1.0 + 1.55 * inv.powi(3) + 0.55 * inv.powi(2);
            self.y_lift = (1.0 - k) * SLIDE_OFF_Y;
            let spin = ((1.0 - t) * std::f32::consts::PI).sin();
            self.side_x = -spin * 18.0;
            self.side_y = (1.0 - t).powi(2) * 16.0;
            self.sheen_pos = -0.2 + t * 1.4;
            if t >= 1.0 {
                self.open_started = None;
                self.y_lift = 0.0;
                self.side_x = 0.0;
                self.side_y = 0.0;
                self.sheen_pos = -1.0;
            }
            return (true, false);
        }

        // Smooth bottom-edge exit + reverse 3D metallic edge sweep!
        if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.35 + 0.65 * t);
            self.y_lift = k * (SLIDE_OFF_Y + 40.0);
            let spin = (t * std::f32::consts::PI).sin();
            self.side_x = spin * 18.0;
            self.side_y = -k * 12.0;
            if t >= 1.0 {
                self.close_started = None;
                self.y_lift = SLIDE_OFF_Y;
                self.side_x = 0.0;
                self.side_y = 0.0;
                return (true, true);
            }
            return (true, false);
        }

        // Snappy tab body lift transition + subtle bezel sheen sweep
        let mut tab_changed = false;
        if let Some(t0) = self.tab_started {
            let t =
                (now.saturating_duration_since(t0).as_secs_f32() / TAB_ANIM_SECS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            let next_y = (1.0 - ease) * 14.0;
            if (next_y - self.tab_offset_y).abs() > 0.05 {
                tab_changed = true;
            }
            self.tab_offset_y = next_y;
            self.sheen_pos = -0.2 + t * 1.4;
            if t >= 1.0 {
                self.tab_started = None;
                self.tab_offset_y = 0.0;
                self.sheen_pos = -1.0;
                tab_changed = true;
            }
        }

        // Smooth 3D side-wall parallax easing (UI itself never warps or swaps!)
        let lerp_k = 1.0 - (-dt * 12.0).exp();
        let before = (self.side_x, self.side_y, self.x_shift, self.tilt_y);
        self.side_x += (self.target_side_x - self.side_x) * lerp_k;
        self.side_y += (self.target_side_y - self.side_y) * lerp_k;
        self.x_shift += (self.target_x_shift - self.x_shift) * lerp_k;
        self.tilt_y += (self.target_tilt_y - self.tilt_y) * lerp_k;

        if (self.target_side_x - self.side_x).abs() <= 0.08 {
            self.side_x = self.target_side_x;
        }
        if (self.target_side_y - self.side_y).abs() <= 0.08 {
            self.side_y = self.target_side_y;
        }
        if (self.target_x_shift - self.x_shift).abs() <= 0.1 {
            self.x_shift = self.target_x_shift;
        }
        if (self.target_tilt_y - self.tilt_y).abs() <= 0.1 {
            self.tilt_y = self.target_tilt_y;
        }

        let after = (self.side_x, self.side_y, self.x_shift, self.tilt_y);
        let changed = tab_changed
            || (after.0 - before.0).abs() > 0.01
            || (after.1 - before.1).abs() > 0.01
            || (after.2 - before.2).abs() > 0.01
            || (after.3 - before.3).abs() > 0.01;
        (changed, false)
    }

    pub fn handle_cursor_moved(&mut self, pt: Point, _bounds: Rectangle, _palette: &ThemePalette) {
        if !self.tilt_3d
            || self.flat_mode
            || self.open_started.is_some()
            || self.close_started.is_some()
        {
            return;
        }
        // Subtle 3D metallic side-wall & shadow peek while keeping the interactive tablet face
        // 100% stationary — zero hitbox drift, zero hover oscillation/jitter on tabs or edge buttons!
        let cx = TAB_LEFT + TAB_W * 0.5;
        let cy = TAB_REST_TOP + TAB_H * 0.5;
        let nx = ((pt.x - cx) / (TAB_W * 0.5)).clamp(-1.0, 1.0);
        let ny = ((pt.y - cy) / (TAB_H * 0.5)).clamp(-1.0, 1.0);
        let dz = |v: f32| -> f32 {
            let a = v.abs();
            if a <= 0.42 {
                0.0
            } else {
                ((a - 0.42) / 0.58).clamp(0.0, 1.0) * v.signum()
            }
        };
        let next_sx = -dz(nx) * 6.5;
        let next_sy = -dz(ny) * 4.5;
        if (next_sx - self.target_side_x).abs() > 0.35 {
            self.target_side_x = next_sx;
        }
        if (next_sy - self.target_side_y).abs() > 0.35 {
            self.target_side_y = next_sy;
        }
        self.target_x_shift = 0.0;
        self.target_tilt_y = 0.0;
    }

    pub fn handle_cursor_exit(&mut self) {
        self.target_side_x = 0.0;
        self.target_side_y = 0.0;
        self.target_x_shift = 0.0;
        self.target_tilt_y = 0.0;
    }

    pub fn nudge_pose(&mut self, dyaw: f32, dpitch: f32, _palette: &ThemePalette) {
        self.target_side_x = (self.target_side_x - dyaw * 1.4).clamp(-18.0, 18.0);
        self.target_side_y = (self.target_side_y - dpitch * 1.4).clamp(-12.0, 12.0);
        self.target_x_shift = 0.0;
        self.target_tilt_y = 0.0;
    }

    pub fn reset_pose(&mut self) {
        self.target_side_x = 0.0;
        self.target_side_y = 0.0;
        self.target_x_shift = 0.0;
        self.target_tilt_y = 0.0;
    }

    fn set_toast(&mut self, msg: impl Into<String>, is_err: bool) {
        self.toast = Some((msg.into(), is_err, Instant::now()));
    }

    pub fn apply_stream(&mut self, ev: StreamEvent, _palette: &ThemePalette) -> bool {
        let mut need_scroll = false;
        match ev {
            StreamEvent::Connected => {
                self.ws_connected = true;
                self.ws_error = None;
            }
            StreamEvent::Console(lines) => {
                if !lines.is_empty() {
                    for line in lines {
                        self.telemetry.ingest(&line);
                        if self.console.len() >= MAX_CONSOLE_LINES {
                            self.console.pop_front();
                        }
                        self.console.push_back(line);
                    }
                    need_scroll = self.auto_scroll && self.tab == McTab::Console;
                }
            }
            StreamEvent::Status(st) => {
                if !st.is_empty() {
                    self.res.state = st;
                }
            }
            StreamEvent::Stats(r) => {
                let prev_state = self.res.state.clone();
                self.res = r;
                if self.res.state.is_empty() {
                    self.res.state = prev_state;
                }
                if self.cpu_hist.len() >= MAX_HIST {
                    self.cpu_hist.pop_front();
                }
                let cpu_max = (self.server.cpu_limit as f32).max(100.0);
                self.cpu_hist
                    .push_back((self.res.cpu / cpu_max).clamp(0.0, 1.0));
                if self.ram_hist.len() >= MAX_HIST {
                    self.ram_hist.pop_front();
                }
                let ram_max = self.effective_mem_limit().max(1) as f32;
                self.ram_hist
                    .push_back((self.res.memory_bytes as f32 / ram_max).clamp(0.0, 1.0));
            }
            StreamEvent::Error(e) => {
                self.ws_connected = false;
                self.ws_error = Some(e);
            }
        }
        need_scroll
    }

    pub fn apply_job_result(&mut self, res: JobResult, _palette: &ThemePalette) -> Vec<Job> {
        self.busy = false;
        let mut follow_up = Vec::new();
        match res {
            JobResult::Status(Ok((info, r))) => {
                self.server = info;
                if self.res.state.is_empty() || !self.ws_connected {
                    self.res = r;
                }
            }
            JobResult::Status(Err(e)) => self.set_toast(e, true),
            JobResult::Servers(Ok(list)) => self.servers = list,
            JobResult::Servers(Err(e)) => self.set_toast(e, true),
            JobResult::Backups(Ok(list)) => {
                self.backups = list;
                self.backups_loading = false;
            }
            JobResult::Backups(Err(e)) => {
                self.backups_loading = false;
                self.set_toast(e, true);
            }
            JobResult::Files(dir, Ok(list)) => {
                self.cur_dir = dir;
                self.files = list;
                self.files_loading = false;
            }
            JobResult::Files(_, Err(e)) => {
                self.files_loading = false;
                self.set_toast(e, true);
            }
            JobResult::FileRead(path, Ok((content, is_bin))) => {
                self.open_file_path = path;
                self.open_file_content = content;
                self.open_file_binary = is_bin;
            }
            JobResult::FileRead(_, Err(e)) => self.set_toast(e, true),
            JobResult::Schedules(Ok(list)) => self.schedules = list,
            JobResult::Schedules(Err(e)) => self.set_toast(e, true),
            JobResult::Startup(Ok(st)) => self.startup = st,
            JobResult::Startup(Err(e)) => self.set_toast(e, true),
            JobResult::Config(Ok((cfg, list))) => {
                self.cfg = cfg;
                self.setup_url = self.cfg.url.clone();
                self.setup_server = self.cfg.server_id.clone();
                self.setup_key.clear();
                if !list.is_empty() {
                    self.servers = list;
                }
                self.set_toast("Configuration saved & connected", false);
                self.tab = McTab::Console;
                self.console.clear();
                self.console
                    .push_back("[MC Tablet] Reconnecting to the new server...".into());
                follow_up.push(Job::Status);
                follow_up.push(Job::Servers);
            }
            JobResult::Config(Err(e)) => self.set_toast(e, true),
            JobResult::Done(Ok(msg), refresh) => {
                self.set_toast(msg, false);
                match refresh {
                    Refresh::Backups => follow_up.push(Job::Backups),
                    Refresh::Status => follow_up.push(Job::Status),
                    Refresh::Schedules => follow_up.push(Job::Schedules),
                    Refresh::None => {}
                }
            }
            JobResult::Done(Err(e), _) => self.set_toast(e, true),
        }
        follow_up
    }

    pub fn handle_msg(&mut self, msg: McMsg, palette: &ThemePalette) -> McOutcome {
        match msg {
            McMsg::SetTab(tab) => {
                if self.tab != tab && !self.flat_mode {
                    self.tab_started = Some(Instant::now());
                    self.tab_offset_y = 14.0;
                }
                self.tab = tab;
                match tab {
                    McTab::Backups => {
                        self.backups_loading = true;
                        McOutcome::RunJob(Job::Backups)
                    }
                    McTab::Files => {
                        self.files_loading = true;
                        McOutcome::RunJob(Job::Files(self.cur_dir.clone()))
                    }
                    McTab::Control => McOutcome::RunJobs(vec![Job::Schedules, Job::Startup]),
                    McTab::Setup => McOutcome::RunJob(Job::Servers),
                    McTab::Console if self.auto_scroll => McOutcome::ScrollConsoleBottom,
                    _ => McOutcome::None,
                }
            }
            McMsg::ToggleHud => {
                self.game_hud = !self.game_hud;
                McOutcome::None
            }
            McMsg::Toggle3d => {
                self.tilt_3d = !self.tilt_3d;
                if !self.tilt_3d {
                    self.reset_pose();
                }
                McOutcome::None
            }
            McMsg::Close => {
                self.start_close_animation(palette);
                McOutcome::None
            }
            McMsg::CopyAddress => {
                let addr = self.display_address();
                if !addr.is_empty() && addr != "-" {
                    let _ = std::process::Command::new("wl-copy").arg(&addr).spawn();
                    self.set_toast(format!("Copied: {addr}"), false);
                }
                McOutcome::None
            }
            McMsg::Power(sig) => {
                if sig == "kill" {
                    if let Some(t0) = self.confirm_kill
                        && t0.elapsed().as_secs_f32() < 4.0
                    {
                        self.confirm_kill = None;
                        self.busy = true;
                        return McOutcome::RunJob(Job::Power("kill"));
                    }
                    self.confirm_kill = Some(Instant::now());
                    self.set_toast("Click Kill once more to force stop", true);
                    return McOutcome::None;
                }
                self.confirm_kill = None;
                self.busy = true;
                McOutcome::RunJob(Job::Power(sig))
            }
            McMsg::QuickCmd(cmd) => {
                if self.console.len() >= MAX_CONSOLE_LINES {
                    self.console.pop_front();
                }
                self.console.push_back(format!("> {cmd}"));
                McOutcome::RunJob(Job::Command(cmd.to_string()))
            }
            McMsg::DayClear => {
                for cmd in ["time set day", "weather clear"] {
                    if self.console.len() >= MAX_CONSOLE_LINES {
                        self.console.pop_front();
                    }
                    self.console.push_back(format!("> {cmd}"));
                }
                McOutcome::RunJobs(vec![
                    Job::Command("time set day".into()),
                    Job::Command("weather clear".into()),
                ])
            }
            McMsg::CmdInputChanged(v) => {
                self.cmd_input = v;
                McOutcome::None
            }
            McMsg::PasteClipboard => {
                if let Some(clip) = read_wayland_clipboard_text() {
                    self.apply_pasted_text(&clip);
                }
                McOutcome::None
            }
            McMsg::PasteText(clip) => {
                self.apply_pasted_text(&clip);
                McOutcome::None
            }
            McMsg::CmdSubmit => {
                let cmd = self.cmd_input.trim().to_string();
                if cmd.is_empty() {
                    McOutcome::None
                } else {
                    self.cmd_input.clear();
                    if self.console.len() >= MAX_CONSOLE_LINES {
                        self.console.pop_front();
                    }
                    self.console.push_back(format!("> {cmd}"));
                    McOutcome::RunJob(Job::Command(cmd))
                }
            }
            McMsg::ToggleAutoScroll => {
                self.auto_scroll = !self.auto_scroll;
                if self.auto_scroll {
                    McOutcome::ScrollConsoleBottom
                } else {
                    McOutcome::None
                }
            }
            McMsg::ClearConsole => {
                self.console.clear();
                McOutcome::None
            }
            McMsg::BackupNameChanged(v) => {
                self.backup_name = v;
                McOutcome::None
            }
            McMsg::BackupCreate => {
                let name = std::mem::take(&mut self.backup_name);
                self.busy = true;
                McOutcome::RunJob(Job::BackupCreate(name))
            }
            McMsg::BackupRefresh => {
                self.backups_loading = true;
                McOutcome::RunJob(Job::Backups)
            }
            McMsg::BackupLock(uuid) => {
                self.busy = true;
                McOutcome::RunJob(Job::BackupLock(uuid))
            }
            McMsg::BackupDownload(uuid) => McOutcome::RunJob(Job::BackupDownload(uuid)),
            McMsg::BackupRestore(uuid) => {
                if let Some((u, t0)) = &self.confirm_restore
                    && u == &uuid
                    && t0.elapsed().as_secs_f32() < 5.0
                {
                    self.confirm_restore = None;
                    self.busy = true;
                    return McOutcome::RunJob(Job::BackupRestore(uuid));
                }
                self.confirm_restore = Some((uuid, Instant::now()));
                self.set_toast("Click Restore again to confirm", true);
                McOutcome::None
            }
            McMsg::BackupDelete(uuid) => {
                if let Some((u, t0)) = &self.confirm_delete
                    && u == &uuid
                    && t0.elapsed().as_secs_f32() < 5.0
                {
                    self.confirm_delete = None;
                    self.busy = true;
                    return McOutcome::RunJob(Job::BackupDelete(uuid));
                }
                self.confirm_delete = Some((uuid, Instant::now()));
                self.set_toast("Click Delete again to confirm", true);
                McOutcome::None
            }
            McMsg::FileOpenDir(dir) => {
                self.files_loading = true;
                McOutcome::RunJob(Job::Files(dir))
            }
            McMsg::FileUpDir => {
                let parent = if self.cur_dir == "/" || self.cur_dir.is_empty() {
                    "/".to_string()
                } else {
                    let trimmed = self.cur_dir.trim_end_matches('/');
                    match trimmed.rsplit_once('/') {
                        Some(("", _)) | None => "/".to_string(),
                        Some((p, _)) => p.to_string(),
                    }
                };
                self.files_loading = true;
                McOutcome::RunJob(Job::Files(parent))
            }
            McMsg::FileRead(path) => McOutcome::RunJob(Job::FileRead(path)),
            McMsg::FileCopyPath => {
                if !self.open_file_path.is_empty() {
                    let _ = std::process::Command::new("wl-copy")
                        .arg(&self.open_file_path)
                        .spawn();
                    self.set_toast("File path copied", false);
                }
                McOutcome::None
            }
            McMsg::ScheduleRefresh => McOutcome::RunJob(Job::Schedules),
            McMsg::ScheduleRun(id) => {
                self.busy = true;
                McOutcome::RunJob(Job::ScheduleRun(id))
            }
            McMsg::StartupRefresh => McOutcome::RunJob(Job::Startup),
            McMsg::SetupUrlChanged(v) => {
                self.setup_url = v;
                McOutcome::None
            }
            McMsg::SetupKeyChanged(v) => {
                self.setup_key = v;
                McOutcome::None
            }
            McMsg::SetupServerChanged(v) => {
                self.setup_server = v;
                McOutcome::None
            }
            McMsg::SetupSave => {
                self.busy = true;
                McOutcome::RunJob(Job::SaveConfig {
                    url: self.setup_url.clone(),
                    key: self.setup_key.clone(),
                    server_id: self.setup_server.clone(),
                })
            }
            McMsg::SelectServer(id, name) => {
                self.busy = true;
                McOutcome::RunJob(Job::SelectServer { id, name })
            }
            McMsg::ServersRefresh => McOutcome::RunJob(Job::Servers),
            McMsg::TiltMove(pt) => {
                self.handle_cursor_moved(
                    pt,
                    Rectangle::new(
                        Point::ORIGIN,
                        iced::Size::new(MC_LAYER_SZ.0 as f32, MC_LAYER_SZ.1 as f32),
                    ),
                    palette,
                );
                McOutcome::None
            }
            McMsg::TiltExit => {
                self.handle_cursor_exit();
                McOutcome::None
            }
            McMsg::Noop => McOutcome::None,
        }
    }

    pub fn scroll_console_to_bottom<M: 'static>() -> Task<M> {
        // Because the console `scrollable` uses `.anchor_bottom()` (`Anchor::End`),
        // `RelativeOffset::START` (offset 0.0 from the anchor) is the very bottom!
        snap_to(WidgetId::new(CONSOLE_SCROLL_ID), RelativeOffset::START)
    }

    fn effective_mem_limit(&self) -> u64 {
        if self.res.memory_limit_bytes > 0 {
            self.res.memory_limit_bytes
        } else if self.server.memory_limit_mb > 0 {
            self.server.memory_limit_mb * 1024 * 1024
        } else {
            8 * 1024 * 1024 * 1024
        }
    }

    fn display_name(&self) -> String {
        if !self.server.name.is_empty() {
            self.server.name.clone()
        } else if !self.cfg.server_name.is_empty() {
            self.cfg.server_name.clone()
        } else {
            "Minecraft Server".into()
        }
    }

    fn display_address(&self) -> String {
        if self.server.ip.is_empty() {
            "-".into()
        } else if self.server.port > 0 {
            format!("{}:{}", self.server.ip, self.server.port)
        } else {
            self.server.ip.clone()
        }
    }

    fn state_label(&self) -> String {
        if !self.cfg.configured() {
            return "SETUP".into();
        }
        if self.res.state.is_empty() {
            if self.ws_connected { "SYNC" } else { "OFFLINE" }.into()
        } else {
            match self.res.state.as_str() {
                "running" => "ONLINE".into(),
                other => other.to_ascii_uppercase(),
            }
        }
    }

    fn state_color(&self, t: McTheme) -> Color {
        match self.res.state.as_str() {
            "running" => t.ok,
            "starting" | "stopping" => t.warn,
            "offline" => t.danger,
            _ => t.ink_sub,
        }
    }

    // --------------------- Main view ---------------------

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        chassis_cache: &'a canvas::Cache,
    ) -> Element<'a, McMsg> {
        let t = McTheme::from_palette(palette);
        // Keep the front face completely steady on hover (dx=0, only y_lift slides on open/close).
        let dx = 0.0_f32;
        let dy = self.y_lift;

        // Click outside the tablet frame closes cleanly.
        let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(McMsg::Close);

        // Live 3D-extruded metallic chassis with dynamic side-wall peek & brushed sheen sweep!
        let chassis = Canvas::new(TabletChassisCanvas {
            left: TAB_LEFT + dx,
            top: TAB_REST_TOP + dy,
            side_x: self.side_x,
            side_y: self.side_y,
            sheen: self.sheen_pos,
            rim: t.rim,
            accent: t.primary,
            deep: t.deep,
            danger: t.danger,
            cache: chassis_cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        // Exact 1:1 native SekaiPop dark-enamel tablet face with crisp white inner ring.
        let inner = container(self.view_screen_content(t))
            .width(TAB_W - 60.0) // 44 left camera bezel + 16 right bezel
            .height(TAB_H - 32.0) // 16 top + 16 bottom bezel
            .padding([12, 14])
            .style(move |_| container::Style {
                background: Some(v_grad(mix(t.surface, t.surface_hover, 0.34), t.surface)),
                border: Border {
                    color: t.ring,
                    width: 2.2,
                    radius: 26.0.into(),
                },
                ..Default::default()
            });

        let cam_dot = container(container(Space::new()).width(10.0).height(10.0).style(
            move |_| container::Style {
                background: Some(Background::Color(t.deep)),
                border: Border {
                    color: t.primary,
                    width: 1.8,
                    radius: 5.0.into(),
                },
                ..Default::default()
            },
        ))
        .width(20.0)
        .height(20.0)
        .center_x(20.0)
        .center_y(20.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.term_bg)),
            border: Border {
                color: Color { a: 0.24, ..t.ring },
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        });

        // Intercept clicks on the tablet body so backdrop click-to-close never triggers inside.
        let face_layout = mouse_area(
            row![
                container(cam_dot)
                    .width(44.0)
                    .height(TAB_H)
                    .center_x(44.0)
                    .center_y(TAB_H),
                container(inner).padding(iced::Padding {
                    top: 16.0,
                    right: 16.0,
                    bottom: 16.0,
                    left: 0.0,
                }),
            ]
            .width(TAB_W)
            .height(TAB_H)
            .align_y(Alignment::Center),
        )
        .on_press(McMsg::Noop);

        let resting = container(face_layout)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: TAB_REST_TOP,
                right: 0.0,
                bottom: 0.0,
                left: TAB_LEFT,
            });

        let floating_face = float(resting).translate(move |_, _| Vector::new(dx, dy));

        mouse_area(
            stack![backdrop, chassis, floating_face]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_move(McMsg::TiltMove)
        .on_exit(McMsg::TiltExit)
        .into()
    }

    fn view_screen_content<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        // Always keep identical widget tree structure (Stack -> [Column(header, status, hud_slot, body), toast_slot])
        // so Iced NEVER destroys/resets `scrollable` scroll position or `text_input` focus when a toast appears/fades!
        let hud_slot: Element<'a, McMsg> = if self.game_hud && self.tab != McTab::Setup {
            self.view_game_hud(t)
        } else {
            Space::new().height(0.0).into()
        };

        let body: Element<'a, McMsg> = match self.tab {
            McTab::Console => self.view_console(t),
            McTab::Stats => self.view_stats(t),
            McTab::Files => self.view_files(t),
            McTab::Backups => self.view_backups(t),
            McTab::Control => self.view_control(t),
            McTab::Setup => self.view_setup(t),
        };
        let tab_dy = self.tab_offset_y;
        let body_wrap = container(
            float(container(body).width(Length::Fill).height(Length::Fill))
                .translate(move |_, _| Vector::new(0.0, tab_dy)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true);

        let col = column![
            self.view_header(t),
            self.view_status_power_strip(t),
            hud_slot,
            body_wrap,
        ]
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill);

        let toast_overlay: Element<'a, McMsg> = if let Some((msg, is_err, _)) = &self.toast {
            let bg = if *is_err { t.danger } else { t.ok };
            let toast_pill = sticker_wrap(
                text(msg.as_str())
                    .size(12.0)
                    .font(BOLD_FONT)
                    .color(t.on_accent),
                v_grad(mix(bg, t.ring, 0.28), bg),
                t.rim,
                t.shadow,
                t.ring,
                2.0,
                14,
                5,
                2.5,
            );
            container(toast_pill)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 6.0,
                    left: 0.0,
                })
                .into()
        } else {
            Space::new().width(0.0).height(0.0).into()
        };

        stack![col, toast_overlay]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // --------------------- Header Sticker Pills ---------------------

    fn view_header<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        // Authentic SekaiPop hero badge with thick white ring + sticker border + hard shadow
        let title_badge = sticker_wrap(
            row![
                ms("\u{e875}", 16.0, t.on_accent),
                text("MC TABLET")
                    .size(13.5)
                    .font(BOLD_FONT)
                    .color(t.on_accent),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            v_grad(t.accent_hi, t.primary),
            t.rim,
            t.shadow,
            t.ring,
            2.2,
            12,
            4,
            3.0,
        );

        let st_col = self.state_color(t);
        let st_text = format!(
            "{} • {}",
            compact(&self.display_name(), 22),
            self.state_label()
        );
        let status_pill = sticker_wrap(
            row![
                sekai_diamond(9.5, st_col, t.ring),
                text(st_text).size(11.5).font(BOLD_FONT).color(t.ink),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            Background::Color(t.deep),
            t.rim,
            t.shadow,
            t.ring,
            2.0,
            11,
            5,
            2.5,
        );

        let addr_pill = sticker_btn(
            row![
                ms("\u{e14d}", 13.0, t.accent_hi),
                text(self.display_address())
                    .size(11.0)
                    .font(MED_FONT)
                    .color(t.ink),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
            t.deep,
            mix(t.deep, t.primary, 0.32),
            t.rim,
            t.shadow,
            t.ring,
            2.0,
            10,
            5,
            2.5,
            t.on_accent,
            Some(McMsg::CopyAddress),
        );

        // Dark deep segmented tab container with white outer ring (matches Top Bar!)
        let mut tabs_row = row![].spacing(2).align_y(Alignment::Center);
        for tab in McTab::ALL {
            let active = self.tab == tab;
            let btn = button(
                text(tab.label())
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(if active { t.on_accent } else { t.ink_sub }),
            )
            .padding([4, 10])
            .on_press(McMsg::SetTab(tab))
            .style(move |_, st| {
                let bg = if active {
                    v_grad(t.accent_hi, t.primary)
                } else if matches!(st, button::Status::Hovered) {
                    Background::Color(Color { a: 0.14, ..t.ring })
                } else {
                    Background::Color(Color::TRANSPARENT)
                };
                button::Style {
                    background: Some(bg),
                    border: Border {
                        color: if active { t.ring } else { Color::TRANSPARENT },
                        width: if active { 1.4 } else { 0.0 },
                        radius: 999.0.into(),
                    },
                    text_color: t.ink,
                    ..Default::default()
                }
            });
            tabs_row = tabs_row.push(btn);
        }
        let tab_bar = sticker_wrap(
            tabs_row,
            Background::Color(t.deep),
            t.rim,
            t.shadow,
            t.ring,
            2.2,
            4,
            2,
            3.0,
        );

        let hud_btn = sticker_btn(
            text("HUD")
                .size(11.0)
                .font(BOLD_FONT)
                .color(if self.game_hud { t.on_accent } else { t.ink }),
            if self.game_hud { t.primary } else { t.deep },
            if self.game_hud {
                t.accent_hi
            } else {
                t.surface_hover
            },
            t.rim,
            t.shadow,
            t.ring,
            1.8,
            10,
            4,
            2.5,
            t.on_accent,
            Some(McMsg::ToggleHud),
        );

        let d3_btn = sticker_btn(
            text("3D")
                .size(11.0)
                .font(BOLD_FONT)
                .color(if self.tilt_3d { t.on_accent } else { t.ink }),
            if self.tilt_3d { t.primary } else { t.deep },
            if self.tilt_3d {
                t.accent_hi
            } else {
                t.surface_hover
            },
            t.rim,
            t.shadow,
            t.ring,
            1.8,
            10,
            4,
            2.5,
            t.on_accent,
            Some(McMsg::Toggle3d),
        );

        let close_btn = sticker_btn(
            ms("\u{e5cd}", 15.0, t.danger),
            t.deep,
            mix(t.danger, t.deep, 0.65),
            t.rim,
            t.shadow,
            t.ring,
            1.8,
            7,
            5,
            2.5,
            t.ink,
            Some(McMsg::Close),
        );

        row![
            title_badge,
            status_pill,
            addr_pill,
            Space::new().width(Length::Fill),
            tab_bar,
            hud_btn,
            d3_btn,
            close_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    }

    // --------------------- Status & Power Strip ---------------------

    fn view_status_power_strip<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let cpu_limit = self.server.cpu_limit.max(100);
        let mem_limit = self.effective_mem_limit();
        let ws_col = if self.ws_connected {
            t.ok
        } else if self.ws_error.is_some() {
            t.danger
        } else {
            t.warn
        };
        let ws_txt = if self.ws_connected {
            "LIVE WS"
        } else if self.ws_error.is_some() {
            "WS ERR"
        } else {
            "SYNC"
        };

        let metrics_pill = container(
            row![
                sekai_diamond(8.5, ws_col, t.ring),
                text(ws_txt).size(11.0).font(BOLD_FONT).color(ws_col),
                text(format!("CPU {:.1}% / {}%", self.res.cpu, cpu_limit))
                    .size(11.2)
                    .font(MONO_FONT)
                    .color(t.ink),
                text(format!(
                    "RAM {} / {}",
                    fmt_bytes(self.res.memory_bytes),
                    fmt_bytes(mem_limit)
                ))
                .size(11.2)
                .font(MONO_FONT)
                .color(t.ink),
                text(format!(
                    "{}/{} ply",
                    self.telemetry.online, self.telemetry.max
                ))
                .size(11.2)
                .font(MONO_FONT)
                .color(t.accent_hi),
                text(format!("UP {}", fmt_uptime(self.res.uptime_ms)))
                    .size(11.2)
                    .font(MONO_FONT)
                    .color(t.ink),
                Space::new().width(Length::Fill),
                text(if self.server.node.is_empty() {
                    "-".into()
                } else {
                    format!("Node: {}", self.server.node)
                })
                .size(11.0)
                .font(MED_FONT)
                .color(t.ink_sub),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([7, 14])
        .width(Length::Fill)
        .style(move |_| dark_card_style(t, 999.0, 2.0));

        let kill_armed = self.confirm_kill.is_some();
        let enabled = !self.busy;
        let start_btn = power_pill("Start", t.ok, t.on_accent, t, "start", enabled);
        let restart_btn = power_pill("Restart", t.primary, t.on_accent, t, "restart", enabled);
        let stop_btn = power_pill("Stop", t.warn, t.on_accent, t, "stop", enabled);
        let kill_btn = power_pill(
            if kill_armed { "Confirm?" } else { "Kill" },
            t.danger,
            if kill_armed { t.ring } else { t.on_accent },
            t,
            "kill",
            enabled,
        );

        row![metrics_pill, start_btn, restart_btn, stop_btn, kill_btn]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
    }

    // --------------------- Game HUD Bar ---------------------

    fn view_game_hud<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let tps = self.telemetry.tps.clamp(0.0, 20.0);
        let tps_frac = (tps / 20.0).clamp(0.0, 1.0);
        let tps_col = if tps >= 18.0 {
            t.ok
        } else if tps >= 14.0 {
            t.warn
        } else {
            t.danger
        };
        let cpu_limit = (self.server.cpu_limit as f32).max(100.0);
        let load_pct = ((self.res.cpu / cpu_limit) * 100.0).clamp(0.0, 100.0);
        let load_frac = load_pct / 100.0;
        let load_col = if load_pct < 65.0 {
            t.info
        } else if load_pct < 85.0 {
            t.warn
        } else {
            t.danger
        };

        let world_lbl = format!(
            "WORLD: {} • {}",
            self.telemetry.world_time, self.telemetry.weather
        );

        let bar_inner = row![
            ms(
                if self.telemetry.world_time == "DAY" {
                    "\u{e518}"
                } else {
                    "\u{e51c}"
                },
                15.0,
                t.warn,
            ),
            text(world_lbl).size(11.2).font(MONO_FONT).color(t.term_fg),
            text("•").size(11.0).color(t.primary),
            text(format!("TPS {tps:.1}"))
                .size(11.2)
                .font(MONO_FONT)
                .color(tps_col),
            container(sekai_slanted_gauge(
                tps_frac * 100.0,
                mix(tps_col, t.ring, 0.25),
                tps_col,
                mix(t.surface_hover, t.ring, 0.16),
                t.rim,
                12.0,
            ))
            .width(Length::Fixed(92.0)),
            text("•").size(11.0).color(t.primary),
            text(format!("LOAD {load_pct:.0}%"))
                .size(11.2)
                .font(MONO_FONT)
                .color(t.info),
            container(sekai_slanted_gauge(
                load_frac * 100.0,
                mix(load_col, t.ring, 0.25),
                load_col,
                mix(t.surface_hover, t.ring, 0.16),
                t.rim,
                12.0,
            ))
            .width(Length::Fixed(92.0)),
            Space::new().width(Length::Fill),
            hud_chip("TPS", t, McMsg::QuickCmd("tps")),
            hud_chip("Players", t, McMsg::QuickCmd("list")),
            hud_chip("Day+Clear", t, McMsg::DayClear),
            hud_chip("Save", t, McMsg::QuickCmd("save-all")),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        container(
            container(bar_inner)
                .padding([6, 12])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(t.deep)),
                    border: Border {
                        radius: 11.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        )
        .padding(1.8)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.ring)),
            border: Border {
                color: t.rim,
                width: 2.0,
                radius: 14.0.into(),
            },
            shadow: hard_shadow(t.shadow, 0.0, 2.5),
            ..Default::default()
        })
        .into()
    }

    // --------------------- Console Tab ---------------------

    fn view_console<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let mut log_col = column![].spacing(2).width(Length::Fill);
        for line in &self.console {
            let color = console_line_color(line, t);
            log_col = log_col.push(text(line.as_str()).size(11.8).font(MONO_FONT).color(color));
        }

        let log_view = container(
            scrollable(container(log_col).padding([8, 12]).width(Length::Fill))
                .id(WidgetId::new(CONSOLE_SCROLL_ID))
                .anchor_bottom()
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.term_bg)),
            border: Border {
                color: Color {
                    a: 0.55,
                    ..t.divider
                },
                width: 1.6,
                radius: 16.0.into(),
            },
            shadow: hard_shadow(t.shadow, 0.0, 2.5),
            ..Default::default()
        });

        let quick_row = row![
            text("Quick:").size(11.5).font(BOLD_FONT).color(t.ink_sub),
            quick_chip("list", "list", t),
            quick_chip("tps", "tps", t),
            quick_chip("save-all", "save-all", t),
            quick_chip("time set day", "time set day", t),
            quick_chip("weather clear", "weather clear", t),
            quick_chip("whitelist", "whitelist list", t),
            Space::new().width(Length::Fill),
            sticker_btn(
                text(if self.auto_scroll {
                    "Auto-Scroll: ON"
                } else {
                    "Auto-Scroll: OFF"
                })
                .size(11.0)
                .font(BOLD_FONT)
                .color(if self.auto_scroll {
                    t.on_accent
                } else {
                    t.ink_sub
                }),
                if self.auto_scroll { t.primary } else { t.deep },
                if self.auto_scroll {
                    t.accent_hi
                } else {
                    t.surface_hover
                },
                t.rim,
                t.shadow,
                t.ring,
                1.6,
                10,
                4,
                2.0,
                t.on_accent,
                Some(McMsg::ToggleAutoScroll),
            ),
            sticker_btn(
                text("Clear").size(11.0).font(BOLD_FONT).color(t.ink),
                t.deep,
                mix(t.danger, t.deep, 0.55),
                t.rim,
                t.shadow,
                t.ring,
                1.6,
                10,
                4,
                2.0,
                t.ink,
                Some(McMsg::ClearConsole),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let input = text_input(
            "Type a Minecraft command (without '/') then press Enter...",
            &self.cmd_input,
        )
        .on_input(McMsg::CmdInputChanged)
        .on_submit(McMsg::CmdSubmit)
        .font(MONO_FONT)
        .size(12.2)
        .padding([8, 12])
        .style(move |_, _| text_input::Style {
            background: Background::Color(t.term_bg),
            border: Border {
                color: Color {
                    a: 0.60,
                    ..t.divider
                },
                width: 1.6,
                radius: 12.0.into(),
            },
            icon: t.primary,
            placeholder: mix(t.term_fg, t.term_bg, 0.52),
            value: t.term_fg,
            selection: Color {
                a: 0.35,
                ..t.primary
            },
        });

        let send_btn = sticker_btn(
            row![
                text("Send").size(12.0).font(BOLD_FONT).color(t.on_accent),
                ms("\u{e163}", 14.0, t.on_accent),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            t.primary,
            t.accent_hi,
            t.rim,
            t.shadow,
            t.ring,
            1.8,
            16,
            6,
            2.5,
            t.on_accent,
            Some(McMsg::CmdSubmit),
        );

        let paste_btn = sticker_btn(
            ms("\u{e14f}", 15.0, t.ink),
            t.surface_tile,
            t.surface_hover,
            t.rim,
            t.shadow,
            t.ring,
            1.6,
            12,
            6,
            2.2,
            t.ink,
            Some(McMsg::PasteClipboard),
        );

        let prompt_bar = row![
            text(">").size(14.0).font(BOLD_FONT).color(t.accent_hi),
            input,
            paste_btn,
            send_btn,
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        column![log_view, quick_row, prompt_bar]
            .spacing(8)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // --------------------- Stats Tab ---------------------

    fn view_stats<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let cpu_limit = (self.server.cpu_limit as f32).max(100.0);
        let cpu_frac = (self.res.cpu / cpu_limit).clamp(0.0, 1.0);
        let mem_limit = self.effective_mem_limit();
        let ram_frac = (self.res.memory_bytes as f32 / mem_limit.max(1) as f32).clamp(0.0, 1.0);
        let disk_limit = if self.server.disk_limit_mb > 0 {
            self.server.disk_limit_mb * 1024 * 1024
        } else {
            self.res.disk_bytes.max(1)
        };
        let disk_frac = (self.res.disk_bytes as f32 / disk_limit.max(1) as f32).clamp(0.0, 1.0);

        let cards = row![
            stat_card(
                "CPU LOAD",
                format!("{:.1}%", self.res.cpu),
                format!("Batas {cpu_limit:.0}%"),
                cpu_frac,
                t.primary,
                t
            ),
            stat_card(
                "MEMORY",
                fmt_bytes(self.res.memory_bytes),
                format!("Of {}", fmt_bytes(mem_limit)),
                ram_frac,
                t.info,
                t
            ),
            stat_card(
                "STORAGE",
                fmt_bytes(self.res.disk_bytes),
                if self.server.disk_limit_mb > 0 {
                    format!("Of {}", fmt_bytes(disk_limit))
                } else {
                    "Unlimited".into()
                },
                disk_frac,
                t.warn,
                t,
            ),
            stat_card(
                "NETWORK",
                format!("↓ {}", fmt_bytes(self.res.rx_bytes)),
                format!("↑ {}", fmt_bytes(self.res.tx_bytes)),
                0.0,
                t.ok,
                t,
            ),
        ]
        .spacing(10)
        .width(Length::Fill);

        let chart = sekai_glossy_tile(
            column![
                row![
                    sekai_diamond(8.5, t.accent_hi, t.ring),
                    text("Live Telemetry (60 sampel WS)")
                        .size(12.5)
                        .font(BOLD_FONT)
                        .color(t.ink),
                    Space::new().width(Length::Fill),
                    sekai_diamond(7.5, t.accent_hi, t.ring),
                    text("CPU").size(11.0).font(BOLD_FONT).color(t.ink),
                    sekai_diamond(7.5, t.info, t.ring),
                    text("RAM").size(11.0).font(BOLD_FONT).color(t.ink),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                Canvas::new(SparklineCanvas {
                    cpu: &self.cpu_hist,
                    ram: &self.ram_hist,
                    cpu_col: t.accent_hi,
                    ram_col: t.info,
                    grid_col: Color {
                        a: 0.20,
                        ..t.divider
                    },
                })
                .width(Length::Fill)
                .height(Length::Fixed(132.0)),
            ]
            .spacing(6)
            .into(),
            [10, 14],
            t.sekai,
        );

        let info_card = container(
            column![
                row![
                    sekai_diamond(8.0, t.primary, t.ring),
                    text("Info Server").size(13.0).font(BOLD_FONT).color(t.ink),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                kv_row("Identifier", &self.server.identifier, t),
                kv_row("Node", &self.server.node, t),
                kv_row("Alamat", &self.display_address(), t),
                kv_row(
                    "SFTP",
                    &if self.server.sftp_ip.is_empty() {
                        "-".into()
                    } else {
                        format!("{}:{}", self.server.sftp_ip, self.server.sftp_port)
                    },
                    t,
                ),
                kv_row("Uptime", &fmt_uptime(self.res.uptime_ms), t),
                kv_row("TPS", &format!("{:.1}", self.telemetry.tps), t),
            ]
            .spacing(4),
        )
        .padding([10, 14])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| dark_card_style(t, 16.0, 2.0));

        let mut players_wrap = column![].spacing(6);
        if self.telemetry.players.is_empty() {
            players_wrap = players_wrap.push(
                text("No players detected yet. Click Check Players.")
                    .size(11.5)
                    .color(t.ink_sub),
            );
        } else {
            for chunk in self.telemetry.players.chunks(4) {
                let mut r = row![].spacing(6);
                for p in chunk {
                    r = r.push(
                        container(
                            text(p.as_str())
                                .size(11.5)
                                .font(BOLD_FONT)
                                .color(t.on_accent),
                        )
                        .padding([4, 10])
                        .style(move |_| pill_style(t.accent_hi, t.rim, t.shadow, 1.5, 1.5)),
                    );
                }
                players_wrap = players_wrap.push(r);
            }
        }

        let players_card = container(
            column![
                row![
                    sekai_diamond(8.0, t.ok, t.ring),
                    text(format!(
                        "Players Online ({}/{})",
                        self.telemetry.online, self.telemetry.max
                    ))
                    .size(13.0)
                    .font(BOLD_FONT)
                    .color(t.ink),
                    Space::new().width(Length::Fill),
                    sticker_btn(
                        text("Check Players")
                            .size(11.0)
                            .font(BOLD_FONT)
                            .color(t.on_accent),
                        t.primary,
                        t.accent_hi,
                        t.rim,
                        t.shadow,
                        t.ring,
                        1.6,
                        10,
                        4,
                        1.8,
                        t.on_accent,
                        Some(McMsg::QuickCmd("list")),
                    ),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                players_wrap,
            ]
            .spacing(8),
        )
        .padding([10, 14])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| dark_card_style(t, 16.0, 2.0));

        column![
            cards,
            chart,
            row![info_card, players_card]
                .spacing(10)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    // --------------------- Files Tab ---------------------

    fn view_files<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let top_bar = row![
            sticker_btn(
                row![
                    ms("\u{e5c4}", 14.0, t.ink),
                    text("Up").size(11.5).font(BOLD_FONT).color(t.ink),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
                t.deep,
                t.surface_hover,
                t.rim,
                t.shadow,
                t.ring,
                1.6,
                10,
                4,
                1.8,
                t.ink,
                Some(McMsg::FileUpDir),
            ),
            container(
                text(self.cur_dir.as_str())
                    .size(12.0)
                    .font(MONO_FONT)
                    .color(t.ink),
            )
            .padding([6, 12])
            .width(Length::Fill)
            .style(move |_| dark_card_style(t, 999.0, 1.5)),
            sticker_btn(
                text("Refresh")
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(t.on_accent),
                t.primary,
                t.accent_hi,
                t.rim,
                t.shadow,
                t.ring,
                1.6,
                12,
                4,
                1.8,
                t.on_accent,
                Some(McMsg::FileOpenDir(self.cur_dir.clone())),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut list_col = column![].spacing(4).width(Length::Fill);
        if self.files_loading {
            list_col = list_col.push(text("Loading file list...").size(12.0).color(t.ink_sub));
        } else if self.files.is_empty() {
            list_col = list_col.push(text("Empty folder.").size(12.0).color(t.ink_sub));
        } else {
            for f in &self.files {
                let full_path = if self.cur_dir == "/" {
                    format!("/{}", f.name)
                } else {
                    format!("{}/{}", self.cur_dir.trim_end_matches('/'), f.name)
                };
                let is_file = f.is_file;
                let msg = if is_file {
                    McMsg::FileRead(full_path)
                } else {
                    McMsg::FileOpenDir(full_path)
                };
                let icon_cp = if is_file { "\u{e873}" } else { "\u{e2c7}" };
                let icon_col = if is_file { t.ink_sub } else { t.accent_hi };
                let row_btn = button(
                    row![
                        ms(icon_cp, 16.0, icon_col),
                        text(f.name.as_str())
                            .size(11.8)
                            .font(MONO_FONT)
                            .color(t.ink),
                        Space::new().width(Length::Fill),
                        text(if is_file {
                            fmt_bytes(f.size)
                        } else {
                            "DIR".into()
                        })
                        .size(10.5)
                        .font(MONO_FONT)
                        .color(t.ink_sub),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .width(Length::Fill)
                .on_press(msg)
                .style(move |_, st| {
                    let bg = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                        t.surface_hover
                    } else {
                        t.deep
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            color: Color {
                                a: 0.35,
                                ..t.divider
                            },
                            width: 1.0,
                            radius: 10.0.into(),
                        },
                        text_color: t.ink,
                        ..Default::default()
                    }
                });
                list_col = list_col.push(row_btn);
            }
        }

        let left_pane = container(
            scrollable(list_col)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .padding([8, 8])
        .width(Length::FillPortion(2))
        .height(Length::Fill)
        .style(move |_| dark_card_style(t, 16.0, 2.0));

        let viewer_body: Element<'a, McMsg> = if self.open_file_path.is_empty() {
            container(
                text("Pick a text file on the left to preview it.")
                    .size(12.2)
                    .color(mix(t.term_fg, t.term_bg, 0.45)),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if self.open_file_binary {
            container(
                text("Binary file — cannot be shown as text.")
                    .size(12.2)
                    .color(t.warn),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else {
            scrollable(
                container(
                    text(self.open_file_content.as_str())
                        .size(11.4)
                        .font(MONO_FONT)
                        .color(t.term_fg),
                )
                .padding([8, 12])
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };

        let right_pane = column![
            row![
                text(if self.open_file_path.is_empty() {
                    "Preview File"
                } else {
                    &self.open_file_path
                })
                .size(11.5)
                .font(MONO_FONT)
                .color(t.ink),
                Space::new().width(Length::Fill),
                sticker_btn(
                    text("Copy Path").size(10.5).font(BOLD_FONT).color(t.ink),
                    t.deep,
                    t.surface_hover,
                    t.rim,
                    t.shadow,
                    t.ring,
                    1.5,
                    9,
                    3,
                    1.5,
                    t.ink,
                    Some(McMsg::FileCopyPath),
                ),
            ]
            .align_y(Alignment::Center),
            container(viewer_body)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(t.term_bg)),
                    border: Border {
                        color: Color {
                            a: 0.55,
                            ..t.divider
                        },
                        width: 1.6,
                        radius: 14.0.into(),
                    },
                    shadow: hard_shadow(t.shadow, 0.0, 2.0),
                    ..Default::default()
                }),
        ]
        .spacing(6)
        .width(Length::FillPortion(3))
        .height(Length::Fill);

        column![
            top_bar,
            row![left_pane, right_pane]
                .spacing(10)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    // --------------------- Backups Tab ---------------------

    fn view_backups<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let name_input = text_input(
            "Backup name (optional, e.g. before-plugin-update)",
            &self.backup_name,
        )
        .on_input(McMsg::BackupNameChanged)
        .on_submit(McMsg::BackupCreate)
        .font(MED_FONT)
        .size(12.2)
        .padding([8, 14])
        .style(move |_, _| dark_input(t));

        let create_btn = sticker_btn(
            text("Create Backup")
                .size(12.0)
                .font(BOLD_FONT)
                .color(t.on_accent),
            t.primary,
            t.accent_hi,
            t.rim,
            t.shadow,
            t.ring,
            1.8,
            16,
            6,
            2.5,
            t.on_accent,
            (!self.busy).then_some(McMsg::BackupCreate),
        );

        let refresh_btn = sticker_btn(
            text("Refresh").size(12.0).font(BOLD_FONT).color(t.ink),
            t.deep,
            t.surface_hover,
            t.rim,
            t.shadow,
            t.ring,
            1.8,
            14,
            6,
            2.5,
            t.ink,
            (!self.backups_loading).then_some(McMsg::BackupRefresh),
        );

        let create_bar = row![name_input, create_btn, refresh_btn]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let mut list = column![].spacing(7).width(Length::Fill);
        if self.backups_loading && self.backups.is_empty() {
            list = list.push(text("Loading backup list...").size(12.5).color(t.ink_sub));
        } else if self.backups.is_empty() {
            list = list.push(
                text("No backups on this server yet.")
                    .size(12.5)
                    .color(t.ink_sub),
            );
        } else {
            for b in &self.backups {
                let ok = b.is_successful;
                let badge_bg = if ok { t.ok } else { t.warn };
                let badge_txt = if ok { "SELESAI" } else { "PROSES" };
                let uuid = b.uuid.clone();
                let restore_armed = self
                    .confirm_restore
                    .as_ref()
                    .map(|(u, _)| u == &uuid)
                    .unwrap_or(false);
                let delete_armed = self
                    .confirm_delete
                    .as_ref()
                    .map(|(u, _)| u == &uuid)
                    .unwrap_or(false);

                let icon_box = container(ms("\u{e149}", 17.0, t.on_accent))
                    .width(34.0)
                    .height(34.0)
                    .center_x(34.0)
                    .center_y(34.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(badge_bg)),
                        border: Border {
                            color: t.ring,
                            width: 1.5,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    });

                let meta = format!("{}  •  {}", fmt_iso(&b.created_at), fmt_bytes(b.bytes));
                let badge = container(
                    text(badge_txt)
                        .size(10.5)
                        .font(BOLD_FONT)
                        .color(t.on_accent),
                )
                .padding([4, 13])
                .style(move |_| container::Style {
                    background: Some(Background::Color(badge_bg)),
                    border: Border {
                        color: t.rim,
                        width: 1.5,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                });

                let mut actions = row![badge].spacing(6).align_y(Alignment::Center);
                actions = actions.push(sticker_btn(
                    ms(
                        if b.is_locked { "\u{e897}" } else { "\u{e898}" },
                        14.0,
                        if b.is_locked { t.on_accent } else { t.ink },
                    ),
                    if b.is_locked { t.warn } else { t.deep },
                    t.surface_hover,
                    t.rim,
                    t.shadow,
                    t.ring,
                    1.4,
                    7,
                    4,
                    1.5,
                    if b.is_locked { t.on_accent } else { t.ink },
                    Some(McMsg::BackupLock(uuid.clone())),
                ));
                if ok {
                    actions = actions.push(sticker_btn(
                        ms("\u{f090}", 14.0, t.ink),
                        t.deep,
                        t.surface_hover,
                        t.rim,
                        t.shadow,
                        t.ring,
                        1.4,
                        7,
                        4,
                        1.5,
                        t.ink,
                        Some(McMsg::BackupDownload(uuid.clone())),
                    ));
                    actions = actions.push(sticker_btn(
                        text(if restore_armed { "Confirm?" } else { "Restore" })
                            .size(10.5)
                            .font(BOLD_FONT)
                            .color(t.on_accent),
                        if restore_armed { t.warn } else { t.info },
                        mix(t.info, t.ring, 0.25),
                        t.rim,
                        t.shadow,
                        t.ring,
                        1.4,
                        9,
                        4,
                        1.5,
                        t.on_accent,
                        (!self.busy).then_some(McMsg::BackupRestore(uuid.clone())),
                    ));
                }
                if !b.is_locked {
                    actions = actions.push(sticker_btn(
                        text(if delete_armed { "Confirm?" } else { "Delete" })
                            .size(10.5)
                            .font(BOLD_FONT)
                            .color(if delete_armed { t.ring } else { t.on_accent }),
                        t.danger,
                        mix(t.danger, t.ring, 0.2),
                        t.rim,
                        t.shadow,
                        t.ring,
                        1.4,
                        9,
                        4,
                        1.5,
                        if delete_armed { t.ring } else { t.on_accent },
                        (!self.busy).then_some(McMsg::BackupDelete(uuid)),
                    ));
                }

                let card = container(
                    row![
                        icon_box,
                        column![
                            text(b.name.as_str())
                                .size(12.5)
                                .font(BOLD_FONT)
                                .color(t.ink),
                            text(meta).size(11.0).font(MONO_FONT).color(t.ink_sub),
                        ]
                        .spacing(2),
                        Space::new().width(Length::Fill),
                        actions,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_| dark_card_style(t, 14.0, 1.5));
                list = list.push(card);
            }
        }

        let scroll_wrap = container(
            scrollable(container(list).padding([8, 10]).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.surface_hover)),
            border: Border {
                color: Color {
                    a: 0.45,
                    ..t.divider
                },
                width: 1.5,
                radius: 16.0.into(),
            },
            ..Default::default()
        });

        column![create_bar, scroll_wrap]
            .spacing(8)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // --------------------- Control Tab ---------------------

    fn view_control<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let mut sched_col = column![].spacing(7).width(Length::Fill);
        if self.schedules.is_empty() {
            sched_col =
                sched_col.push(text("No schedules registered.").size(12.0).color(t.ink_sub));
        } else {
            for sc in &self.schedules {
                let badge = if sc.is_processing {
                    "PROSES"
                } else if sc.is_active {
                    "AKTIF"
                } else {
                    "OFF"
                };
                let b_col = if sc.is_active { t.ok } else { t.ink_sub };
                let tasks_txt = if sc.tasks.is_empty() {
                    "-".into()
                } else {
                    sc.tasks.join(" → ")
                };
                sched_col = sched_col.push(
                    container(
                        column![
                            row![
                                text(sc.name.as_str())
                                    .size(12.5)
                                    .font(BOLD_FONT)
                                    .color(t.ink),
                                Space::new().width(Length::Fill),
                                text(badge).size(10.0).font(BOLD_FONT).color(b_col),
                                sticker_btn(
                                    text("Run").size(10.5).font(BOLD_FONT).color(t.on_accent),
                                    t.primary,
                                    t.accent_hi,
                                    t.rim,
                                    t.shadow,
                                    t.ring,
                                    1.4,
                                    10,
                                    3,
                                    1.5,
                                    t.on_accent,
                                    Some(McMsg::ScheduleRun(sc.id)),
                                ),
                            ]
                            .spacing(7)
                            .align_y(Alignment::Center),
                            text(format!(
                                "Cron: {}  •  Next: {}",
                                sc.cron,
                                fmt_iso(&sc.next_run_at)
                            ))
                            .size(10.5)
                            .font(MONO_FONT)
                            .color(t.ink_sub),
                            text(tasks_txt)
                                .size(10.5)
                                .font(MONO_FONT)
                                .color(t.accent_hi),
                        ]
                        .spacing(3),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(move |_| dark_card_style(t, 14.0, 1.5)),
                );
            }
        }

        let left = container(
            column![
                row![
                    sekai_diamond(8.0, t.accent_hi, t.ring),
                    text("Schedules").size(13.0).font(BOLD_FONT).color(t.ink),
                    Space::new().width(Length::Fill),
                    sticker_btn(
                        text("Refresh").size(10.5).font(BOLD_FONT).color(t.ink),
                        t.deep,
                        t.surface_hover,
                        t.rim,
                        t.shadow,
                        t.ring,
                        1.4,
                        10,
                        3,
                        1.5,
                        t.ink,
                        Some(McMsg::ScheduleRefresh),
                    ),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                scrollable(sched_col)
                    .width(Length::Fill)
                    .height(Length::Fill),
            ]
            .spacing(8),
        )
        .padding([10, 12])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| dark_card_style(t, 16.0, 2.0));

        let mut vars_col = column![].spacing(6).width(Length::Fill);
        for v in &self.startup.vars {
            vars_col = vars_col.push(
                container(
                    column![
                        row![
                            text(v.name.as_str())
                                .size(11.5)
                                .font(BOLD_FONT)
                                .color(t.ink),
                            Space::new().width(Length::Fill),
                            text(v.env_variable.as_str())
                                .size(10.0)
                                .font(MONO_FONT)
                                .color(t.accent_hi),
                        ],
                        text(v.server_value.as_str())
                            .size(11.0)
                            .font(MONO_FONT)
                            .color(t.ink_sub),
                    ]
                    .spacing(2),
                )
                .padding([7, 10])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(t.deep)),
                    border: Border {
                        color: Color {
                            a: 0.35,
                            ..t.divider
                        },
                        width: 1.0,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        let right = container(
            column![
                row![
                    sekai_diamond(8.0, t.info, t.ring),
                    text("Startup Command & Vars")
                        .size(13.0)
                        .font(BOLD_FONT)
                        .color(t.ink),
                    Space::new().width(Length::Fill),
                    sticker_btn(
                        text("Refresh").size(10.5).font(BOLD_FONT).color(t.ink),
                        t.deep,
                        t.surface_hover,
                        t.rim,
                        t.shadow,
                        t.ring,
                        1.4,
                        10,
                        3,
                        1.5,
                        t.ink,
                        Some(McMsg::StartupRefresh),
                    ),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                container(
                    text(if self.startup.command.is_empty() {
                        "-"
                    } else {
                        &self.startup.command
                    })
                    .size(10.8)
                    .font(MONO_FONT)
                    .color(t.term_fg),
                )
                .padding([7, 10])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(t.term_bg)),
                    border: Border {
                        color: Color {
                            a: 0.50,
                            ..t.divider
                        },
                        width: 1.4,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }),
                scrollable(vars_col)
                    .width(Length::Fill)
                    .height(Length::Fill),
            ]
            .spacing(8),
        )
        .padding([10, 12])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| dark_card_style(t, 16.0, 2.0));

        row![left, right]
            .spacing(10)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // --------------------- Setup Tab ---------------------

    fn view_setup<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let url_in = text_input("https://panel.alstore.space", &self.setup_url)
            .on_input(McMsg::SetupUrlChanged)
            .padding([8, 12])
            .size(12.2)
            .style(move |_, _| dark_input(t));

        let key_hint = if self.cfg.has_credentials() {
            format!(
                "Leave empty to use the saved key ({})",
                self.cfg.masked_key()
            )
        } else {
            "ptlc_xxxxxxxxxxxxxxxx...".into()
        };
        let key_in = text_input(&key_hint, &self.setup_key)
            .on_input(McMsg::SetupKeyChanged)
            .secure(true)
            .padding([8, 12])
            .size(12.2)
            .style(move |_, _| dark_input(t));

        let srv_in = text_input("Server ID (optional)", &self.setup_server)
            .on_input(McMsg::SetupServerChanged)
            .padding([8, 12])
            .size(12.2)
            .style(move |_, _| dark_input(t));

        let save_btn = sticker_btn(
            text(if self.busy {
                "Saving..."
            } else {
                "Save & Connect"
            })
            .size(12.2)
            .font(BOLD_FONT)
            .color(t.on_accent),
            t.primary,
            t.accent_hi,
            t.rim,
            t.shadow,
            t.ring,
            2.0,
            18,
            7,
            2.5,
            t.on_accent,
            (!self.busy).then_some(McMsg::SetupSave),
        );

        let form = container(
            column![
                row![
                    sekai_diamond(8.5, t.accent_hi, t.ring),
                    text("Pterodactyl Panel Configuration")
                        .size(15.0)
                        .font(BOLD_FONT)
                        .color(t.ink),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                text("Panel URL")
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(t.ink_sub),
                url_in,
                text("Client API Key (ptlc_...)")
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(t.ink_sub),
                key_in,
                text("Server Identifier")
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(t.ink_sub),
                srv_in,
                Space::new().height(4.0),
                row![save_btn, Space::new().width(Length::Fill)],
            ]
            .spacing(8),
        )
        .padding([14, 18])
        .width(Length::FillPortion(1))
        .style(move |_| dark_card_style(t, 16.0, 2.0));

        let mut srv_list = column![].spacing(7).width(Length::Fill);
        if self.servers.is_empty() {
            srv_list = srv_list.push(
                text("No servers registered yet.")
                    .size(12.0)
                    .color(t.ink_sub),
            );
        } else {
            for sv in &self.servers {
                let active = sv.identifier == self.cfg.server_id;
                let id = sv.identifier.clone();
                let name = sv.name.clone();
                srv_list = srv_list.push(
                    button(
                        row![
                            column![
                                text(sv.name.as_str())
                                    .size(12.5)
                                    .font(BOLD_FONT)
                                    .color(if active { t.on_accent } else { t.ink }),
                                text(format!(
                                    "{} • {}:{} • {}",
                                    sv.identifier, sv.ip, sv.port, sv.node
                                ))
                                .size(10.5)
                                .font(MONO_FONT)
                                .color(if active {
                                    t.on_accent
                                } else {
                                    t.ink_sub
                                }),
                            ]
                            .spacing(2),
                            Space::new().width(Length::Fill),
                            text(if active { "AKTIF" } else { "Pilih" })
                                .size(11.0)
                                .font(BOLD_FONT)
                                .color(if active { t.on_accent } else { t.accent_hi }),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 12])
                    .width(Length::Fill)
                    .on_press(McMsg::SelectServer(id, name))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(if active {
                                v_grad(mix(t.ok, t.ring, 0.22), t.ok)
                            } else if hov {
                                Background::Color(t.surface_hover)
                            } else {
                                Background::Color(t.deep)
                            }),
                            border: Border {
                                color: if active {
                                    t.ring
                                } else {
                                    Color {
                                        a: 0.45,
                                        ..t.divider
                                    }
                                },
                                width: 1.6,
                                radius: 14.0.into(),
                            },
                            shadow: hard_shadow(t.shadow, 0.0, 1.5),
                            text_color: if active { t.on_accent } else { t.ink },
                            ..Default::default()
                        }
                    }),
                );
            }
        }

        let right = container(
            column![
                row![
                    sekai_diamond(8.5, t.ok, t.ring),
                    text("Server List").size(14.0).font(BOLD_FONT).color(t.ink),
                    Space::new().width(Length::Fill),
                    sticker_btn(
                        text("Refresh").size(11.0).font(BOLD_FONT).color(t.ink),
                        t.deep,
                        t.surface_hover,
                        t.rim,
                        t.shadow,
                        t.ring,
                        1.4,
                        10,
                        4,
                        1.5,
                        t.ink,
                        Some(McMsg::ServersRefresh),
                    ),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                scrollable(srv_list)
                    .width(Length::Fill)
                    .height(Length::Fill),
            ]
            .spacing(8),
        )
        .padding([14, 16])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| dark_card_style(t, 16.0, 2.0));

        row![form, right]
            .spacing(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // No snapshot renderer needed: UI stays 100% live native widgets at all times!
}

// --------------------- 3D Extruded Tablet Chassis Canvas ---------------------

struct TabletChassisCanvas<'a> {
    left: f32,
    top: f32,
    side_x: f32,
    side_y: f32,
    sheen: f32,
    rim: Color,
    accent: Color,
    deep: Color,
    danger: Color,
    cache: &'a canvas::Cache,
}

impl<'a, M> canvas::Program<M> for TabletChassisCanvas<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let geom = self.cache.draw(renderer, bounds.size(), |frame| {
            let x = self.left;
            let y = self.top;
            let w = TAB_W;
            let h = TAB_H;
            let r = 40.0;
            let wall_light = mix(self.rim, self.accent, 0.36);
            let wall_mid = mix(self.rim, self.deep, 0.48);
            let wall_dark = mix(self.deep, Color::BLACK, 0.35);
            let glass = self.deep;

            // Dynamic back drop shadow opposite the cursor lean
            let sh_x = x + self.side_x * 1.15 + 3.0;
            let sh_y = y + self.side_y * 1.15 + 14.0;
            for &(grow, alpha) in &[(12.0, 0.08), (5.0, 0.14)] {
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(sh_x - grow, sh_y - grow),
                        Size::new(w + grow * 2.0, h + grow * 2.0),
                        (r + grow).into(),
                    ),
                    Color::from_rgba(0.0, 0.0, 0.0, alpha),
                );
            }

            // Stacked 3D metallic teal side-wall slices (gives authentic thin-edge depth without warping UI!)
            let slices = 10usize;
            for i in 0..slices {
                let depth = (slices - i) as f32 / (slices as f32);
                let ox = self.side_x * depth;
                let oy = self.side_y * depth + 2.5 * depth;
                let c = if depth < 0.3 {
                    mix(wall_light, wall_mid, depth / 0.3)
                } else {
                    mix(wall_mid, wall_dark, ((depth - 0.3) / 0.7).min(1.0))
                };
                frame.fill(
                    &Path::rounded_rectangle(Point::new(x + ox, y + oy), Size::new(w, h), r.into()),
                    c,
                );
            }

            // Subtle top-edge volume rocker & power button peeking cleanly from the metallic rim
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x + 170.0 + self.side_x * 0.4, y - 5.0 + self.side_y * 0.4),
                    Size::new(92.0, 8.0),
                    4.0.into(),
                ),
                wall_light,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x + 286.0 + self.side_x * 0.4, y - 5.0 + self.side_y * 0.4),
                    Size::new(56.0, 8.0),
                    4.0.into(),
                ),
                self.danger,
            );

            // Front metallic rim + crisp highlight
            frame.fill(
                &Path::rounded_rectangle(Point::new(x, y), Size::new(w, h), r.into()),
                self.rim,
            );
            frame.stroke(
                &Path::rounded_rectangle(
                    Point::new(x + 1.5, y + 1.5),
                    Size::new(w - 3.0, h - 3.0),
                    (r - 1.5).into(),
                ),
                Stroke::default()
                    .with_color(mix(wall_light, Color::WHITE, 0.38))
                    .with_width(1.6),
            );

            // Subtle animated metallic sheen gliding across the top bezel during entrance/tab switch
            if (0.0..=1.15).contains(&self.sheen) {
                let sx = x + 36.0 + self.sheen * (w - 160.0);
                let sheen_col = Color {
                    a: 0.42 * (1.0 - (self.sheen - 0.55).abs().min(0.55) / 0.55),
                    ..mix(self.accent, Color::WHITE, 0.65)
                };
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(sx, y + 1.0),
                        Size::new(110.0, 4.5),
                        2.2.into(),
                    ),
                    sheen_col,
                );
            }

            // Obsidian glass bezel
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x + 6.0, y + 6.0),
                    Size::new(w - 12.0, h - 12.0),
                    (r - 6.0).into(),
                ),
                glass,
            );
            frame.stroke(
                &Path::rounded_rectangle(
                    Point::new(x + 12.0, y + 12.0),
                    Size::new(w - 24.0, h - 24.0),
                    (r - 12.0).into(),
                ),
                Stroke::default()
                    .with_color(Color {
                        a: 0.14,
                        ..self.rim
                    })
                    .with_width(1.2),
            );
        });
        vec![geom]
    }
}

// --------------------- Sparkline Canvas ---------------------

struct SparklineCanvas<'a> {
    cpu: &'a VecDeque<f32>,
    ram: &'a VecDeque<f32>,
    cpu_col: Color,
    ram_col: Color,
    grid_col: Color,
}

impl<'a, M> canvas::Program<M> for SparklineCanvas<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        for i in 0..=4 {
            let y = 8.0 + (h - 16.0) * (i as f32 / 4.0);
            let line = Path::line(Point::new(0.0, y), Point::new(w, y));
            frame.stroke(
                &line,
                Stroke::default().with_color(self.grid_col).with_width(1.0),
            );
        }
        let draw_series = |frame: &mut canvas::Frame, data: &VecDeque<f32>, col: Color| {
            if data.len() < 2 {
                return;
            }
            let step = w / ((MAX_HIST - 1) as f32);
            let offset = (MAX_HIST - data.len()) as f32 * step;
            let bot_y = 8.0 + (h - 16.0);
            let mut last_pt = Point::ORIGIN;
            let line_path = Path::new(|b| {
                for (i, v) in data.iter().enumerate() {
                    let x = offset + (i as f32) * step;
                    let y = 8.0 + (h - 16.0) * (1.0 - v.clamp(0.0, 1.0));
                    if i == 0 {
                        b.move_to(Point::new(x, y));
                    } else {
                        b.line_to(Point::new(x, y));
                    }
                    last_pt = Point::new(x, y);
                }
            });
            let area_path = Path::new(|b| {
                for (i, v) in data.iter().enumerate() {
                    let x = offset + (i as f32) * step;
                    let y = 8.0 + (h - 16.0) * (1.0 - v.clamp(0.0, 1.0));
                    if i == 0 {
                        b.move_to(Point::new(x, bot_y));
                        b.line_to(Point::new(x, y));
                    } else {
                        b.line_to(Point::new(x, y));
                    }
                }
                b.line_to(Point::new(last_pt.x, bot_y));
                b.close();
            });
            let fill = canvas::Gradient::Linear(
                canvas::gradient::Linear::new(Point::new(0.0, 8.0), Point::new(0.0, bot_y))
                    .add_stop(0.0, Color { a: 0.28, ..col })
                    .add_stop(1.0, Color { a: 0.02, ..col }),
            );
            frame.fill(&area_path, fill);
            frame.stroke(&line_path, Stroke::default().with_color(col).with_width(2.4));
            // Crisp live endpoint marker
            frame.fill(&Path::circle(last_pt, 4.6), Color::WHITE);
            frame.fill(&Path::circle(last_pt, 3.0), col);
        };
        draw_series(&mut frame, self.ram, self.ram_col);
        draw_series(&mut frame, self.cpu, self.cpu_col);
        for (pct, label) in [(0.0_f32, "100%"), (0.5, "50%"), (1.0, "0%")] {
            let y = 8.0 + (h - 16.0) * pct;
            frame.fill_text(canvas::Text {
                content: label.into(),
                position: Point::new(4.0, (y - 6.0).max(0.0)),
                color: Color { a: 0.65, ..self.grid_col },
                size: 8.5.into(),
                font: MED_FONT,
                ..Default::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

// --------------------- SekaiPop Sticker UI Helpers ---------------------

/// Signature SekaiPop double-ring pill wrapper (outer `sticker_border` + hard shadow + white cushion).
#[allow(clippy::too_many_arguments)]
fn sticker_wrap<'a, M: 'a>(
    inner: impl Into<Element<'a, M>>,
    fill: Background,
    rim: Color,
    shadow_col: Color,
    white: Color,
    ring_w: f32,
    pad_x: u16,
    pad_y: u16,
    shadow_y: f32,
) -> Element<'a, M> {
    let body = container(inner)
        .padding([pad_y, pad_x])
        .style(move |_| container::Style {
            background: Some(fill),
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
    container(body)
        .padding(ring_w)
        .style(move |_| container::Style {
            background: Some(Background::Color(white)),
            border: Border {
                color: rim,
                width: 2.2,
                radius: 999.0.into(),
            },
            shadow: hard_shadow(shadow_col, 0.0, shadow_y),
            ..Default::default()
        })
        .into()
}

#[allow(clippy::too_many_arguments)]
fn sticker_btn<'a, M: Clone + 'a>(
    inner: impl Into<Element<'a, M>>,
    bg: Color,
    hover_bg: Color,
    rim: Color,
    shadow_col: Color,
    white: Color,
    ring_w: f32,
    pad_x: u16,
    pad_y: u16,
    shadow_y: f32,
    text_col: Color,
    on_press: Option<M>,
) -> Element<'a, M> {
    let b = button(inner)
        .padding([pad_y, pad_x])
        .on_press_maybe(on_press)
        .style(move |_, st| {
            let (col, txt) = match st {
                button::Status::Disabled => (
                    mix(bg, white, 0.55),
                    Color {
                        a: 0.55,
                        ..text_col
                    },
                ),
                button::Status::Hovered | button::Status::Pressed => (hover_bg, text_col),
                _ => (bg, text_col),
            };
            button::Style {
                background: Some(Background::Color(col)),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                text_color: txt,
                ..Default::default()
            }
        });
    container(b)
        .padding(ring_w)
        .style(move |_| container::Style {
            background: Some(Background::Color(white)),
            border: Border {
                color: rim,
                width: 2.0,
                radius: 999.0.into(),
            },
            shadow: hard_shadow(shadow_col, 0.0, shadow_y),
            ..Default::default()
        })
        .into()
}

fn power_pill<'a>(
    label: &'static str,
    bg: Color,
    fg: Color,
    t: McTheme,
    sig: &'static str,
    enabled: bool,
) -> Element<'a, McMsg> {
    sticker_btn(
        text(label).size(11.5).font(BOLD_FONT).color(fg),
        bg,
        mix(bg, t.ring, 0.22),
        t.rim,
        t.shadow,
        t.ring,
        1.8,
        13,
        4,
        2.5,
        fg,
        enabled.then_some(McMsg::Power(sig)),
    )
}

fn ms<'a, M: 'a>(cp: &'static str, size: f32, color: Color) -> Element<'a, M> {
    text(cp)
        .font(MS_FONT)
        .size(size)
        .color(color)
        .line_height(1.0)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

fn hud_chip<'a>(label: &'static str, t: McTheme, msg: McMsg) -> Element<'a, McMsg> {
    button(text(label).size(10.8).font(BOLD_FONT).color(t.term_fg))
        .padding([3, 11])
        .on_press(msg)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(
                if matches!(st, button::Status::Hovered) {
                    Color {
                        a: 0.28,
                        ..t.primary
                    }
                } else {
                    Color { a: 0.08, ..t.ring }
                },
            )),
            border: Border {
                color: Color {
                    a: 0.45,
                    ..t.primary
                },
                width: 1.2,
                radius: 999.0.into(),
            },
            text_color: t.term_fg,
            ..Default::default()
        })
        .into()
}

fn quick_chip<'a>(label: &'static str, cmd: &'static str, t: McTheme) -> Element<'a, McMsg> {
    sticker_btn(
        text(label).size(11.0).font(BOLD_FONT).color(t.ink),
        t.deep,
        t.surface_hover,
        t.rim,
        t.shadow,
        t.ring,
        1.5,
        10,
        4,
        1.8,
        t.ink,
        Some(McMsg::QuickCmd(cmd)),
    )
}

fn stat_card<'a, M: 'a>(
    title: &'static str,
    val: String,
    sub: String,
    frac: f32,
    bar_col: Color,
    t: McTheme,
) -> Element<'a, M> {
    let mut c = column![
        row![
            sekai_diamond(7.5, bar_col, t.ring),
            text(title).size(10.5).font(BOLD_FONT).color(t.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        text(val).size(20.0).font(BOLD_FONT).color(t.ink),
        text(sub).size(11.0).font(MONO_FONT).color(bar_col),
    ]
    .spacing(3);
    if frac > 0.0 {
        c = c.push(sekai_slanted_gauge(
            frac * 100.0,
            mix(bar_col, t.ring, 0.24),
            bar_col,
            mix(t.surface_hover, t.ring, 0.14),
            t.rim,
            12.0,
        ));
    }
    container(sekai_glossy_tile(c.into(), [10, 13], t.sekai))
        .width(Length::FillPortion(1))
        .into()
}

fn kv_row<'a, M: 'a>(k: &'static str, v: &str, t: McTheme) -> Element<'a, M> {
    row![
        text(k)
            .size(11.5)
            .font(BOLD_FONT)
            .color(t.ink_sub)
            .width(Length::Fixed(92.0)),
        text(v.to_string()).size(11.5).font(MONO_FONT).color(t.ink),
    ]
    .spacing(6)
    .into()
}

fn console_line_color(line: &str, t: McTheme) -> Color {
    let l = line.to_ascii_lowercase();
    if l.contains("error")
        || l.contains("exception")
        || l.contains("severe")
        || l.contains("failed")
    {
        t.danger
    } else if l.contains("warn") || l.contains("left the game") {
        t.warn
    } else if l.contains("joined the game") || l.contains("done (") || l.contains("tps from") {
        t.ok
    } else if line.starts_with('>') || l.contains("issued server command") {
        t.accent_hi
    } else {
        t.term_fg
    }
}

fn pill_style(bg: Color, rim: Color, shadow_col: Color, bw: f32, sy: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: rim,
            width: bw,
            radius: 999.0.into(),
        },
        shadow: hard_shadow(shadow_col, 0.0, sy),
        ..Default::default()
    }
}

fn dark_card_style(t: McTheme, r: f32, sy: f32) -> container::Style {
    container::Style {
        background: Some(v_grad(mix(t.surface_tile, t.primary, 0.12), t.surface_tile)),
        border: Border {
            color: Color {
                a: 0.48,
                ..t.divider
            },
            width: 1.5,
            radius: r.into(),
        },
        shadow: hard_shadow(t.shadow, 0.0, sy),
        ..Default::default()
    }
}

fn dark_input(t: McTheme) -> text_input::Style {
    text_input::Style {
        background: Background::Color(t.term_bg),
        border: Border {
            color: Color {
                a: 0.55,
                ..t.divider
            },
            width: 1.6,
            radius: 999.0.into(),
        },
        icon: t.accent_hi,
        placeholder: t.ink_sub,
        value: t.ink,
        selection: Color {
            a: 0.35,
            ..t.primary
        },
    }
}

fn hard_shadow(color: Color, ox: f32, oy: f32) -> Shadow {
    Shadow {
        color,
        offset: Vector::new(ox, oy),
        blur_radius: 0.0,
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

fn compact(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = chars
            .into_iter()
            .take(max_chars.saturating_sub(1))
            .collect();
        out.push('…');
        out
    }
}

/// Reads plain UTF-8 text from the Wayland clipboard via `wl-paste` (works reliably inside
/// `iced_layershell` surfaces where winit's built-in clipboard backend is unavailable).
pub fn read_wayland_clipboard_text() -> Option<String> {
    let out = std::process::Command::new("wl-paste")
        .args(["--no-newline", "--type", "text/plain;charset=utf-8"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .or_else(|| {
            std::process::Command::new("wl-paste")
                .arg("--no-newline")
                .output()
                .ok()
                .filter(|o| o.status.success())
        })?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    if s.is_empty() { None } else { Some(s) }
}

impl McTabletState {
    pub fn apply_pasted_text(&mut self, raw: &str) {
        let cleaned = raw
            .replace("\r\n", " ")
            .replace(['\n', '\r'], " ")
            .trim()
            .to_string();
        if cleaned.is_empty() {
            return;
        }
        match self.tab {
            McTab::Console => self.cmd_input.push_str(&cleaned),
            McTab::Backups => self.backup_name.push_str(&cleaned),
            McTab::Setup => {
                if self.setup_url.trim().is_empty() && cleaned.starts_with("http") {
                    self.setup_url = cleaned;
                } else if self.setup_key.trim().is_empty() {
                    self.setup_key = cleaned;
                } else {
                    self.setup_server = cleaned;
                }
            }
            _ => {
                self.tab = McTab::Console;
                self.cmd_input.push_str(&cleaned);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pastes_sanitized_command_into_active_tab_input() {
        let mut st = McTabletState::new(false);
        st.tab = McTab::Console;
        st.cmd_input = "give @a ".into();
        st.apply_pasted_text("diamond\r\n64\n");
        assert_eq!(st.cmd_input, "give @a diamond 64");

        st.tab = McTab::Backups;
        st.apply_pasted_text("pre-boss-fight\n");
        assert_eq!(st.backup_name, "pre-boss-fight");
    }
}
