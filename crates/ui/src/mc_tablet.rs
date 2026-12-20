use crate::phone_math::{PhoneOrientation, PhonePose, TAB_H, TAB_W};
use crate::phone_renderer::{PhoneChassisCanvas, PhoneScreenShader};
use crate::phone_screen::{
    color_from_hex, draw_text_into, fill_rounded_rect, init_font_system, stroke_rounded_rect,
    text_color_from_hex,
};
use crate::ptero::{
    Backup, FileEntry, Job, JobResult, McTelemetry, PteroConfig, Refresh, Resources, Schedule,
    ServerInfo, Startup, StreamEvent, fmt_bytes, fmt_iso, fmt_uptime, load_config,
};
use crate::theme::hex_color;
use cosmic_text::{Align, FontSystem, SwashCache};
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::operation::snap_to;
use iced::widget::scrollable::RelativeOffset;
use iced::widget::{
    Id as WidgetId, Space, button, column, container, float, mouse_area, row, scrollable, shader,
    stack, text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Gradient, Length, Point, Radians, Rectangle,
    Shadow, Task, Vector,
};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;
use tiny_skia::Pixmap;
use wibu_proto::ThemePalette;

/// Full monitor height (`1080`) so the tablet slides cleanly up from below the bottom edge
/// and drops straight back beneath it with zero mid-air clipping.
pub const MC_LAYER_SZ: (u32, u32) = (1460, 1080);
/// Center vertically in the usable workspace below the 56px Top Bar: (56 + 1080)/2 - 1080/2 = +28.
const BASE_Y_OFF: f32 = 28.0;
const TAB_LEFT: f32 = (MC_LAYER_SZ.0 as f32 - TAB_W) * 0.5;
const TAB_REST_TOP: f32 = (MC_LAYER_SZ.1 as f32 - TAB_H) * 0.5 + BASE_Y_OFF;

const SLIDE_OFF_Y: f32 = 880.0;
const OPEN_SECS: f32 = 0.40;
const CLOSE_SECS: f32 = 0.28;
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

/// Theme tokens derived strictly from the live Wibu-Shell `ThemePalette`.
#[derive(Clone, Copy)]
struct McTheme {
    rim: Color,
    shadow: Color,
    deep: Color,
    primary: Color,
    on_primary: Color,
    accent_hi: Color,
    light: Color,
    screen_bg: Color,
    term_bg: Color,
    term_fg: Color,
    muted: Color,
    ok: Color,
    warn: Color,
    danger: Color,
    info: Color,
}

impl McTheme {
    fn from_palette(p: &ThemePalette) -> Self {
        let light = hex_color(&p.light_surface);
        let light_var = hex_color(&p.light_surface_var);
        let bg = hex_color(&p.bg);
        let deep = hex_color(&p.deep);
        let rim = hex_color(&p.sticker_border);
        Self {
            rim,
            shadow: hex_color(&p.sticker_shadow),
            deep,
            primary: hex_color(&p.primary),
            on_primary: hex_color(&p.on_primary),
            accent_hi: hex_color(&p.light_accent),
            light,
            screen_bg: mix(light_var, light, 0.42),
            term_bg: mix(bg, deep, 0.28),
            term_fg: mix(hex_color(&p.fg), light, 0.25),
            muted: mix(rim, light, 0.42),
            ok: hex_color(&p.green),
            warn: hex_color(&p.yellow),
            danger: hex_color(&p.red),
            info: hex_color(&p.tertiary),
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
    // 3D pose & bottom-edge slide animation
    pub pose: PhonePose,
    pub target_pose: PhonePose,
    pub x_shift: f32,
    pub target_x_shift: f32,
    pub y_lift: f32,
    pub tilt_y: f32,
    pub target_tilt_y: f32,
    open_pending: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    last_tick: Instant,
    flat_mode: bool,
    // Cached 3D snapshot texture (used ONLY when actually tilted in 3D!)
    font_system: FontSystem,
    swash_cache: SwashCache,
    pixels: Arc<Vec<u8>>,
    tex_gen: u64,
    tex_dirty: bool,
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
            pose: PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 },
            target_pose: PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 },
            x_shift: 0.0,
            target_x_shift: 0.0,
            y_lift: 0.0,
            tilt_y: 0.0,
            target_tilt_y: 0.0,
            open_pending: false,
            open_started: None,
            close_started: None,
            last_tick: Instant::now(),
            flat_mode,
            font_system: init_font_system(),
            swash_cache: SwashCache::new(),
            pixels: Arc::new(vec![0u8; (TAB_W as usize) * (TAB_H as usize) * 4]),
            tex_gen: 0,
            tex_dirty: true,
        };
        s.console
            .push_back("[MC Tablet] Menunggu koneksi WebSocket Wings...".into());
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
        self.pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
        self.target_pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
        self.x_shift = 0.0;
        self.target_x_shift = 0.0;
        self.tilt_y = 0.0;
        self.target_tilt_y = 0.0;
        self.last_tick = Instant::now();
        self.tex_dirty = true;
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
        self.pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
        self.target_pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
        self.x_shift = 0.0;
        self.target_x_shift = 0.0;
        self.tilt_y = 0.0;
        self.target_tilt_y = 0.0;
        self.close_started = Some(Instant::now());
        self.last_tick = Instant::now();
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    /// True ONLY when tilted in 3D perspective (NOT during open/close slide, so the real crisp
    /// native widget tree slides straight up/down with zero pop or flash!).
    pub fn is_tilted(&self) -> bool {
        self.pose.yaw.abs() >= 0.14
            || self.pose.pitch.abs() >= 0.14
            || self.pose.roll.abs() >= 0.14
    }

    pub fn is_direct(&self) -> bool {
        self.is_tilted()
    }

    pub fn is_flat_ready(&self) -> bool {
        !self.open_pending
            && self.open_started.is_none()
            && self.close_started.is_none()
            && !self.is_tilted()
    }

    pub fn has_active_animation(&self) -> bool {
        if self.open_pending || self.open_started.is_some() || self.close_started.is_some() {
            return true;
        }
        (self.target_pose.yaw - self.pose.yaw).abs() > 0.04
            || (self.target_pose.pitch - self.pose.pitch).abs() > 0.04
            || (self.target_pose.roll - self.pose.roll).abs() > 0.04
            || (self.target_x_shift - self.x_shift).abs() > 0.2
            || (self.target_tilt_y - self.tilt_y).abs() > 0.2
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
    pub fn step_animations(&mut self, now: Instant, palette: &ThemePalette) -> (bool, bool) {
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

        // Smooth bottom-edge spring entrance: rises straight up from below monitor edge.
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            // Damped ease-out back (plush subtle settle, never jerky)
            let k = 1.0 + 1.35 * inv.powi(3) + 0.35 * inv.powi(2);
            self.y_lift = (1.0 - k) * SLIDE_OFF_Y;
            if t >= 1.0 {
                self.open_started = None;
                self.y_lift = 0.0;
            }
            return (true, false);
        }

        // Smooth bottom-edge exit: sinks straight back beneath the bottom edge of the monitor.
        if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.35 + 0.65 * t);
            self.y_lift = k * (SLIDE_OFF_Y + 40.0);
            if t >= 1.0 {
                self.close_started = None;
                self.y_lift = SLIDE_OFF_Y;
                return (true, true);
            }
            return (true, false);
        }

        // Smooth 3D edge-tilt easing
        let lerp_k = 1.0 - (-dt * 12.0).exp();
        let before = (self.pose.yaw, self.pose.pitch, self.pose.roll, self.x_shift, self.tilt_y);
        self.pose.yaw += (self.target_pose.yaw - self.pose.yaw) * lerp_k;
        self.pose.pitch += (self.target_pose.pitch - self.pose.pitch) * lerp_k;
        self.pose.roll += (self.target_pose.roll - self.pose.roll) * lerp_k;
        self.x_shift += (self.target_x_shift - self.x_shift) * lerp_k;
        self.tilt_y += (self.target_tilt_y - self.tilt_y) * lerp_k;

        if self.target_pose.yaw == 0.0 && self.pose.yaw.abs() < 0.08 {
            self.pose.yaw = 0.0;
        }
        if self.target_pose.pitch == 0.0 && self.pose.pitch.abs() < 0.08 {
            self.pose.pitch = 0.0;
        }
        if self.target_pose.roll == 0.0 && self.pose.roll.abs() < 0.08 {
            self.pose.roll = 0.0;
        }
        if self.target_x_shift == 0.0 && self.x_shift.abs() < 0.25 {
            self.x_shift = 0.0;
        }
        if self.target_tilt_y == 0.0 && self.tilt_y.abs() < 0.25 {
            self.tilt_y = 0.0;
        }

        let after = (self.pose.yaw, self.pose.pitch, self.pose.roll, self.x_shift, self.tilt_y);
        let changed = (after.0 - before.0).abs() > 0.001
            || (after.1 - before.1).abs() > 0.001
            || (after.2 - before.2).abs() > 0.001
            || (after.3 - before.3).abs() > 0.01
            || (after.4 - before.4).abs() > 0.01;
        if changed && self.is_tilted() && self.tex_dirty {
            self.ensure_snapshot(palette);
        }
        (changed, false)
    }

    pub fn handle_cursor_moved(&mut self, pt: Point, _bounds: Rectangle, palette: &ThemePalette) {
        if !self.tilt_3d || self.flat_mode || self.open_started.is_some() || self.close_started.is_some() {
            return;
        }
        // Track cursor relative to the resting tablet rectangle so hovering the outer bezel tilts smoothly.
        let cx = TAB_LEFT + TAB_W * 0.5;
        let cy = TAB_REST_TOP + TAB_H * 0.5;
        let nx = ((pt.x - cx) / (TAB_W * 0.5)).clamp(-1.2, 1.2);
        let ny = ((pt.y - cy) / (TAB_H * 0.5)).clamp(-1.2, 1.2);
        // Only tilt outside the inner 88% interactive area (or outside tablet edge) so buttons never jump.
        let dz = |v: f32| -> f32 {
            let a = v.abs();
            if a <= 0.90 {
                0.0
            } else {
                ((a - 0.90) / 0.30).clamp(0.0, 1.0) * v.signum()
            }
        };
        let tx = dz(nx);
        let ty = dz(ny);
        let next_yaw = tx * 13.0;
        let next_pitch = -ty * 7.5;
        if (next_yaw.abs() > 0.1 || next_pitch.abs() > 0.1) && self.tex_dirty {
            self.ensure_snapshot(palette);
        }
        self.target_pose.yaw = next_yaw;
        self.target_pose.pitch = next_pitch;
        self.target_x_shift = tx * 10.0;
        self.target_tilt_y = ty * 6.0;
    }

    pub fn handle_cursor_exit(&mut self) {
        self.target_pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
        self.target_x_shift = 0.0;
        self.target_tilt_y = 0.0;
    }

    pub fn nudge_pose(&mut self, dyaw: f32, dpitch: f32, palette: &ThemePalette) {
        if self.tex_dirty {
            self.ensure_snapshot(palette);
        }
        self.target_pose.yaw = (self.target_pose.yaw + dyaw).clamp(-16.0, 16.0);
        self.target_pose.pitch = (self.target_pose.pitch + dpitch).clamp(-10.0, 10.0);
    }

    pub fn reset_pose(&mut self) {
        self.target_pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
        self.target_x_shift = 0.0;
        self.target_tilt_y = 0.0;
    }

    fn set_toast(&mut self, msg: impl Into<String>, is_err: bool) {
        self.toast = Some((msg.into(), is_err, Instant::now()));
    }

    pub fn apply_stream(&mut self, ev: StreamEvent, palette: &ThemePalette) -> bool {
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
                self.cpu_hist.push_back((self.res.cpu / cpu_max).clamp(0.0, 1.0));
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
        self.tex_dirty = true;
        if self.is_tilted() {
            self.ensure_snapshot(palette);
        }
        need_scroll
    }

    pub fn apply_job_result(&mut self, res: JobResult, palette: &ThemePalette) -> Vec<Job> {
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
                self.set_toast("Konfigurasi disimpan & terhubung", false);
                self.tab = McTab::Console;
                self.console.clear();
                self.console
                    .push_back("[MC Tablet] Menghubungkan ulang ke server baru...".into());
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
        self.tex_dirty = true;
        if self.is_tilted() {
            self.ensure_snapshot(palette);
        }
        follow_up
    }

    pub fn handle_msg(&mut self, msg: McMsg, palette: &ThemePalette) -> McOutcome {
        let out = match msg {
            McMsg::SetTab(tab) => {
                self.tab = tab;
                self.tex_dirty = true;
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
                self.tex_dirty = true;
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
                    self.set_toast(format!("Disalin: {addr}"), false);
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
                    self.set_toast("Klik Kill sekali lagi untuk paksa mati", true);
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
                self.tex_dirty = true;
                McOutcome::RunJob(Job::Command(cmd.to_string()))
            }
            McMsg::DayClear => {
                for cmd in ["time set day", "weather clear"] {
                    if self.console.len() >= MAX_CONSOLE_LINES {
                        self.console.pop_front();
                    }
                    self.console.push_back(format!("> {cmd}"));
                }
                self.tex_dirty = true;
                McOutcome::RunJobs(vec![
                    Job::Command("time set day".into()),
                    Job::Command("weather clear".into()),
                ])
            }
            McMsg::CmdInputChanged(v) => {
                self.cmd_input = v;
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
                    self.tex_dirty = true;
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
                self.tex_dirty = true;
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
                self.set_toast("Klik Restore lagi untuk konfirmasi", true);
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
                self.set_toast("Klik Hapus lagi untuk konfirmasi", true);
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
                    self.set_toast("Path file disalin", false);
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
        };
        if self.is_tilted() && self.tex_dirty {
            self.ensure_snapshot(palette);
        }
        out
    }

    pub fn scroll_console_to_bottom<M: 'static>() -> Task<M> {
        snap_to(WidgetId::new(CONSOLE_SCROLL_ID), RelativeOffset::END)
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
            _ => t.muted,
        }
    }

    // --------------------- Main view ---------------------

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        chassis_cache: &'a canvas::Cache,
    ) -> Element<'a, McMsg> {
        let t = McTheme::from_palette(palette);
        let cur_y = BASE_Y_OFF + self.y_lift + self.tilt_y;
        let slide_y = self.y_lift;
        let tilted = self.is_tilted();

        // Click outside the tablet frame closes cleanly.
        let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(McMsg::Close);

        let chassis = Canvas::new(PhoneChassisCanvas {
            orientation: PhoneOrientation::Tablet,
            pose: self.pose,
            x_shift: self.x_shift,
            y_lift: cur_y,
            peek_fraction: 1.0,
            center_vertical: true,
            moving: tilted,
            palette,
            cache: chassis_cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let tablet_layer: Element<'a, McMsg> = if tilted {
            let screen: Element<'a, crate::phone_renderer::PhoneUiEvent> =
                shader(PhoneScreenShader {
                    orientation: PhoneOrientation::Tablet,
                    pose: self.pose,
                    x_shift: self.x_shift,
                    y_lift: cur_y,
                    peek_fraction: 1.0,
                    center_vertical: true,
                    tex_gen: self.tex_gen,
                    pixels: Arc::clone(&self.pixels),
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
            stack![chassis, screen.map(|_| McMsg::Noop)]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            // Exact 1:1 native tablet face moving via GPU `float` translation at exact lockstep with chassis!
            let inner = container(self.view_screen_content(t))
                .width(TAB_W - 60.0) // 44 left camera bezel + 16 right bezel
                .height(TAB_H - 32.0) // 16 top + 16 bottom bezel
                .padding([11, 13])
                .style(move |_| container::Style {
                    background: Some(Background::Color(t.screen_bg)),
                    border: Border {
                        color: t.rim,
                        width: 2.2,
                        radius: 26.0.into(),
                    },
                    ..Default::default()
                });

            let cam_dot = container(
                container(Space::new())
                    .width(10.0)
                    .height(10.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(t.deep)),
                        border: Border {
                            color: t.primary,
                            width: 1.8,
                            radius: 5.0.into(),
                        },
                        ..Default::default()
                    }),
            )
            .width(20.0)
            .height(20.0)
            .center_x(20.0)
            .center_y(20.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(t.term_bg)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.24),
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

            let floating_face = float(resting).translate(move |_, _| Vector::new(0.0, slide_y));

            stack![backdrop, chassis, floating_face]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };

        mouse_area(tablet_layer)
            .on_move(McMsg::TiltMove)
            .on_exit(McMsg::TiltExit)
            .into()
    }

    fn view_screen_content<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        let mut col = column![self.view_header(t), self.view_status_power_strip(t)]
            .spacing(8)
            .width(Length::Fill)
            .height(Length::Fill);

        if self.game_hud && self.tab != McTab::Setup {
            col = col.push(self.view_game_hud(t));
        }

        let body: Element<'a, McMsg> = match self.tab {
            McTab::Console => self.view_console(t),
            McTab::Stats => self.view_stats(t),
            McTab::Files => self.view_files(t),
            McTab::Backups => self.view_backups(t),
            McTab::Control => self.view_control(t),
            McTab::Setup => self.view_setup(t),
        };
        col = col.push(container(body).width(Length::Fill).height(Length::Fill));

        if let Some((msg, is_err, _)) = &self.toast {
            let bg = if *is_err { t.danger } else { t.ok };
            let toast_pill = sticker_wrap(
                text(msg.as_str()).size(12.0).font(BOLD_FONT).color(t.deep),
                v_grad(mix(bg, t.light, 0.35), bg),
                t.rim,
                t.shadow,
                t.light,
                2.0,
                12,
                4,
                2.0,
            );
            let overlay = container(toast_pill)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 6.0,
                    left: 0.0,
                });
            return stack![col, overlay]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        col.into()
    }

    // --------------------- Header Sticker Pills ---------------------

    fn view_header<'a>(&'a self, t: McTheme) -> Element<'a, McMsg> {
        // Authentic SekaiPop hero badge with thick white ring + sticker border + hard shadow
        let title_badge = sticker_wrap(
            row![
                ms("\u{e875}", 16.0, t.on_primary),
                text("MC TABLET").size(13.5).font(BOLD_FONT).color(t.on_primary),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            v_grad(t.accent_hi, t.primary),
            t.rim,
            t.shadow,
            t.light,
            2.4,
            12,
            4,
            3.0,
        );

        let st_col = self.state_color(t);
        let st_text = format!("{} • {}", compact(&self.display_name(), 22), self.state_label());
        let status_pill = sticker_wrap(
            row![
                dot(st_col, 8.5),
                text(st_text).size(11.5).font(BOLD_FONT).color(t.on_primary),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            Background::Color(t.light),
            t.rim,
            t.shadow,
            t.light,
            0.0,
            11,
            5,
            2.5,
        );

        let addr_pill = sticker_btn(
            row![
                ms("\u{e14d}", 13.0, t.rim),
                text(self.display_address())
                    .size(11.0)
                    .font(MED_FONT)
                    .color(t.on_primary),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
            t.light,
            mix(t.primary, t.light, 0.72),
            t.rim,
            t.shadow,
            t.light,
            0.0,
            10,
            5,
            2.5,
            McMsg::CopyAddress,
        );

        // Dark deep segmented tab container with white outer ring (matches Top Bar!)
        let mut tabs_row = row![].spacing(2).align_y(Alignment::Center);
        for tab in McTab::ALL {
            let active = self.tab == tab;
            let btn = button(
                text(tab.label())
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(if active { t.on_primary } else { mix(t.light, t.primary, 0.25) }),
            )
            .padding([4, 10])
            .on_press(McMsg::SetTab(tab))
            .style(move |_, st| {
                let bg = if active {
                    v_grad(t.accent_hi, t.primary)
                } else if matches!(st, button::Status::Hovered) {
                    Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14))
                } else {
                    Background::Color(Color::TRANSPARENT)
                };
                button::Style {
                    background: Some(bg),
                    border: Border {
                        color: if active { t.light } else { Color::TRANSPARENT },
                        width: if active { 1.4 } else { 0.0 },
                        radius: 999.0.into(),
                    },
                    text_color: t.light,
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
            t.light,
            2.2,
            4,
            2,
            3.0,
        );

        let hud_btn = sticker_btn(
            text("HUD")
                .size(11.0)
                .font(BOLD_FONT)
                .color(if self.game_hud { t.on_primary } else { t.rim }),
            if self.game_hud { t.primary } else { t.light },
            if self.game_hud { t.accent_hi } else { mix(t.primary, t.light, 0.72) },
            t.rim,
            t.shadow,
            t.light,
            if self.game_hud { 1.8 } else { 0.0 },
            10,
            4,
            2.5,
            McMsg::ToggleHud,
        );

        let d3_btn = sticker_btn(
            text("3D")
                .size(11.0)
                .font(BOLD_FONT)
                .color(if self.tilt_3d { t.on_primary } else { t.rim }),
            if self.tilt_3d { t.primary } else { t.light },
            if self.tilt_3d { t.accent_hi } else { mix(t.primary, t.light, 0.72) },
            t.rim,
            t.shadow,
            t.light,
            if self.tilt_3d { 1.8 } else { 0.0 },
            10,
            4,
            2.5,
            McMsg::Toggle3d,
        );

        let close_btn = sticker_btn(
            ms("\u{e5cd}", 15.0, t.on_primary),
            t.light,
            mix(t.danger, t.light, 0.45),
            t.rim,
            t.shadow,
            t.light,
            0.0,
            7,
            5,
            2.5,
            McMsg::Close,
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
                dot(ws_col, 8.0),
                text(ws_txt).size(11.0).font(BOLD_FONT).color(t.on_primary),
                text(format!("CPU {:.1}% / {}%", self.res.cpu, cpu_limit))
                    .size(11.2)
                    .font(MONO_FONT)
                    .color(t.on_primary),
                text(format!(
                    "RAM {} / {}",
                    fmt_bytes(self.res.memory_bytes),
                    fmt_bytes(mem_limit)
                ))
                .size(11.2)
                .font(MONO_FONT)
                .color(t.on_primary),
                text(format!("{}/{} ply", self.telemetry.online, self.telemetry.max))
                    .size(11.2)
                    .font(MONO_FONT)
                    .color(t.rim),
                text(format!("UP {}", fmt_uptime(self.res.uptime_ms)))
                    .size(11.2)
                    .font(MONO_FONT)
                    .color(t.on_primary),
                Space::new().width(Length::Fill),
                text(if self.server.node.is_empty() {
                    "-".into()
                } else {
                    format!("Node: {}", self.server.node)
                })
                .size(11.0)
                .font(MED_FONT)
                .color(t.muted),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([7, 14])
        .width(Length::Fill)
        .style(move |_| card_style(t.light, t.rim, t.shadow, 999.0, 2.0));

        let kill_armed = self.confirm_kill.is_some();
        let start_btn = power_pill("Start", t.light, t.on_primary, t, "start");
        let restart_btn = power_pill("Restart", t.primary, t.on_primary, t, "restart");
        let stop_btn = power_pill("Stop", t.warn, t.deep, t, "stop");
        let kill_btn = power_pill(
            if kill_armed { "Yakin?" } else { "Kill" },
            if kill_armed {
                mix(t.danger, Color::from_rgb8(0xb9, 0x1c, 0x1c), 0.55)
            } else {
                t.danger
            },
            if kill_armed { t.light } else { t.deep },
            t,
            "kill",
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

        let world_lbl = format!("WORLD: {} • {}", self.telemetry.world_time, self.telemetry.weather);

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
            text(format!("TPS {tps:.1}")).size(11.2).font(MONO_FONT).color(tps_col),
            hud_gauge(tps_frac, tps_col, 84.0),
            text("•").size(11.0).color(t.primary),
            text(format!("LOAD {load_pct:.0}%"))
                .size(11.2)
                .font(MONO_FONT)
                .color(t.info),
            hud_gauge(load_frac, load_col, 84.0),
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
        .padding(2.0)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.light)),
            border: Border {
                color: t.rim,
                width: 2.2,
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
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(t.term_bg)),
            border: Border {
                color: t.rim,
                width: 2.2,
                radius: 16.0.into(),
            },
            shadow: hard_shadow(t.shadow, 0.0, 2.5),
            ..Default::default()
        });

        let quick_row = row![
            text("Quick:").size(11.5).font(BOLD_FONT).color(t.on_primary),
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
                .color(if self.auto_scroll { t.on_primary } else { t.muted }),
                if self.auto_scroll { mix(t.primary, t.light, 0.55) } else { t.light },
                t.accent_hi,
                t.rim,
                t.shadow,
                t.light,
                0.0,
                10,
                4,
                2.0,
                McMsg::ToggleAutoScroll,
            ),
            sticker_btn(
                text("Clear").size(11.0).font(BOLD_FONT).color(t.on_primary),
                t.light,
                mix(t.danger, t.light, 0.55),
                t.rim,
                t.shadow,
                t.light,
                0.0,
                10,
                4,
                2.0,
                McMsg::ClearConsole,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let input = text_input("Ketik command Minecraft (tanpa '/') lalu Enter...", &self.cmd_input)
            .on_input(McMsg::CmdInputChanged)
            .on_submit(McMsg::CmdSubmit)
            .font(MONO_FONT)
            .size(12.2)
            .padding([8, 12])
            .style(move |_, _| text_input::Style {
                background: Background::Color(t.term_bg),
                border: Border {
                    color: t.rim,
                    width: 2.0,
                    radius: 12.0.into(),
                },
                icon: t.primary,
                placeholder: mix(t.term_fg, t.term_bg, 0.52),
                value: t.term_fg,
                selection: Color { a: 0.35, ..t.primary },
            });

        let send_btn = sticker_btn(
            row![
                text("Kirim").size(12.0).font(BOLD_FONT).color(t.on_primary),
                ms("\u{e163}", 14.0, t.on_primary),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            t.primary,
            t.accent_hi,
            t.rim,
            t.shadow,
            t.light,
            2.0,
            16,
            6,
            2.5,
            McMsg::CmdSubmit,
        );

        let prompt_bar = row![
            text(">").size(13.5).font(BOLD_FONT).color(t.rim),
            input,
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
            stat_card("CPU LOAD", format!("{:.1}%", self.res.cpu), format!("Batas {cpu_limit:.0}%"), cpu_frac, t.primary, t),
            stat_card("MEMORY", fmt_bytes(self.res.memory_bytes), format!("Dari {}", fmt_bytes(mem_limit)), ram_frac, t.info, t),
            stat_card(
                "STORAGE",
                fmt_bytes(self.res.disk_bytes),
                if self.server.disk_limit_mb > 0 {
                    format!("Dari {}", fmt_bytes(disk_limit))
                } else {
                    "Tanpa batas".into()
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

        let chart = container(
            column![
                row![
                    text("Live Telemetry (60 sampel WS)")
                        .size(12.5)
                        .font(BOLD_FONT)
                        .color(t.on_primary),
                    Space::new().width(Length::Fill),
                    dot(t.primary, 8.0),
                    text("CPU").size(11.0).font(BOLD_FONT).color(t.on_primary),
                    dot(t.info, 8.0),
                    text("RAM").size(11.0).font(BOLD_FONT).color(t.on_primary),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
                Canvas::new(SparklineCanvas {
                    cpu: &self.cpu_hist,
                    ram: &self.ram_hist,
                    cpu_col: t.rim,
                    ram_col: t.info,
                    grid_col: Color { a: 0.14, ..t.rim },
                })
                .width(Length::Fill)
                .height(Length::Fixed(140.0)),
            ]
            .spacing(6),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(move |_| card_style(t.light, t.rim, t.shadow, 16.0, 2.0));

        let info_card = container(
            column![
                text("Info Server").size(13.0).font(BOLD_FONT).color(t.on_primary),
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
        .style(move |_| card_style(t.light, t.rim, t.shadow, 16.0, 2.0));

        let mut players_wrap = column![].spacing(6);
        if self.telemetry.players.is_empty() {
            players_wrap = players_wrap.push(
                text("Belum ada daftar player terdeteksi. Klik Cek Players.")
                    .size(11.5)
                    .color(t.muted),
            );
        } else {
            for chunk in self.telemetry.players.chunks(4) {
                let mut r = row![].spacing(6);
                for p in chunk {
                    r = r.push(
                        container(text(p.as_str()).size(11.5).font(BOLD_FONT).color(t.on_primary))
                            .padding([4, 10])
                            .style(move |_| pill_style(mix(t.primary, t.light, 0.55), t.rim, t.shadow, 1.5, 1.0)),
                    );
                }
                players_wrap = players_wrap.push(r);
            }
        }

        let players_card = container(
            column![
                row![
                    text(format!(
                        "Players Online ({}/{})",
                        self.telemetry.online, self.telemetry.max
                    ))
                    .size(13.0)
                    .font(BOLD_FONT)
                    .color(t.on_primary),
                    Space::new().width(Length::Fill),
                    sticker_btn(
                        text("Cek Players").size(11.0).font(BOLD_FONT).color(t.on_primary),
                        t.primary,
                        t.accent_hi,
                        t.rim,
                        t.shadow,
                        t.light,
                        0.0,
                        10,
                        4,
                        1.5,
                        McMsg::QuickCmd("list"),
                    ),
                ]
                .align_y(Alignment::Center),
                players_wrap,
            ]
            .spacing(8),
        )
        .padding([10, 14])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(t.light, t.rim, t.shadow, 16.0, 2.0));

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
                    ms("\u{e5c4}", 14.0, t.on_primary),
                    text("Up").size(11.5).font(BOLD_FONT).color(t.on_primary),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
                t.light,
                mix(t.primary, t.light, 0.65),
                t.rim,
                t.shadow,
                t.light,
                0.0,
                10,
                4,
                1.8,
                McMsg::FileUpDir,
            ),
            container(
                text(self.cur_dir.as_str())
                    .size(12.0)
                    .font(MONO_FONT)
                    .color(t.on_primary),
            )
            .padding([6, 12])
            .width(Length::Fill)
            .style(move |_| card_style(t.light, t.rim, t.shadow, 999.0, 1.5)),
            sticker_btn(
                text("Refresh").size(11.5).font(BOLD_FONT).color(t.on_primary),
                t.primary,
                t.accent_hi,
                t.rim,
                t.shadow,
                t.light,
                0.0,
                12,
                4,
                1.8,
                McMsg::FileOpenDir(self.cur_dir.clone()),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut list_col = column![].spacing(4).width(Length::Fill);
        if self.files_loading {
            list_col = list_col.push(text("Memuat daftar file...").size(12.0).color(t.muted));
        } else if self.files.is_empty() {
            list_col = list_col.push(text("Folder kosong.").size(12.0).color(t.muted));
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
                let icon_col = if is_file { t.muted } else { t.rim };
                let row_btn = button(
                    row![
                        ms(icon_cp, 16.0, icon_col),
                        text(f.name.as_str()).size(11.8).font(MONO_FONT).color(t.on_primary),
                        Space::new().width(Length::Fill),
                        text(if is_file { fmt_bytes(f.size) } else { "DIR".into() })
                            .size(10.5)
                            .font(MONO_FONT)
                            .color(t.muted),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .width(Length::Fill)
                .on_press(msg)
                .style(move |_, st| {
                    let bg = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                        mix(t.primary, t.light, 0.65)
                    } else {
                        t.light
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            color: Color { a: 0.25, ..t.rim },
                            width: 1.0,
                            radius: 10.0.into(),
                        },
                        text_color: t.on_primary,
                        ..Default::default()
                    }
                });
                list_col = list_col.push(row_btn);
            }
        }

        let left_pane = container(scrollable(list_col).width(Length::Fill).height(Length::Fill))
            .padding([8, 8])
            .width(Length::FillPortion(2))
            .height(Length::Fill)
            .style(move |_| card_style(t.light, t.rim, t.shadow, 16.0, 2.0));

        let viewer_body: Element<'a, McMsg> = if self.open_file_path.is_empty() {
            container(
                text("Pilih file teks di kiri untuk melihat isinya.")
                    .size(12.2)
                    .color(mix(t.term_fg, t.term_bg, 0.45)),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if self.open_file_binary {
            container(
                text("File biner — tidak dapat ditampilkan sebagai teks.")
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
                .color(t.on_primary),
                Space::new().width(Length::Fill),
                sticker_btn(
                    text("Copy Path").size(10.5).font(BOLD_FONT).color(t.on_primary),
                    t.light,
                    mix(t.primary, t.light, 0.65),
                    t.rim,
                    t.shadow,
                    t.light,
                    0.0,
                    9,
                    3,
                    1.0,
                    McMsg::FileCopyPath,
                ),
            ]
            .align_y(Alignment::Center),
            container(viewer_body)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(t.term_bg)),
                    border: Border {
                        color: t.rim,
                        width: 2.0,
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
            "Nama backup (opsional, misal: sebelum-update-plugin)",
            &self.backup_name,
        )
        .on_input(McMsg::BackupNameChanged)
        .on_submit(McMsg::BackupCreate)
        .font(MED_FONT)
        .size(12.2)
        .padding([8, 14])
        .style(move |_, _| light_input(t));

        let create_btn = sticker_btn(
            text("Buat Backup").size(12.0).font(BOLD_FONT).color(t.on_primary),
            t.primary,
            t.accent_hi,
            t.rim,
            t.shadow,
            t.light,
            2.0,
            16,
            6,
            2.5,
            McMsg::BackupCreate,
        );

        let refresh_btn = sticker_btn(
            text("Refresh").size(12.0).font(BOLD_FONT).color(t.on_primary),
            t.light,
            mix(t.primary, t.light, 0.65),
            t.rim,
            t.shadow,
            t.light,
            0.0,
            14,
            6,
            2.5,
            McMsg::BackupRefresh,
        );

        let create_bar = row![name_input, create_btn, refresh_btn]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let mut list = column![].spacing(7).width(Length::Fill);
        if self.backups_loading && self.backups.is_empty() {
            list = list.push(text("Memuat daftar backup...").size(12.5).color(t.muted));
        } else if self.backups.is_empty() {
            list = list.push(text("Belum ada backup di server ini.").size(12.5).color(t.muted));
        } else {
            for b in &self.backups {
                let ok = b.is_successful;
                let badge_bg = if ok { mix(t.ok, t.light, 0.35) } else { mix(t.warn, t.light, 0.35) };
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

                let icon_box = container(ms("\u{e149}", 17.0, t.on_primary))
                    .width(34.0)
                    .height(34.0)
                    .center_x(34.0)
                    .center_y(34.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(badge_bg)),
                        border: Border {
                            color: t.rim,
                            width: 1.6,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    });

                let meta = format!("{}  •  {}", fmt_iso(&b.created_at), fmt_bytes(b.bytes));
                let badge = container(text(badge_txt).size(10.5).font(BOLD_FONT).color(t.on_primary))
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
                    ms(if b.is_locked { "\u{e897}" } else { "\u{e898}" }, 14.0, t.on_primary),
                    if b.is_locked { mix(t.warn, t.light, 0.3) } else { t.light },
                    mix(t.primary, t.light, 0.65),
                    t.rim,
                    t.shadow,
                    t.light,
                    0.0,
                    7,
                    4,
                    1.0,
                    McMsg::BackupLock(uuid.clone()),
                ));
                if ok {
                    actions = actions.push(sticker_btn(
                        ms("\u{f090}", 14.0, t.on_primary),
                        t.light,
                        mix(t.primary, t.light, 0.65),
                        t.rim,
                        t.shadow,
                        t.light,
                        0.0,
                        7,
                        4,
                        1.0,
                        McMsg::BackupDownload(uuid.clone()),
                    ));
                    actions = actions.push(sticker_btn(
                        text(if restore_armed { "Yakin?" } else { "Restore" })
                            .size(10.5)
                            .font(BOLD_FONT)
                            .color(t.on_primary),
                        if restore_armed { t.warn } else { mix(t.info, t.light, 0.4) },
                        t.info,
                        t.rim,
                        t.shadow,
                        t.light,
                        0.0,
                        9,
                        4,
                        1.0,
                        McMsg::BackupRestore(uuid.clone()),
                    ));
                }
                if !b.is_locked {
                    actions = actions.push(sticker_btn(
                        text(if delete_armed { "Yakin?" } else { "Hapus" })
                            .size(10.5)
                            .font(BOLD_FONT)
                            .color(if delete_armed { t.light } else { t.on_primary }),
                        if delete_armed {
                            mix(t.danger, Color::from_rgb8(0xb9, 0x1c, 0x1c), 0.55)
                        } else {
                            mix(t.danger, t.light, 0.42)
                        },
                        t.danger,
                        t.rim,
                        t.shadow,
                        t.light,
                        0.0,
                        9,
                        4,
                        1.0,
                        McMsg::BackupDelete(uuid),
                    ));
                }

                let card = container(
                    row![
                        icon_box,
                        column![
                            text(b.name.as_str()).size(12.5).font(BOLD_FONT).color(t.on_primary),
                            text(meta).size(11.0).font(MONO_FONT).color(t.muted),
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
                .style(move |_| card_style(t.light, t.rim, t.shadow, 14.0, 1.5));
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
            background: Some(Background::Color(Color { a: 0.55, ..t.light })),
            border: Border {
                color: t.rim,
                width: 2.0,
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
            sched_col = sched_col.push(text("Tidak ada schedule terdaftar.").size(12.0).color(t.muted));
        } else {
            for sc in &self.schedules {
                let badge = if sc.is_processing {
                    "PROSES"
                } else if sc.is_active {
                    "AKTIF"
                } else {
                    "OFF"
                };
                let b_col = if sc.is_active { t.rim } else { t.muted };
                let tasks_txt = if sc.tasks.is_empty() {
                    "-".into()
                } else {
                    sc.tasks.join(" → ")
                };
                sched_col = sched_col.push(
                    container(
                        column![
                            row![
                                text(sc.name.as_str()).size(12.5).font(BOLD_FONT).color(t.on_primary),
                                Space::new().width(Length::Fill),
                                text(badge).size(10.0).font(BOLD_FONT).color(b_col),
                                sticker_btn(
                                    text("Run").size(10.5).font(BOLD_FONT).color(t.on_primary),
                                    t.primary,
                                    t.accent_hi,
                                    t.rim,
                                    t.shadow,
                                    t.light,
                                    0.0,
                                    10,
                                    3,
                                    1.0,
                                    McMsg::ScheduleRun(sc.id),
                                ),
                            ]
                            .spacing(7)
                            .align_y(Alignment::Center),
                            text(format!("Cron: {}  •  Next: {}", sc.cron, fmt_iso(&sc.next_run_at)))
                                .size(10.5)
                                .font(MONO_FONT)
                                .color(t.muted),
                            text(tasks_txt).size(10.5).font(MONO_FONT).color(t.on_primary),
                        ]
                        .spacing(3),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(move |_| card_style(t.light, t.rim, t.shadow, 14.0, 1.5)),
                );
            }
        }

        let left = container(
            column![
                row![
                    text("Schedules").size(13.0).font(BOLD_FONT).color(t.on_primary),
                    Space::new().width(Length::Fill),
                    sticker_btn(
                        text("Refresh").size(10.5).font(BOLD_FONT).color(t.on_primary),
                        t.light,
                        mix(t.primary, t.light, 0.65),
                        t.rim,
                        t.shadow,
                        t.light,
                        0.0,
                        10,
                        3,
                        1.0,
                        McMsg::ScheduleRefresh,
                    ),
                ]
                .align_y(Alignment::Center),
                scrollable(sched_col).width(Length::Fill).height(Length::Fill),
            ]
            .spacing(8),
        )
        .padding([10, 12])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(Color { a: 0.72, ..t.light }, t.rim, t.shadow, 16.0, 2.0));

        let mut vars_col = column![].spacing(6).width(Length::Fill);
        for v in &self.startup.vars {
            vars_col = vars_col.push(
                container(
                    column![
                        row![
                            text(v.name.as_str()).size(11.5).font(BOLD_FONT).color(t.on_primary),
                            Space::new().width(Length::Fill),
                            text(v.env_variable.as_str())
                                .size(10.0)
                                .font(MONO_FONT)
                                .color(t.rim),
                        ],
                        text(v.server_value.as_str())
                            .size(11.0)
                            .font(MONO_FONT)
                            .color(t.muted),
                    ]
                    .spacing(2),
                )
                .padding([7, 10])
                .width(Length::Fill)
                .style(move |_| card_style(t.light, t.rim, t.shadow, 12.0, 1.5)),
            );
        }

        let right = container(
            column![
                row![
                    text("Startup Command & Vars")
                        .size(13.0)
                        .font(BOLD_FONT)
                        .color(t.on_primary),
                    Space::new().width(Length::Fill),
                    sticker_btn(
                        text("Refresh").size(10.5).font(BOLD_FONT).color(t.on_primary),
                        t.light,
                        mix(t.primary, t.light, 0.65),
                        t.rim,
                        t.shadow,
                        t.light,
                        0.0,
                        10,
                        3,
                        1.0,
                        McMsg::StartupRefresh,
                    ),
                ]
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
                        color: t.rim,
                        width: 1.6,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }),
                scrollable(vars_col).width(Length::Fill).height(Length::Fill),
            ]
            .spacing(8),
        )
        .padding([10, 12])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(Color { a: 0.72, ..t.light }, t.rim, t.shadow, 16.0, 2.0));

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
            .style(move |_, _| light_input(t));

        let key_hint = if self.cfg.has_credentials() {
            format!("Kosongkan untuk pakai key tersimpan ({})", self.cfg.masked_key())
        } else {
            "ptlc_xxxxxxxxxxxxxxxx...".into()
        };
        let key_in = text_input(&key_hint, &self.setup_key)
            .on_input(McMsg::SetupKeyChanged)
            .secure(true)
            .padding([8, 12])
            .size(12.2)
            .style(move |_, _| light_input(t));

        let srv_in = text_input("ID server (opsional)", &self.setup_server)
            .on_input(McMsg::SetupServerChanged)
            .padding([8, 12])
            .size(12.2)
            .style(move |_, _| light_input(t));

        let save_btn = sticker_btn(
            text(if self.busy {
                "Menyimpan..."
            } else {
                "Simpan & Hubungkan"
            })
            .size(12.2)
            .font(BOLD_FONT)
            .color(t.on_primary),
            t.primary,
            t.accent_hi,
            t.rim,
            t.shadow,
            t.light,
            2.2,
            18,
            7,
            2.5,
            McMsg::SetupSave,
        );

        let form = container(
            column![
                text("Konfigurasi Panel Pterodactyl")
                    .size(15.0)
                    .font(BOLD_FONT)
                    .color(t.on_primary),
                text("Panel URL").size(11.5).font(BOLD_FONT).color(t.on_primary),
                url_in,
                text("Client API Key (ptlc_...)")
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(t.on_primary),
                key_in,
                text("Server Identifier")
                    .size(11.5)
                    .font(BOLD_FONT)
                    .color(t.on_primary),
                srv_in,
                Space::new().height(4.0),
                row![save_btn, Space::new().width(Length::Fill)],
            ]
            .spacing(8),
        )
        .padding([14, 18])
        .width(Length::FillPortion(1))
        .style(move |_| card_style(t.light, t.rim, t.shadow, 16.0, 2.0));

        let mut srv_list = column![].spacing(7).width(Length::Fill);
        if self.servers.is_empty() {
            srv_list = srv_list.push(text("Belum ada daftar server.").size(12.0).color(t.muted));
        } else {
            for sv in &self.servers {
                let active = sv.identifier == self.cfg.server_id;
                let id = sv.identifier.clone();
                let name = sv.name.clone();
                srv_list = srv_list.push(
                    button(
                        row![
                            column![
                                text(sv.name.as_str()).size(12.5).font(BOLD_FONT).color(t.on_primary),
                                text(format!(
                                    "{} • {}:{} • {}",
                                    sv.identifier, sv.ip, sv.port, sv.node
                                ))
                                .size(10.5)
                                .font(MONO_FONT)
                                .color(t.muted),
                            ]
                            .spacing(2),
                            Space::new().width(Length::Fill),
                            text(if active { "AKTIF" } else { "Pilih" })
                                .size(11.0)
                                .font(BOLD_FONT)
                                .color(if active { t.rim } else { t.on_primary }),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 12])
                    .width(Length::Fill)
                    .on_press(McMsg::SelectServer(id, name))
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(if active {
                            mix(t.ok, t.light, 0.4)
                        } else {
                            t.light
                        })),
                        border: Border {
                            color: t.rim,
                            width: 1.8,
                            radius: 14.0.into(),
                        },
                        shadow: hard_shadow(t.shadow, 0.0, 1.5),
                        text_color: t.on_primary,
                        ..Default::default()
                    }),
                );
            }
        }

        let right = container(
            column![
                row![
                    text("Daftar Server").size(14.0).font(BOLD_FONT).color(t.on_primary),
                    Space::new().width(Length::Fill),
                    sticker_btn(
                        text("Refresh").size(11.0).font(BOLD_FONT).color(t.on_primary),
                        t.light,
                        mix(t.primary, t.light, 0.65),
                        t.rim,
                        t.shadow,
                        t.light,
                        0.0,
                        10,
                        4,
                        1.5,
                        McMsg::ServersRefresh,
                    ),
                ]
                .align_y(Alignment::Center),
                scrollable(srv_list).width(Length::Fill).height(Length::Fill),
            ]
            .spacing(8),
        )
        .padding([14, 16])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(Color { a: 0.72, ..t.light }, t.rim, t.shadow, 16.0, 2.0));

        row![form, right]
            .spacing(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // --------------------- Theme-Matched 3D Tilt Snapshot ---------------------

    fn ensure_snapshot(&mut self, palette: &ThemePalette) {
        if !self.tex_dirty {
            return;
        }
        self.tex_dirty = false;
        let Some(mut pm) = Pixmap::new(TAB_W as u32, TAB_H as u32) else {
            return;
        };
        let bg = color_from_hex(&palette.light_surface_var, (218, 229, 227), 255);
        let white = color_from_hex(&palette.light_surface, (255, 255, 255), 255);
        let rim = color_from_hex(&palette.sticker_border, (0, 80, 79), 255);
        let primary = color_from_hex(&palette.primary, (128, 213, 211), 255);
        let deep = color_from_hex(&palette.deep, (0, 45, 44), 255);
        let term = color_from_hex(&palette.bg, (9, 15, 15), 255);
        let yellow = color_from_hex(&palette.yellow, (226, 235, 152), 255);
        let danger = color_from_hex(&palette.red, (236, 141, 199), 255);
        let dark_txt = text_color_from_hex(&palette.on_primary, (0, 55, 54), 255);
        let light_txt = text_color_from_hex(&palette.fg, (235, 242, 242), 255);

        fill_rounded_rect(&mut pm, 44.0, 16.0, TAB_W - 60.0, TAB_H - 32.0, 26.0, bg);
        stroke_rounded_rect(&mut pm, 44.0, 16.0, TAB_W - 60.0, TAB_H - 32.0, 26.0, 2.2, rim);

        // Header badge & tab bar
        fill_rounded_rect(&mut pm, 58.0, 28.0, 134.0, 32.0, 16.0, primary);
        stroke_rounded_rect(&mut pm, 58.0, 28.0, 134.0, 32.0, 16.0, 2.2, rim);
        draw_text_into(
            &mut self.font_system, &mut self.swash_cache, &mut pm,
            "MC TABLET", 68.0, 36.0, 114.0, 20.0, 13.0, 18.0, true, Align::Center, dark_txt,
        );

        let st = format!("{} • {}", compact(&self.display_name(), 16), self.state_label());
        fill_rounded_rect(&mut pm, 200.0, 28.0, 240.0, 32.0, 16.0, white);
        stroke_rounded_rect(&mut pm, 200.0, 28.0, 240.0, 32.0, 16.0, 2.0, rim);
        draw_text_into(
            &mut self.font_system, &mut self.swash_cache, &mut pm,
            &st, 214.0, 37.0, 214.0, 18.0, 11.5, 16.0, true, Align::Left, dark_txt,
        );

        fill_rounded_rect(&mut pm, 650.0, 28.0, 404.0, 32.0, 16.0, deep);
        stroke_rounded_rect(&mut pm, 650.0, 28.0, 404.0, 32.0, 16.0, 2.0, rim);
        draw_text_into(
            &mut self.font_system, &mut self.swash_cache, &mut pm,
            self.tab.label(), 664.0, 37.0, 376.0, 18.0, 12.0, 16.0, true, Align::Center, light_txt,
        );

        // Status strip & power pills
        fill_rounded_rect(&mut pm, 58.0, 70.0, 818.0, 34.0, 17.0, white);
        stroke_rounded_rect(&mut pm, 58.0, 70.0, 818.0, 34.0, 17.0, 2.0, rim);
        let mem_limit = self.effective_mem_limit();
        let metrics = format!(
            "CPU {:.1}%   RAM {} / {}   {}/{} ply   UP {}",
            self.res.cpu,
            fmt_bytes(self.res.memory_bytes),
            fmt_bytes(mem_limit),
            self.telemetry.online,
            self.telemetry.max,
            fmt_uptime(self.res.uptime_ms),
        );
        draw_text_into(
            &mut self.font_system, &mut self.swash_cache, &mut pm,
            &metrics, 76.0, 79.0, 780.0, 18.0, 11.5, 16.0, true, Align::Left, dark_txt,
        );
        let p_cols = [white, primary, yellow, danger];
        let p_lbls = ["Start", "Restart", "Stop", "Kill"];
        for i in 0..4 {
            let x = 884.0 + (i as f32) * 76.0;
            fill_rounded_rect(&mut pm, x, 70.0, 70.0, 34.0, 17.0, p_cols[i]);
            stroke_rounded_rect(&mut pm, x, 70.0, 70.0, 34.0, 17.0, 2.0, rim);
            draw_text_into(
                &mut self.font_system, &mut self.swash_cache, &mut pm,
                p_lbls[i], x, 79.0, 70.0, 18.0, 11.5, 16.0, true, Align::Center, dark_txt,
            );
        }

        // HUD bar
        fill_rounded_rect(&mut pm, 58.0, 112.0, 1134.0, 32.0, 13.0, deep);
        stroke_rounded_rect(&mut pm, 58.0, 112.0, 1134.0, 32.0, 13.0, 2.0, rim);
        let hud = format!(
            "WORLD: {} • {}   |   TPS {:.1}   |   LOAD {:.0}%",
            self.telemetry.world_time,
            self.telemetry.weather,
            self.telemetry.tps,
            (self.res.cpu / (self.server.cpu_limit as f32).max(100.0) * 100.0).clamp(0.0, 100.0),
        );
        draw_text_into(
            &mut self.font_system, &mut self.swash_cache, &mut pm,
            &hud, 74.0, 120.0, 820.0, 18.0, 11.5, 16.0, true, Align::Left, light_txt,
        );

        // Body
        fill_rounded_rect(&mut pm, 58.0, 152.0, 1134.0, 496.0, 16.0, term);
        stroke_rounded_rect(&mut pm, 58.0, 152.0, 1134.0, 496.0, 16.0, 2.2, rim);
        let skip = self.console.len().saturating_sub(21);
        for (i, line) in self.console.iter().skip(skip).enumerate() {
            let y = 166.0 + (i as f32) * 22.0;
            draw_text_into(
                &mut self.font_system, &mut self.swash_cache, &mut pm,
                &compact(line, 112), 74.0, y, 1100.0, 18.0, 11.5, 16.0, false, Align::Left, light_txt,
            );
        }

        let mut raw = pm.take();
        for px in raw.as_chunks_mut::<4>().0 {
            let a = px[3] as u16;
            if a > 0 && a < 255 {
                px[0] = ((px[0] as u16 * 255) / a).min(255) as u8;
                px[1] = ((px[1] as u16 * 255) / a).min(255) as u8;
                px[2] = ((px[2] as u16 * 255) / a).min(255) as u8;
            }
        }
        self.pixels = Arc::new(raw);
        self.tex_gen = self.tex_gen.wrapping_add(1);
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
            frame.stroke(&line, Stroke::default().with_color(self.grid_col).with_width(1.0));
        }
        let draw_series = |frame: &mut canvas::Frame, data: &VecDeque<f32>, col: Color| {
            if data.len() < 2 {
                return;
            }
            let step = w / ((MAX_HIST - 1) as f32);
            let offset = (MAX_HIST - data.len()) as f32 * step;
            let path = Path::new(|b| {
                for (i, v) in data.iter().enumerate() {
                    let x = offset + (i as f32) * step;
                    let y = 8.0 + (h - 16.0) * (1.0 - v.clamp(0.0, 1.0));
                    if i == 0 {
                        b.move_to(Point::new(x, y));
                    } else {
                        b.line_to(Point::new(x, y));
                    }
                }
            });
            frame.stroke(&path, Stroke::default().with_color(col).with_width(2.4));
        };
        draw_series(&mut frame, self.ram, self.ram_col);
        draw_series(&mut frame, self.cpu, self.cpu_col);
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
    on_press: M,
) -> Element<'a, M> {
    let b = button(inner)
        .padding([pad_y, pad_x])
        .on_press(on_press)
        .style(move |_, st| {
            let col = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                hover_bg
            } else {
                bg
            };
            button::Style {
                background: Some(Background::Color(col)),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                text_color: Color::BLACK,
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
) -> Element<'a, McMsg> {
    sticker_btn(
        text(label).size(11.5).font(BOLD_FONT).color(fg),
        bg,
        mix(bg, t.light, 0.25),
        t.rim,
        t.shadow,
        t.light,
        1.8,
        13,
        4,
        2.5,
        McMsg::Power(sig),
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

fn dot<'a, M: 'a>(color: Color, sz: f32) -> Element<'a, M> {
    container(Space::new())
        .width(sz)
        .height(sz)
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: (sz * 0.5).into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

fn hud_gauge<'a, M: 'a>(frac: f32, col: Color, w: f32) -> Element<'a, M> {
    let f = frac.clamp(0.0, 1.0);
    let fill_w = (w * f).max(if f > 0.0 { 4.0 } else { 0.0 });
    stack![
        container(Space::new())
            .width(w)
            .height(8.0)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.16))),
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        container(Space::new())
            .width(fill_w)
            .height(8.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(col)),
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
    ]
    .width(w)
    .height(8.0)
    .into()
}

fn hud_chip<'a>(label: &'static str, t: McTheme, msg: McMsg) -> Element<'a, McMsg> {
    button(text(label).size(10.8).font(BOLD_FONT).color(t.term_fg))
        .padding([3, 11])
        .on_press(msg)
        .style(move |_, st| button::Style {
            background: Some(Background::Color(if matches!(st, button::Status::Hovered) {
                Color { a: 0.28, ..t.primary }
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.08)
            })),
            border: Border {
                color: Color { a: 0.45, ..t.primary },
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
        text(label).size(11.0).font(BOLD_FONT).color(t.on_primary),
        t.light,
        mix(t.primary, t.light, 0.58),
        t.rim,
        t.shadow,
        t.light,
        0.0,
        10,
        4,
        1.5,
        McMsg::QuickCmd(cmd),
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
        text(title).size(10.5).font(BOLD_FONT).color(t.muted),
        text(val).size(20.0).font(BOLD_FONT).color(t.on_primary),
        text(sub).size(11.0).font(MONO_FONT).color(t.rim),
    ]
    .spacing(3);
    if frac > 0.0 {
        c = c.push(hud_gauge(frac, bar_col, 200.0));
    }
    container(c)
        .padding([10, 14])
        .width(Length::FillPortion(1))
        .style(move |_| card_style(t.light, t.rim, t.shadow, 16.0, 2.0))
        .into()
}

fn kv_row<'a, M: 'a>(k: &'static str, v: &str, t: McTheme) -> Element<'a, M> {
    row![
        text(k)
            .size(11.5)
            .font(BOLD_FONT)
            .color(t.muted)
            .width(Length::Fixed(92.0)),
        text(v.to_string()).size(11.5).font(MONO_FONT).color(t.on_primary),
    ]
    .spacing(6)
    .into()
}

fn console_line_color(line: &str, t: McTheme) -> Color {
    let l = line.to_ascii_lowercase();
    if l.contains("error") || l.contains("exception") || l.contains("severe") || l.contains("failed") {
        t.danger
    } else if l.contains("warn") || l.contains("left the game") {
        t.warn
    } else if l.contains("joined the game") || l.contains("done (") || l.contains("tps from") {
        t.ok
    } else if line.starts_with('>') || l.contains("issued server command") {
        t.primary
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

fn card_style(bg: Color, rim: Color, shadow_col: Color, r: f32, sy: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: rim,
            width: 2.0,
            radius: r.into(),
        },
        shadow: hard_shadow(shadow_col, 0.0, sy),
        ..Default::default()
    }
}

fn light_input(t: McTheme) -> text_input::Style {
    text_input::Style {
        background: Background::Color(t.light),
        border: Border {
            color: t.rim,
            width: 2.0,
            radius: 999.0.into(),
        },
        icon: t.rim,
        placeholder: t.muted,
        value: t.on_primary,
        selection: Color { a: 0.35, ..t.primary },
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
        let mut out: String = chars.into_iter().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
