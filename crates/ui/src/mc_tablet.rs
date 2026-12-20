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
    Id as WidgetId, Space, button, column, container, mouse_area, row, scrollable, shader, stack,
    text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Gradient, Length, Point, Radians, Rectangle,
    Shadow, Task, Vector,
};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;
use tiny_skia::{Color as SkiaColor, Pixmap};
use wibu_proto::ThemePalette;

pub const MC_LAYER_SZ: (u32, u32) = (1600, 980);
const TAB_LEFT: f32 = (MC_LAYER_SZ.0 as f32 - TAB_W) * 0.5;
const TAB_TOP: f32 = (MC_LAYER_SZ.1 as f32 - TAB_H) * 0.5;
const MAX_CONSOLE_LINES: usize = 350;
const MAX_HIST: usize = 60;
const OPEN_SECS: f32 = 0.36;
const CLOSE_SECS: f32 = 0.24;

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

const MONO_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("FantasqueSansM Nerd Font Mono"),
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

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
    // Two-click confirmation guards
    pub confirm_kill: Option<Instant>,
    pub confirm_restore: Option<(String, Instant)>,
    pub confirm_delete: Option<(String, Instant)>,
    // 3D pose & animation
    pub pose: PhonePose,
    pub target_pose: PhonePose,
    pub x_shift: f32,
    pub target_x_shift: f32,
    pub y_lift: f32,
    pub target_y_lift: f32,
    open_pending: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    last_tick: Instant,
    flat_mode: bool,
    // Offscreen snapshot texture used while animating or tilted in 3D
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
            target_y_lift: 0.0,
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

    pub fn start_open_animation(&mut self, palette: &ThemePalette, surface_ready: bool) {
        self.cfg = load_config();
        if !self.cfg.configured() {
            self.tab = McTab::Setup;
        }
        self.confirm_kill = None;
        self.confirm_restore = None;
        self.confirm_delete = None;
        self.close_started = None;
        self.target_pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
        self.target_x_shift = 0.0;
        self.target_y_lift = 0.0;
        self.last_tick = Instant::now();
        self.tex_dirty = true;
        self.ensure_snapshot(palette);
        if self.flat_mode {
            self.pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
            self.x_shift = 0.0;
            self.y_lift = 0.0;
            self.open_pending = false;
            self.open_started = None;
        } else {
            self.pose = PhonePose { yaw: -11.0, pitch: 9.0, roll: -2.8 };
            self.x_shift = -18.0;
            self.y_lift = 96.0;
            if surface_ready {
                self.open_pending = false;
                self.open_started = Some(Instant::now());
            } else {
                self.open_pending = true;
                self.open_started = None;
            }
        }
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.open_pending {
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
    }

    pub fn start_close_animation(&mut self, palette: &ThemePalette) {
        if self.close_started.is_some() {
            return;
        }
        self.open_pending = false;
        self.open_started = None;
        self.tex_dirty = true;
        self.ensure_snapshot(palette);
        self.close_started = Some(Instant::now());
        self.last_tick = Instant::now();
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn is_direct(&self) -> bool {
        self.open_pending
            || self.open_started.is_some()
            || self.close_started.is_some()
            || self.pose.yaw.abs() >= 0.12
            || self.pose.pitch.abs() >= 0.12
            || self.pose.roll.abs() >= 0.12
            || self.x_shift.abs() >= 0.5
            || self.y_lift.abs() >= 0.5
    }

    pub fn is_flat_ready(&self) -> bool {
        !self.is_direct()
    }

    pub fn has_active_animation(&self) -> bool {
        if self.open_pending || self.open_started.is_some() || self.close_started.is_some() {
            return true;
        }
        let dy = (self.target_pose.yaw - self.pose.yaw).abs();
        let dp = (self.target_pose.pitch - self.pose.pitch).abs();
        let dr = (self.target_pose.roll - self.pose.roll).abs();
        let dx = (self.target_x_shift - self.x_shift).abs();
        let dl = (self.target_y_lift - self.y_lift).abs();
        dy > 0.04 || dp > 0.04 || dr > 0.04 || dx > 0.2 || dl > 0.2
    }

    pub fn has_pending_timers(&self) -> bool {
        self.toast.is_some()
            || self.confirm_kill.is_some()
            || self.confirm_restore.is_some()
            || self.confirm_delete.is_some()
    }

    pub fn expire_timers(&mut self) {
        if let Some((_, _, t0)) = &self.toast
            && t0.elapsed().as_secs_f32() > 3.8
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
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;
        self.expire_timers();

        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            let k = 1.0 - (1.0 - t).powi(3);
            self.pose.yaw = -11.0 * (1.0 - k);
            self.pose.pitch = 9.0 * (1.0 - k);
            self.pose.roll = -2.8 * (1.0 - k);
            self.x_shift = -18.0 * (1.0 - k);
            self.y_lift = 96.0 * (1.0 - k);
            if t >= 1.0 {
                self.open_started = None;
                self.pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
                self.x_shift = 0.0;
                self.y_lift = 0.0;
            }
            if self.tex_dirty {
                self.ensure_snapshot(palette);
            }
            return (true, false);
        }

        if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.4 + 0.6 * t);
            self.pose.yaw = 10.0 * k;
            self.pose.pitch = 11.0 * k;
            self.pose.roll = 2.6 * k;
            self.x_shift = 16.0 * k;
            self.y_lift = 104.0 * k;
            if t >= 1.0 {
                self.close_started = None;
                return (true, true);
            }
            return (true, false);
        }

        let lerp_k = 1.0 - (-dt * 12.0).exp();
        let before = (self.pose.yaw, self.pose.pitch, self.pose.roll, self.x_shift, self.y_lift);
        self.pose.yaw += (self.target_pose.yaw - self.pose.yaw) * lerp_k;
        self.pose.pitch += (self.target_pose.pitch - self.pose.pitch) * lerp_k;
        self.pose.roll += (self.target_pose.roll - self.pose.roll) * lerp_k;
        self.x_shift += (self.target_x_shift - self.x_shift) * lerp_k;
        self.y_lift += (self.target_y_lift - self.y_lift) * lerp_k;

        // Snap cleanly to dead-flat so the native widget tree takes over crisply.
        if (self.target_pose.yaw - self.pose.yaw).abs() < 0.05 && self.target_pose.yaw == 0.0 {
            self.pose.yaw = 0.0;
        }
        if (self.target_pose.pitch - self.pose.pitch).abs() < 0.05 && self.target_pose.pitch == 0.0 {
            self.pose.pitch = 0.0;
        }
        if (self.target_pose.roll - self.pose.roll).abs() < 0.05 && self.target_pose.roll == 0.0 {
            self.pose.roll = 0.0;
        }
        if (self.target_x_shift - self.x_shift).abs() < 0.25 && self.target_x_shift == 0.0 {
            self.x_shift = 0.0;
        }
        if (self.target_y_lift - self.y_lift).abs() < 0.25 && self.target_y_lift == 0.0 {
            self.y_lift = 0.0;
        }

        let after = (self.pose.yaw, self.pose.pitch, self.pose.roll, self.x_shift, self.y_lift);
        let changed = (after.0 - before.0).abs() > 0.001
            || (after.1 - before.1).abs() > 0.001
            || (after.2 - before.2).abs() > 0.001
            || (after.3 - before.3).abs() > 0.01
            || (after.4 - before.4).abs() > 0.01;
        if changed && self.is_direct() && self.tex_dirty {
            self.ensure_snapshot(palette);
        }
        (changed, false)
    }

    pub fn handle_cursor_moved(&mut self, pt: Point, bounds: Rectangle, palette: &ThemePalette) {
        if !self.tilt_3d || self.flat_mode || self.open_started.is_some() || self.close_started.is_some() {
            return;
        }
        let hw = (bounds.width * 0.5).max(1.0);
        let hh = (bounds.height * 0.5).max(1.0);
        let nx = ((pt.x - hw) / hw).clamp(-1.0, 1.0);
        let ny = ((pt.y - hh) / hh).clamp(-1.0, 1.0);
        // Keep a generous 86% flat interactive zone so buttons near the edges stay clickable & razor-sharp.
        let dz = |v: f32| -> f32 {
            let a = v.abs();
            if a <= 0.86 {
                0.0
            } else {
                ((a - 0.86) / 0.14).clamp(0.0, 1.0) * v.signum()
            }
        };
        let tx = dz(nx);
        let ty = dz(ny);
        let next_yaw = tx * 14.0;
        let next_pitch = -ty * 8.0;
        if (next_yaw.abs() > 0.1 || next_pitch.abs() > 0.1) && self.tex_dirty {
            self.ensure_snapshot(palette);
        }
        self.target_pose.yaw = next_yaw;
        self.target_pose.pitch = next_pitch;
        self.target_x_shift = tx * 12.0;
        self.target_y_lift = ty * 8.0;
    }

    pub fn handle_cursor_exit(&mut self) {
        self.target_pose = PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 };
        self.target_x_shift = 0.0;
        self.target_y_lift = 0.0;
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
        self.target_y_lift = 0.0;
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
                    need_scroll = self.auto_scroll && self.tab == McTab::Console && self.is_flat_ready();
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
        if self.is_direct() {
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
            JobResult::Servers(Ok(list)) => {
                self.servers = list;
            }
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
        if self.is_direct() {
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
        };
        if self.is_direct() && self.tex_dirty {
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

    fn state_color(&self) -> Color {
        match self.res.state.as_str() {
            "running" => Color::from_rgb8(0x22, 0xc5, 0x5e),
            "starting" | "stopping" => Color::from_rgb8(0xf5, 0x9e, 0x0b),
            "offline" => Color::from_rgb8(0xef, 0x44, 0x44),
            _ => Color::from_rgb8(0x94, 0xa3, 0xb8),
        }
    }

    // --------------------- Main view ---------------------

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        chassis_cache: &'a canvas::Cache,
    ) -> Element<'a, McMsg> {
        let chassis = Canvas::new(PhoneChassisCanvas {
            orientation: PhoneOrientation::Tablet,
            pose: self.pose,
            x_shift: self.x_shift,
            y_lift: self.y_lift,
            peek_fraction: 1.0,
            center_vertical: true,
            moving: self.is_direct(),
            palette,
            cache: chassis_cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let body: Element<'a, McMsg> = if self.is_direct() {
            let screen: Element<'a, crate::phone_renderer::PhoneUiEvent> = shader(PhoneScreenShader {
                orientation: PhoneOrientation::Tablet,
                pose: self.pose,
                x_shift: self.x_shift,
                y_lift: self.y_lift,
                peek_fraction: 1.0,
                center_vertical: true,
                tex_gen: self.tex_gen,
                pixels: Arc::clone(&self.pixels),
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
            let screen = screen.map(|_| McMsg::Noop);
            stack![chassis, screen]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            // Exact flat 1:1 native widget overlay sitting inside the 1480×900 tablet face!
            let rim = hex_color(&palette.sticker_border);
            let screen_bg = mix(hex_color(&palette.surface), Color::from_rgb8(0xf4, 0xfb, 0xfa), 0.72);
            let inner = container(self.view_screen_content(palette))
                .width(TAB_W - 64.0) // 46 left bezel (camera) + 18 right bezel
                .height(TAB_H - 36.0) // 18 top + 18 bottom bezel
                .padding([12, 14])
                .style(move |_| container::Style {
                    background: Some(Background::Color(screen_bg)),
                    border: Border {
                        color: rim,
                        width: 2.0,
                        radius: 26.0.into(),
                    },
                    ..Default::default()
                });

            // Camera dot centered on the left bezel (27px from tablet left edge)
            let cam_dot = container(
                container(Space::new())
                    .width(12.0)
                    .height(12.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::from_rgb8(0x14, 0x45, 0x4a))),
                        border: Border {
                            color: Color::from_rgb8(0x55, 0xc8, 0xc4),
                            width: 2.0,
                            radius: 6.0.into(),
                        },
                        ..Default::default()
                    }),
            )
            .width(22.0)
            .height(22.0)
            .center_x(22.0)
            .center_y(22.0)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(0x0b, 0x16, 0x18))),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
                    width: 1.0,
                    radius: 11.0.into(),
                },
                ..Default::default()
            });

            let face_layout = row![
                container(cam_dot).width(46.0).height(TAB_H).center_x(46.0).center_y(TAB_H),
                container(inner).padding(iced::Padding {
                    top: 18.0,
                    right: 18.0,
                    bottom: 18.0,
                    left: 0.0,
                }),
            ]
            .width(TAB_W)
            .height(TAB_H)
            .align_y(Alignment::Center);

            let positioned = container(face_layout)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: TAB_TOP,
                    right: 0.0,
                    bottom: 0.0,
                    left: TAB_LEFT,
                });

            stack![chassis, positioned]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };

        mouse_area(body)
            .on_move(McMsg::TiltMove)
            .on_exit(McMsg::TiltExit)
            .into()
    }

    fn view_screen_content<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let mut col = column![
            self.view_header(palette),
            self.view_status_power_strip(palette),
        ]
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill);

        if self.game_hud && self.tab != McTab::Setup {
            col = col.push(self.view_game_hud(palette));
        }

        let body: Element<'a, McMsg> = match self.tab {
            McTab::Console => self.view_console(palette),
            McTab::Stats => self.view_stats(palette),
            McTab::Files => self.view_files(palette),
            McTab::Backups => self.view_backups(palette),
            McTab::Control => self.view_control(palette),
            McTab::Setup => self.view_setup(palette),
        };
        col = col.push(container(body).width(Length::Fill).height(Length::Fill));

        if let Some((msg, is_err, _)) = &self.toast {
            let rim = hex_color(&palette.sticker_border);
            let bg = if *is_err {
                Color::from_rgb8(0xfe, 0xe2, 0xe2)
            } else {
                Color::from_rgb8(0xdc, 0xfc, 0xe7)
            };
            let fg = if *is_err {
                Color::from_rgb8(0x99, 0x1b, 0x1b)
            } else {
                Color::from_rgb8(0x06, 0x5f, 0x46)
            };
            let toast_pill = container(text(msg.as_str()).size(12.5).font(BOLD_FONT).color(fg))
                .padding([5, 14])
                .style(move |_| container::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        color: rim,
                        width: 1.8,
                        radius: 999.0.into(),
                    },
                    shadow: hard_shadow(rim, 1.0, 2.0),
                    ..Default::default()
                });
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
            return stack![col, overlay].width(Length::Fill).height(Length::Fill).into();
        }

        col.into()
    }

    // --------------------- Header Pills ---------------------

    fn view_header<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let accent = hex_color(&palette.primary);
        let dark_teal = Color::from_rgb8(0x08, 0x3b, 0x3e);

        // Title badge ("MC TABLET")
        let title_badge = container(
            row![
                ms("\u{e875}", 18.0, dark_teal),
                text("MC TABLET").size(15.5).font(BOLD_FONT).color(dark_teal),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 14])
        .style(move |_| container::Style {
            background: Some(v_grad(mix(accent, Color::WHITE, 0.52), mix(accent, Color::WHITE, 0.18))),
            border: Border {
                color: rim,
                width: 2.0,
                radius: 999.0.into(),
            },
            shadow: hard_shadow(rim, 0.0, 2.5),
            ..Default::default()
        });

        // Status pill
        let st_col = self.state_color();
        let st_text = format!("{} • {}", compact(&self.display_name(), 24), self.state_label());
        let status_pill = container(
            row![
                dot(st_col, 9.0),
                text(st_text).size(12.5).font(BOLD_FONT).color(dark_teal),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([6, 13])
        .style(move |_| pill_style(Color::WHITE, rim, 2.0, 2.0));

        // Address copy pill
        let addr_pill = button(
            row![
                ms("\u{e14d}", 14.0, rim),
                text(self.display_address())
                    .size(12.0)
                    .font(BOLD_FONT)
                    .color(dark_teal),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .on_press(McMsg::CopyAddress)
        .style(move |_, st| {
            let bg = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                Color::from_rgb8(0xe2, 0xf6, 0xf4)
            } else {
                Color::WHITE
            };
            btn_pill(bg, rim, 2.0, 2.0)
        });

        // Segmented tabs container
        let mut tabs_row = row![].spacing(3).align_y(Alignment::Center);
        for tab in McTab::ALL {
            let active = self.tab == tab;
            let btn = button(
                text(tab.label())
                    .size(12.5)
                    .font(BOLD_FONT)
                    .color(if active { dark_teal } else { Color::from_rgb8(0xd8, 0xf2, 0xf0) }),
            )
            .padding([5, 13])
            .on_press(McMsg::SetTab(tab))
            .style(move |_, st| {
                let bg = if active {
                    Color::from_rgb8(0xc7, 0xd4, 0xf0)
                } else if matches!(st, button::Status::Hovered) {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                } else {
                    Color::TRANSPARENT
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        color: Color::TRANSPARENT,
                        width: 0.0,
                        radius: 999.0.into(),
                    },
                    text_color: Color::WHITE,
                    ..Default::default()
                }
            });
            tabs_row = tabs_row.push(btn);
        }
        let tab_bar = container(tabs_row)
            .padding([3, 5])
            .style(move |_| container::Style {
                background: Some(Background::Color(dark_teal)),
                border: Border {
                    color: rim,
                    width: 2.0,
                    radius: 999.0.into(),
                },
                shadow: hard_shadow(rim, 0.0, 2.0),
                ..Default::default()
            });

        // HUD & 3D toggles
        let hud_on = self.game_hud;
        let hud_btn = button(
            text("HUD")
                .size(12.0)
                .font(BOLD_FONT)
                .color(if hud_on { Color::WHITE } else { dark_teal }),
        )
        .padding([6, 12])
        .on_press(McMsg::ToggleHud)
        .style(move |_, _| {
            btn_pill(
                if hud_on { dark_teal } else { Color::WHITE },
                rim,
                2.0,
                2.0,
            )
        });

        let d3_on = self.tilt_3d;
        let d3_btn = button(
            text("3D")
                .size(12.0)
                .font(BOLD_FONT)
                .color(if d3_on { Color::WHITE } else { dark_teal }),
        )
        .padding([6, 12])
        .on_press(McMsg::Toggle3d)
        .style(move |_, _| {
            btn_pill(
                if d3_on { dark_teal } else { Color::WHITE },
                rim,
                2.0,
                2.0,
            )
        });

        // Close button
        let close_btn = button(
            container(ms("\u{e5cd}", 16.0, dark_teal))
                .width(18.0)
                .height(18.0)
                .center_x(18.0)
                .center_y(18.0),
        )
        .padding([6, 6])
        .on_press(McMsg::Close)
        .style(move |_, st| {
            let bg = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                Color::from_rgb8(0xfe, 0xe2, 0xe2)
            } else {
                Color::WHITE
            };
            btn_pill(bg, rim, 2.0, 2.0)
        });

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
        .spacing(7)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    }

    // --------------------- Status & Power Strip ---------------------

    fn view_status_power_strip<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let dark_teal = Color::from_rgb8(0x08, 0x3b, 0x3e);
        let cpu_limit = self.server.cpu_limit.max(100);
        let mem_limit = self.effective_mem_limit();
        let ws_col = if self.ws_connected {
            Color::from_rgb8(0x22, 0xc5, 0x5e)
        } else if self.ws_error.is_some() {
            Color::from_rgb8(0xef, 0x44, 0x44)
        } else {
            Color::from_rgb8(0xf5, 0x9e, 0x0b)
        };
        let ws_txt = if self.ws_connected {
            "LIVE WS"
        } else if self.ws_error.is_some() {
            "WS ERR"
        } else {
            "CONNECT"
        };

        let metrics_pill = container(
            row![
                dot(ws_col, 8.0),
                text(ws_txt).size(12.0).font(BOLD_FONT).color(ws_col),
                text(format!("CPU {:.1}% / {}%", self.res.cpu, cpu_limit))
                    .size(12.0)
                    .font(MONO_FONT)
                    .color(dark_teal),
                text(format!(
                    "RAM {} / {}",
                    fmt_bytes(self.res.memory_bytes),
                    fmt_bytes(mem_limit)
                ))
                .size(12.0)
                .font(MONO_FONT)
                .color(dark_teal),
                text(format!(
                    "Players {}/{}",
                    self.telemetry.online, self.telemetry.max
                ))
                .size(12.0)
                .font(MONO_FONT)
                .color(Color::from_rgb8(0x0f, 0x76, 0x6e)),
                text(format!("UP {}", fmt_uptime(self.res.uptime_ms)))
                    .size(12.0)
                    .font(MONO_FONT)
                    .color(dark_teal),
                Space::new().width(Length::Fill),
                text(format!(
                    "Node: {}",
                    if self.server.node.is_empty() {
                        "-"
                    } else {
                        &self.server.node
                    }
                ))
                .size(12.0)
                .font(BOLD_FONT)
                .color(Color::from_rgb8(0x1f, 0x4f, 0x52)),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding([8, 16])
        .width(Length::Fill)
        .style(move |_| pill_style(Color::WHITE, rim, 2.0, 2.0));

        let kill_armed = self.confirm_kill.is_some();
        let start_btn = power_btn("Start", Color::WHITE, Color::from_rgb8(0x33, 0x5b, 0x5e), rim, "start");
        let restart_btn = power_btn(
            "Restart",
            Color::from_rgb8(0x88, 0xd8, 0xd2),
            dark_teal,
            rim,
            "restart",
        );
        let stop_btn = power_btn(
            "Stop",
            Color::from_rgb8(0xfc, 0xc4, 0x19),
            dark_teal,
            rim,
            "stop",
        );
        let kill_btn = power_btn(
            if kill_armed { "Yakin?" } else { "Kill" },
            if kill_armed {
                Color::from_rgb8(0xdc, 0x26, 0x26)
            } else {
                Color::from_rgb8(0xf8, 0x71, 0x71)
            },
            if kill_armed { Color::WHITE } else { dark_teal },
            rim,
            "kill",
        );

        row![metrics_pill, start_btn, restart_btn, stop_btn, kill_btn]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into()
    }

    // --------------------- Game HUD Bar ---------------------

    fn view_game_hud<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let dark_bar = Color::from_rgb8(0x06, 0x35, 0x38);
        let tps = self.telemetry.tps.clamp(0.0, 20.0);
        let tps_frac = (tps / 20.0).clamp(0.0, 1.0);
        let tps_col = if tps >= 18.0 {
            Color::from_rgb8(0x34, 0xd3, 0x99)
        } else if tps >= 14.0 {
            Color::from_rgb8(0xfb, 0xbf, 0x24)
        } else {
            Color::from_rgb8(0xf8, 0x71, 0x71)
        };
        let cpu_limit = (self.server.cpu_limit as f32).max(100.0);
        let load_pct = ((self.res.cpu / cpu_limit) * 100.0).clamp(0.0, 100.0);
        let load_frac = load_pct / 100.0;
        let load_col = if load_pct < 65.0 {
            Color::from_rgb8(0x93, 0xc5, 0xfd)
        } else if load_pct < 85.0 {
            Color::from_rgb8(0xfb, 0xbf, 0x24)
        } else {
            Color::from_rgb8(0xf8, 0x71, 0x71)
        };

        let world_lbl = format!("WORLD: {} • {}", self.telemetry.world_time, self.telemetry.weather);

        let bar_content = row![
            ms(
                if self.telemetry.world_time == "DAY" {
                    "\u{e518}"
                } else {
                    "\u{e51c}"
                },
                16.0,
                Color::from_rgb8(0xfd, 0xe0, 0x47),
            ),
            text(world_lbl)
                .size(12.0)
                .font(MONO_FONT)
                .color(Color::from_rgb8(0xe2, 0xf7, 0xf5)),
            text("|").size(12.0).color(Color::from_rgba(1.0, 1.0, 1.0, 0.25)),
            text(format!("TPS {tps:.1}"))
                .size(12.0)
                .font(MONO_FONT)
                .color(tps_col),
            hud_gauge(tps_frac, tps_col, 96.0),
            text("|").size(12.0).color(Color::from_rgba(1.0, 1.0, 1.0, 0.25)),
            text(format!("LOAD {load_pct:.0}%"))
                .size(12.0)
                .font(MONO_FONT)
                .color(Color::from_rgb8(0xc7, 0xe8, 0xe8)),
            hud_gauge(load_frac, load_col, 96.0),
            Space::new().width(Length::Fill),
            hud_chip("Check TPS", McMsg::QuickCmd("tps")),
            hud_chip("Players", McMsg::QuickCmd("list")),
            hud_chip("Day+Clear", McMsg::DayClear),
            hud_chip("Save", McMsg::QuickCmd("save-all")),
        ]
        .spacing(9)
        .align_y(Alignment::Center);

        container(bar_content)
            .padding([7, 14])
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(dark_bar)),
                border: Border {
                    color: rim,
                    width: 2.0,
                    radius: 14.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    // --------------------- Console Tab ---------------------

    fn view_console<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let dark_teal = Color::from_rgb8(0x08, 0x3b, 0x3e);

        let mut log_col = column![].spacing(2).width(Length::Fill);
        for line in &self.console {
            let color = console_line_color(line);
            log_col = log_col.push(text(line.as_str()).size(12.5).font(MONO_FONT).color(color));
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
            background: Some(Background::Color(Color::from_rgb8(0x0b, 0x15, 0x1a))),
            border: Border {
                color: rim,
                width: 2.0,
                radius: 16.0.into(),
            },
            ..Default::default()
        });

        let quick_row = row![
            text("Quick:").size(12.0).font(BOLD_FONT).color(dark_teal),
            quick_chip("list", "list", rim, dark_teal),
            quick_chip("tps", "tps", rim, dark_teal),
            quick_chip("save-all", "save-all", rim, dark_teal),
            quick_chip("time set day", "time set day", rim, dark_teal),
            quick_chip("weather clear", "weather clear", rim, dark_teal),
            quick_chip("whitelist list", "whitelist list", rim, dark_teal),
            Space::new().width(Length::Fill),
            button(
                text(if self.auto_scroll {
                    "Auto-Scroll: ON"
                } else {
                    "Auto-Scroll: OFF"
                })
                .size(11.5)
                .font(BOLD_FONT)
                .color(dark_teal),
            )
            .padding([4, 12])
            .on_press(McMsg::ToggleAutoScroll)
            .style(move |_, _| btn_pill(Color::WHITE, rim, 1.8, 1.5)),
            button(text("Clear").size(11.5).font(BOLD_FONT).color(dark_teal))
                .padding([4, 12])
                .on_press(McMsg::ClearConsole)
                .style(move |_, _| btn_pill(Color::WHITE, rim, 1.8, 1.5)),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let input = text_input("Ketik command Minecraft (tanpa '/') lalu Enter...", &self.cmd_input)
            .on_input(McMsg::CmdInputChanged)
            .on_submit(McMsg::CmdSubmit)
            .font(MONO_FONT)
            .size(13.0)
            .padding([8, 12])
            .style(move |_, _| text_input::Style {
                background: Background::Color(Color::from_rgb8(0x0b, 0x15, 0x1a)),
                border: Border {
                    color: rim,
                    width: 2.0,
                    radius: 12.0.into(),
                },
                icon: Color::from_rgb8(0x55, 0xc8, 0xc4),
                placeholder: Color::from_rgba(0.8, 0.9, 0.9, 0.45),
                value: Color::from_rgb8(0xe6, 0xf7, 0xf6),
                selection: Color::from_rgba(0.35, 0.85, 0.82, 0.35),
            });

        let send_btn = button(text("Kirim").size(13.0).font(BOLD_FONT).color(dark_teal))
            .padding([8, 20])
            .on_press(McMsg::CmdSubmit)
            .style(move |_, st| {
                let bg = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                    Color::from_rgb8(0xa9, 0xbd, 0xe8)
                } else {
                    Color::from_rgb8(0xc5, 0xd2, 0xf0)
                };
                btn_pill(bg, rim, 2.0, 2.0)
            });

        let prompt_bar = row![
            text(">").size(14.0).font(BOLD_FONT).color(dark_teal),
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

    fn view_stats<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let dark_teal = Color::from_rgb8(0x08, 0x3b, 0x3e);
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
                Color::from_rgb8(0x0d, 0x94, 0x88),
                rim,
                dark_teal,
            ),
            stat_card(
                "MEMORY RAM",
                fmt_bytes(self.res.memory_bytes),
                format!("Dari {}", fmt_bytes(mem_limit)),
                ram_frac,
                Color::from_rgb8(0x3b, 0x82, 0xf6),
                rim,
                dark_teal,
            ),
            stat_card(
                "STORAGE DISK",
                fmt_bytes(self.res.disk_bytes),
                if self.server.disk_limit_mb > 0 {
                    format!("Dari {}", fmt_bytes(disk_limit))
                } else {
                    "Tanpa batas tetap".into()
                },
                disk_frac,
                Color::from_rgb8(0x8b, 0x5c, 0xf6),
                rim,
                dark_teal,
            ),
            stat_card(
                "NETWORK I/O",
                format!("↓ {}", fmt_bytes(self.res.rx_bytes)),
                format!("↑ {}", fmt_bytes(self.res.tx_bytes)),
                0.0,
                Color::from_rgb8(0x10, 0xb9, 0x81),
                rim,
                dark_teal,
            ),
        ]
        .spacing(12)
        .width(Length::Fill);

        // Sparkline chart canvas
        let chart = container(
            column![
                row![
                    text("Live Telemetry (60 sampel WS)")
                        .size(13.0)
                        .font(BOLD_FONT)
                        .color(dark_teal),
                    Space::new().width(Length::Fill),
                    dot(Color::from_rgb8(0x0d, 0x94, 0x88), 8.0),
                    text("CPU").size(11.5).font(BOLD_FONT).color(dark_teal),
                    dot(Color::from_rgb8(0x3b, 0x82, 0xf6), 8.0),
                    text("RAM").size(11.5).font(BOLD_FONT).color(dark_teal),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                Canvas::new(SparklineCanvas {
                    cpu: &self.cpu_hist,
                    ram: &self.ram_hist,
                })
                .width(Length::Fill)
                .height(Length::Fixed(185.0)),
            ]
            .spacing(8),
        )
        .padding([12, 16])
        .width(Length::Fill)
        .style(move |_| card_style(Color::WHITE, rim));

        // Server info + players row
        let info_card = container(
            column![
                text("Info Server").size(13.5).font(BOLD_FONT).color(dark_teal),
                kv_row("Identifier", &self.server.identifier, dark_teal),
                kv_row("Node", &self.server.node, dark_teal),
                kv_row("Alamat", &self.display_address(), dark_teal),
                kv_row(
                    "SFTP",
                    &if self.server.sftp_ip.is_empty() {
                        "-".into()
                    } else {
                        format!("{}:{}", self.server.sftp_ip, self.server.sftp_port)
                    },
                    dark_teal,
                ),
                kv_row("Uptime", &fmt_uptime(self.res.uptime_ms), dark_teal),
                kv_row("TPS", &format!("{:.1}", self.telemetry.tps), dark_teal),
            ]
            .spacing(6),
        )
        .padding([12, 16])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(Color::WHITE, rim));

        let mut players_wrap = column![].spacing(6);
        if self.telemetry.players.is_empty() {
            players_wrap = players_wrap.push(
                text("Belum ada daftar player terdeteksi. Klik Cek Players.")
                    .size(12.0)
                    .color(Color::from_rgb8(0x52, 0x73, 0x75)),
            );
        } else {
            for chunk in self.telemetry.players.chunks(4) {
                let mut r = row![].spacing(6);
                for p in chunk {
                    r = r.push(
                        container(text(p.as_str()).size(12.0).font(BOLD_FONT).color(dark_teal))
                            .padding([4, 10])
                            .style(move |_| pill_style(Color::from_rgb8(0xdc, 0xf7, 0xf4), rim, 1.5, 1.0)),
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
                    .size(13.5)
                    .font(BOLD_FONT)
                    .color(dark_teal),
                    Space::new().width(Length::Fill),
                    button(text("Cek Players").size(11.5).font(BOLD_FONT).color(dark_teal))
                        .padding([4, 12])
                        .on_press(McMsg::QuickCmd("list"))
                        .style(move |_, _| btn_pill(Color::WHITE, rim, 1.8, 1.5)),
                ]
                .align_y(Alignment::Center),
                players_wrap,
            ]
            .spacing(10),
        )
        .padding([12, 16])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(Color::WHITE, rim));

        column![
            cards,
            chart,
            row![info_card, players_card]
                .spacing(12)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    // --------------------- Files Tab ---------------------

    fn view_files<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let dark_teal = Color::from_rgb8(0x08, 0x3b, 0x3e);

        let top_bar = row![
            button(
                row![
                    ms("\u{e5c4}", 15.0, dark_teal),
                    text("Up").size(12.0).font(BOLD_FONT).color(dark_teal),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([5, 12])
            .on_press(McMsg::FileUpDir)
            .style(move |_, _| btn_pill(Color::WHITE, rim, 1.8, 1.5)),
            container(
                text(self.cur_dir.as_str())
                    .size(12.5)
                    .font(MONO_FONT)
                    .color(dark_teal),
            )
            .padding([6, 14])
            .width(Length::Fill)
            .style(move |_| pill_style(Color::WHITE, rim, 1.8, 1.5)),
            button(text("Refresh").size(12.0).font(BOLD_FONT).color(dark_teal))
                .padding([5, 14])
                .on_press(McMsg::FileOpenDir(self.cur_dir.clone()))
                .style(move |_, _| btn_pill(Color::WHITE, rim, 1.8, 1.5)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut list_col = column![].spacing(4).width(Length::Fill);
        if self.files_loading {
            list_col = list_col.push(
                text("Memuat daftar file...")
                    .size(12.5)
                    .color(Color::from_rgb8(0x52, 0x73, 0x75)),
            );
        } else if self.files.is_empty() {
            list_col = list_col.push(
                text("Folder kosong.")
                    .size(12.5)
                    .color(Color::from_rgb8(0x52, 0x73, 0x75)),
            );
        } else {
            for f in &self.files {
                let full_path = if self.cur_dir == "/" {
                    format!("/{}", f.name)
                } else {
                    format!("{}/{}", self.cur_dir.trim_end_matches('/'), f.name)
                };
                let is_file = f.is_file;
                let msg = if is_file {
                    McMsg::FileRead(full_path.clone())
                } else {
                    McMsg::FileOpenDir(full_path)
                };
                let icon_cp = if is_file { "\u{e873}" } else { "\u{e2c7}" };
                let icon_col = if is_file {
                    Color::from_rgb8(0x47, 0x55, 0x69)
                } else {
                    Color::from_rgb8(0x0d, 0x94, 0x88)
                };
                let row_btn = button(
                    row![
                        ms(icon_cp, 17.0, icon_col),
                        text(f.name.as_str())
                            .size(12.5)
                            .font(MONO_FONT)
                            .color(dark_teal),
                        Space::new().width(Length::Fill),
                        text(if is_file {
                            fmt_bytes(f.size)
                        } else {
                            "DIR".into()
                        })
                        .size(11.0)
                        .font(MONO_FONT)
                        .color(Color::from_rgb8(0x52, 0x73, 0x75)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .width(Length::Fill)
                .on_press(msg)
                .style(move |_, st| {
                    let bg = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                        Color::from_rgb8(0xdc, 0xf7, 0xf4)
                    } else {
                        Color::WHITE
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            color: Color::from_rgba(0.0, 0.3, 0.3, 0.25),
                            width: 1.0,
                            radius: 10.0.into(),
                        },
                        text_color: dark_teal,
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
        .padding([10, 10])
        .width(Length::FillPortion(2))
        .height(Length::Fill)
        .style(move |_| card_style(Color::WHITE, rim));

        let viewer_body: Element<'a, McMsg> = if self.open_file_path.is_empty() {
            container(
                text("Pilih file teks di kiri untuk melihat isinya.")
                    .size(13.0)
                    .color(Color::from_rgba(0.85, 0.96, 0.95, 0.6)),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if self.open_file_binary {
            container(
                text("File biner — tidak dapat ditampilkan sebagai teks.")
                    .size(13.0)
                    .color(Color::from_rgb8(0xfb, 0xbf, 0x24)),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else {
            scrollable(
                container(
                    text(self.open_file_content.as_str())
                        .size(11.8)
                        .font(MONO_FONT)
                        .color(Color::from_rgb8(0xe2, 0xf5, 0xf3)),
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
                .size(12.0)
                .font(MONO_FONT)
                .color(dark_teal),
                Space::new().width(Length::Fill),
                button(text("Copy Path").size(11.0).font(BOLD_FONT).color(dark_teal))
                    .padding([3, 10])
                    .on_press(McMsg::FileCopyPath)
                    .style(move |_, _| btn_pill(Color::WHITE, rim, 1.5, 1.0)),
            ]
            .align_y(Alignment::Center),
            container(viewer_body)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(0x0b, 0x15, 0x1a))),
                    border: Border {
                        color: rim,
                        width: 2.0,
                        radius: 14.0.into(),
                    },
                    ..Default::default()
                }),
        ]
        .spacing(6)
        .width(Length::FillPortion(3))
        .height(Length::Fill);

        column![
            top_bar,
            row![left_pane, right_pane]
                .spacing(12)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    // --------------------- Backups Tab (matches screenshot!) ---------------------

    fn view_backups<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let dark_teal = Color::from_rgb8(0x08, 0x3b, 0x3e);

        let name_input = text_input(
            "Nama backup (opsional, misal: sebelum-update-plugin)",
            &self.backup_name,
        )
        .on_input(McMsg::BackupNameChanged)
        .on_submit(McMsg::BackupCreate)
        .font(BOLD_FONT)
        .size(13.0)
        .padding([8, 14])
        .style(move |_, _| text_input::Style {
            background: Background::Color(Color::WHITE),
            border: Border {
                color: rim,
                width: 2.0,
                radius: 999.0.into(),
            },
            icon: rim,
            placeholder: Color::from_rgb8(0x64, 0x86, 0x88),
            value: dark_teal,
            selection: Color::from_rgba(0.35, 0.85, 0.82, 0.35),
        });

        let create_btn = button(text("Buat Backup").size(12.5).font(BOLD_FONT).color(dark_teal))
            .padding([8, 18])
            .on_press(McMsg::BackupCreate)
            .style(move |_, st| {
                let bg = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                    Color::from_rgb8(0xa9, 0xbd, 0xe8)
                } else {
                    Color::from_rgb8(0xc5, 0xd2, 0xf0)
                };
                btn_pill(bg, rim, 2.0, 2.0)
            });

        let refresh_btn = button(text("Refresh").size(12.5).font(BOLD_FONT).color(dark_teal))
            .padding([8, 16])
            .on_press(McMsg::BackupRefresh)
            .style(move |_, _| btn_pill(Color::WHITE, rim, 2.0, 2.0));

        let create_bar = row![name_input, create_btn, refresh_btn]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let mut list = column![].spacing(8).width(Length::Fill);
        if self.backups_loading && self.backups.is_empty() {
            list = list.push(
                text("Memuat daftar backup...")
                    .size(13.0)
                    .color(Color::from_rgb8(0x52, 0x73, 0x75)),
            );
        } else if self.backups.is_empty() {
            list = list.push(
                text("Belum ada backup di server ini.")
                    .size(13.0)
                    .color(Color::from_rgb8(0x52, 0x73, 0x75)),
            );
        } else {
            for b in &self.backups {
                let ok = b.is_successful;
                let badge_bg = if ok {
                    Color::from_rgb8(0xdc, 0xfc, 0xe7)
                } else {
                    Color::from_rgb8(0xfe, 0xf3, 0xc7)
                };
                let badge_fg = if ok {
                    Color::from_rgb8(0x15, 0x80, 0x3d)
                } else {
                    Color::from_rgb8(0xb4, 0x53, 0x09)
                };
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

                let icon_box = container(ms("\u{e149}", 19.0, badge_fg))
                    .width(38.0)
                    .height(38.0)
                    .center_x(38.0)
                    .center_y(38.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::WHITE)),
                        border: Border {
                            color: badge_fg,
                            width: 1.5,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    });

                let meta = format!("{}  •  {}", fmt_iso(&b.created_at), fmt_bytes(b.bytes));
                let badge = container(text(badge_txt).size(11.0).font(BOLD_FONT).color(badge_fg))
                    .padding([5, 16])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(badge_bg)),
                        border: Border {
                            color: badge_fg,
                            width: 1.5,
                            radius: 999.0.into(),
                        },
                        ..Default::default()
                    });

                let mut actions = row![badge].spacing(6).align_y(Alignment::Center);
                actions = actions.push(
                    button(ms(
                        if b.is_locked { "\u{e897}" } else { "\u{e898}" },
                        15.0,
                        dark_teal,
                    ))
                    .padding([5, 8])
                    .on_press(McMsg::BackupLock(uuid.clone()))
                    .style(move |_, _| {
                        btn_pill(
                            if b.is_locked {
                                Color::from_rgb8(0xfe, 0xf3, 0xc7)
                            } else {
                                Color::WHITE
                            },
                            rim,
                            1.5,
                            1.0,
                        )
                    }),
                );
                if ok {
                    actions = actions.push(
                        button(ms("\u{f090}", 15.0, dark_teal))
                            .padding([5, 8])
                            .on_press(McMsg::BackupDownload(uuid.clone()))
                            .style(move |_, _| btn_pill(Color::WHITE, rim, 1.5, 1.0)),
                    );
                    actions = actions.push(
                        button(
                            text(if restore_armed { "Yakin?" } else { "Restore" })
                                .size(11.0)
                                .font(BOLD_FONT)
                                .color(dark_teal),
                        )
                        .padding([5, 10])
                        .on_press(McMsg::BackupRestore(uuid.clone()))
                        .style(move |_, _| {
                            btn_pill(
                                if restore_armed {
                                    Color::from_rgb8(0xfc, 0xc4, 0x19)
                                } else {
                                    Color::from_rgb8(0xe0, 0xf2, 0xfe)
                                },
                                rim,
                                1.5,
                                1.0,
                            )
                        }),
                    );
                }
                if !b.is_locked {
                    actions = actions.push(
                        button(
                            text(if delete_armed { "Yakin?" } else { "Hapus" })
                                .size(11.0)
                                .font(BOLD_FONT)
                                .color(if delete_armed {
                                    Color::WHITE
                                } else {
                                    Color::from_rgb8(0x99, 0x1b, 0x1b)
                                }),
                        )
                        .padding([5, 10])
                        .on_press(McMsg::BackupDelete(uuid))
                        .style(move |_, _| {
                            btn_pill(
                                if delete_armed {
                                    Color::from_rgb8(0xdc, 0x26, 0x26)
                                } else {
                                    Color::from_rgb8(0xfe, 0xe2, 0xe2)
                                },
                                rim,
                                1.5,
                                1.0,
                            )
                        }),
                    );
                }

                let card = container(
                    row![
                        icon_box,
                        column![
                            text(b.name.as_str()).size(13.5).font(BOLD_FONT).color(dark_teal),
                            text(meta)
                                .size(11.8)
                                .font(MONO_FONT)
                                .color(Color::from_rgb8(0x52, 0x73, 0x75)),
                        ]
                        .spacing(2),
                        Space::new().width(Length::Fill),
                        actions,
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(move |_| card_style(Color::WHITE, rim));
                list = list.push(card);
            }
        }

        let scroll_wrap = container(
            scrollable(container(list).padding([10, 12]).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.55))),
            border: Border {
                color: rim,
                width: 2.0,
                radius: 18.0.into(),
            },
            ..Default::default()
        });

        column![create_bar, scroll_wrap]
            .spacing(10)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // --------------------- Control Tab (Schedules + Startup) ---------------------

    fn view_control<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let dark_teal = Color::from_rgb8(0x08, 0x3b, 0x3e);

        let mut sched_col = column![].spacing(8).width(Length::Fill);
        if self.schedules.is_empty() {
            sched_col = sched_col.push(
                text("Tidak ada schedule terdaftar.")
                    .size(12.5)
                    .color(Color::from_rgb8(0x52, 0x73, 0x75)),
            );
        } else {
            for sc in &self.schedules {
                let badge = if sc.is_processing {
                    "PROSES"
                } else if sc.is_active {
                    "AKTIF"
                } else {
                    "NONAKTIF"
                };
                let b_col = if sc.is_active {
                    Color::from_rgb8(0x15, 0x80, 0x3d)
                } else {
                    Color::from_rgb8(0x64, 0x74, 0x8b)
                };
                let tasks_txt = if sc.tasks.is_empty() {
                    "-".into()
                } else {
                    sc.tasks.join(" → ")
                };
                sched_col = sched_col.push(
                    container(
                        column![
                            row![
                                text(sc.name.as_str()).size(13.0).font(BOLD_FONT).color(dark_teal),
                                Space::new().width(Length::Fill),
                                text(badge).size(10.5).font(BOLD_FONT).color(b_col),
                                button(text("Run Now").size(11.0).font(BOLD_FONT).color(dark_teal))
                                    .padding([4, 10])
                                    .on_press(McMsg::ScheduleRun(sc.id))
                                    .style(move |_, _| btn_pill(
                                        Color::from_rgb8(0xc5, 0xd2, 0xf0),
                                        rim,
                                        1.5,
                                        1.0,
                                    )),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                            text(format!("Cron: {}  •  Next: {}", sc.cron, fmt_iso(&sc.next_run_at)))
                                .size(11.0)
                                .font(MONO_FONT)
                                .color(Color::from_rgb8(0x52, 0x73, 0x75)),
                            text(tasks_txt)
                                .size(11.0)
                                .font(MONO_FONT)
                                .color(dark_teal),
                        ]
                        .spacing(4),
                    )
                    .padding([10, 12])
                    .width(Length::Fill)
                    .style(move |_| card_style(Color::WHITE, rim)),
                );
            }
        }

        let left = container(
            column![
                row![
                    text("Schedules").size(14.0).font(BOLD_FONT).color(dark_teal),
                    Space::new().width(Length::Fill),
                    button(text("Refresh").size(11.0).font(BOLD_FONT).color(dark_teal))
                        .padding([4, 10])
                        .on_press(McMsg::ScheduleRefresh)
                        .style(move |_, _| btn_pill(Color::WHITE, rim, 1.5, 1.0)),
                ]
                .align_y(Alignment::Center),
                scrollable(sched_col).width(Length::Fill).height(Length::Fill),
            ]
            .spacing(8),
        )
        .padding([12, 14])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(Color::from_rgba(1.0, 1.0, 1.0, 0.7), rim));

        let mut vars_col = column![].spacing(6).width(Length::Fill);
        for v in &self.startup.vars {
            vars_col = vars_col.push(
                container(
                    column![
                        row![
                            text(v.name.as_str()).size(12.0).font(BOLD_FONT).color(dark_teal),
                            Space::new().width(Length::Fill),
                            text(v.env_variable.as_str())
                                .size(10.5)
                                .font(MONO_FONT)
                                .color(Color::from_rgb8(0x0d, 0x94, 0x88)),
                        ],
                        text(v.server_value.as_str())
                            .size(11.5)
                            .font(MONO_FONT)
                            .color(Color::from_rgb8(0x33, 0x5b, 0x5e)),
                    ]
                    .spacing(3),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_| card_style(Color::WHITE, rim)),
            );
        }

        let right = container(
            column![
                row![
                    text("Startup Command & Variables")
                        .size(14.0)
                        .font(BOLD_FONT)
                        .color(dark_teal),
                    Space::new().width(Length::Fill),
                    button(text("Refresh").size(11.0).font(BOLD_FONT).color(dark_teal))
                        .padding([4, 10])
                        .on_press(McMsg::StartupRefresh)
                        .style(move |_, _| btn_pill(Color::WHITE, rim, 1.5, 1.0)),
                ]
                .align_y(Alignment::Center),
                container(
                    text(if self.startup.command.is_empty() {
                        "-"
                    } else {
                        &self.startup.command
                    })
                    .size(11.2)
                    .font(MONO_FONT)
                    .color(Color::from_rgb8(0xe2, 0xf7, 0xf5)),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(0x0b, 0x15, 0x1a))),
                    border: Border {
                        color: rim,
                        width: 1.8,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }),
                scrollable(vars_col).width(Length::Fill).height(Length::Fill),
            ]
            .spacing(8),
        )
        .padding([12, 14])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(Color::from_rgba(1.0, 1.0, 1.0, 0.7), rim));

        row![left, right]
            .spacing(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // --------------------- Setup Tab ---------------------

    fn view_setup<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, McMsg> {
        let rim = hex_color(&palette.sticker_border);
        let dark_teal = Color::from_rgb8(0x08, 0x3b, 0x3e);

        let url_in = text_input("https://panel.alstore.space", &self.setup_url)
            .on_input(McMsg::SetupUrlChanged)
            .padding([9, 14])
            .size(13.0)
            .style(move |_, _| light_input(rim, dark_teal));

        let key_hint = if self.cfg.has_credentials() {
            format!("Kosongkan untuk pakai key tersimpan ({})", self.cfg.masked_key())
        } else {
            "ptlc_xxxxxxxxxxxxxxxx...".into()
        };
        let key_in = text_input(&key_hint, &self.setup_key)
            .on_input(McMsg::SetupKeyChanged)
            .secure(true)
            .padding([9, 14])
            .size(13.0)
            .style(move |_, _| light_input(rim, dark_teal));

        let srv_in = text_input("ID server (opsional, otomatis pilih pertama)", &self.setup_server)
            .on_input(McMsg::SetupServerChanged)
            .padding([9, 14])
            .size(13.0)
            .style(move |_, _| light_input(rim, dark_teal));

        let save_btn = button(
            text(if self.busy {
                "Menyimpan..."
            } else {
                "Simpan & Hubungkan"
            })
            .size(13.0)
            .font(BOLD_FONT)
            .color(Color::WHITE),
        )
        .padding([10, 22])
        .on_press(McMsg::SetupSave)
        .style(move |_, _| btn_pill(dark_teal, rim, 2.0, 2.5));

        let form = container(
            column![
                text("Konfigurasi Panel Pterodactyl")
                    .size(16.0)
                    .font(BOLD_FONT)
                    .color(dark_teal),
                text("Panel URL").size(12.0).font(BOLD_FONT).color(dark_teal),
                url_in,
                text("Client API Key (ptlc_...)")
                    .size(12.0)
                    .font(BOLD_FONT)
                    .color(dark_teal),
                key_in,
                text("Server Identifier")
                    .size(12.0)
                    .font(BOLD_FONT)
                    .color(dark_teal),
                srv_in,
                Space::new().height(4.0),
                row![save_btn, Space::new().width(Length::Fill)],
            ]
            .spacing(8),
        )
        .padding([16, 20])
        .width(Length::FillPortion(1))
        .style(move |_| card_style(Color::WHITE, rim));

        let mut srv_list = column![].spacing(8).width(Length::Fill);
        if self.servers.is_empty() {
            srv_list = srv_list.push(
                text("Belum ada daftar server.")
                    .size(12.5)
                    .color(Color::from_rgb8(0x52, 0x73, 0x75)),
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
                                text(sv.name.as_str()).size(13.0).font(BOLD_FONT).color(dark_teal),
                                text(format!(
                                    "{} • {}:{} • {}",
                                    sv.identifier, sv.ip, sv.port, sv.node
                                ))
                                .size(11.0)
                                .font(MONO_FONT)
                                .color(Color::from_rgb8(0x52, 0x73, 0x75)),
                            ]
                            .spacing(2),
                            Space::new().width(Length::Fill),
                            if active {
                                text("AKTIF")
                                    .size(11.0)
                                    .font(BOLD_FONT)
                                    .color(Color::from_rgb8(0x15, 0x80, 0x3d))
                            } else {
                                text("Pilih")
                                    .size(11.0)
                                    .font(BOLD_FONT)
                                    .color(dark_teal)
                            },
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding([10, 14])
                    .width(Length::Fill)
                    .on_press(McMsg::SelectServer(id, name))
                    .style(move |_, _| {
                        btn_pill(
                            if active {
                                Color::from_rgb8(0xdc, 0xfc, 0xe7)
                            } else {
                                Color::WHITE
                            },
                            rim,
                            1.8,
                            1.5,
                        )
                    }),
                );
            }
        }

        let right = container(
            column![
                row![
                    text("Daftar Server")
                        .size(15.0)
                        .font(BOLD_FONT)
                        .color(dark_teal),
                    Space::new().width(Length::Fill),
                    button(text("Refresh").size(11.5).font(BOLD_FONT).color(dark_teal))
                        .padding([4, 12])
                        .on_press(McMsg::ServersRefresh)
                        .style(move |_, _| btn_pill(Color::WHITE, rim, 1.8, 1.5)),
                ]
                .align_y(Alignment::Center),
                scrollable(srv_list).width(Length::Fill).height(Length::Fill),
            ]
            .spacing(10),
        )
        .padding([16, 18])
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(move |_| card_style(Color::from_rgba(1.0, 1.0, 1.0, 0.72), rim));

        row![form, right]
            .spacing(14)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    // --------------------- 3D Snapshot Texture Renderer ---------------------

    fn ensure_snapshot(&mut self, palette: &ThemePalette) {
        if !self.tex_dirty {
            return;
        }
        self.tex_dirty = false;
        let Some(mut pm) = Pixmap::new(TAB_W as u32, TAB_H as u32) else {
            return;
        };
        let bg = color_from_hex(&palette.surface, (238, 247, 246), 255);
        let rim = color_from_hex(&palette.sticker_border, (0, 75, 74), 255);
        let accent = color_from_hex(&palette.primary, (128, 213, 211), 255);
        let dark = SkiaColor::from_rgba8(8, 59, 62, 255);
        let dark_txt = text_color_from_hex("#083b3e", (8, 59, 62), 255);
        let white = SkiaColor::WHITE;

        // Inner screen rect inside bezel
        fill_rounded_rect(&mut pm, 46.0, 18.0, TAB_W - 64.0, TAB_H - 36.0, 26.0, bg);
        stroke_rounded_rect(&mut pm, 46.0, 18.0, TAB_W - 64.0, TAB_H - 36.0, 26.0, 2.5, rim);

        // Header badge & tab bar
        fill_rounded_rect(&mut pm, 62.0, 32.0, 152.0, 36.0, 18.0, accent);
        stroke_rounded_rect(&mut pm, 62.0, 32.0, 152.0, 36.0, 18.0, 2.0, rim);
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pm,
            "MC TABLET",
            78.0,
            40.0,
            130.0,
            26.0,
            15.0,
            20.0,
            true,
            Align::Center,
            dark_txt,
        );

        let st_line = format!("{} • {}", compact(&self.display_name(), 22), self.state_label());
        fill_rounded_rect(&mut pm, 224.0, 32.0, 290.0, 36.0, 18.0, white);
        stroke_rounded_rect(&mut pm, 224.0, 32.0, 290.0, 36.0, 18.0, 2.0, rim);
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pm,
            &st_line,
            242.0,
            42.0,
            260.0,
            22.0,
            12.5,
            18.0,
            true,
            Align::Left,
            dark_txt,
        );

        // Tab bar pill
        fill_rounded_rect(&mut pm, 860.0, 32.0, 440.0, 36.0, 18.0, dark);
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pm,
            self.tab.label(),
            876.0,
            42.0,
            400.0,
            22.0,
            13.0,
            18.0,
            true,
            Align::Center,
            text_color_from_hex("#c7d4f0", (199, 212, 240), 255),
        );

        // Status strip
        fill_rounded_rect(&mut pm, 62.0, 78.0, 1020.0, 40.0, 20.0, white);
        stroke_rounded_rect(&mut pm, 62.0, 78.0, 1020.0, 40.0, 20.0, 2.0, rim);
        let mem_limit = self.effective_mem_limit();
        let metrics = format!(
            "CPU {:.1}%   RAM {} / {}   Players {}/{}   UP {}   Node: {}",
            self.res.cpu,
            fmt_bytes(self.res.memory_bytes),
            fmt_bytes(mem_limit),
            self.telemetry.online,
            self.telemetry.max,
            fmt_uptime(self.res.uptime_ms),
            if self.server.node.is_empty() { "-" } else { &self.server.node }
        );
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pm,
            &metrics,
            82.0,
            89.0,
            980.0,
            22.0,
            12.5,
            18.0,
            true,
            Align::Left,
            dark_txt,
        );

        // Power pills
        let p_cols = [
            white,
            SkiaColor::from_rgba8(136, 216, 210, 255),
            SkiaColor::from_rgba8(252, 196, 25, 255),
            SkiaColor::from_rgba8(248, 113, 113, 255),
        ];
        let p_lbls = ["Start", "Restart", "Stop", "Kill"];
        for i in 0..4 {
            let x = 1094.0 + (i as f32) * 88.0;
            fill_rounded_rect(&mut pm, x, 78.0, 80.0, 40.0, 20.0, p_cols[i]);
            stroke_rounded_rect(&mut pm, x, 78.0, 80.0, 40.0, 20.0, 2.0, rim);
            draw_text_into(
                &mut self.font_system,
                &mut self.swash_cache,
                &mut pm,
                p_lbls[i],
                x,
                89.0,
                80.0,
                22.0,
                12.5,
                18.0,
                true,
                Align::Center,
                dark_txt,
            );
        }

        // HUD bar
        fill_rounded_rect(&mut pm, 62.0, 128.0, 1384.0, 36.0, 14.0, dark);
        let hud = format!(
            "WORLD: {} • {}   |   TPS {:.1}   |   LOAD {:.0}%",
            self.telemetry.world_time,
            self.telemetry.weather,
            self.telemetry.tps,
            (self.res.cpu / (self.server.cpu_limit as f32).max(100.0) * 100.0).clamp(0.0, 100.0),
        );
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pm,
            &hud,
            80.0,
            137.0,
            900.0,
            22.0,
            12.0,
            18.0,
            true,
            Align::Left,
            text_color_from_hex("#e2f7f5", (226, 247, 245), 255),
        );

        // Body snapshot
        if self.tab == McTab::Backups {
            fill_rounded_rect(&mut pm, 62.0, 176.0, 1384.0, 686.0, 18.0, white);
            stroke_rounded_rect(&mut pm, 62.0, 176.0, 1384.0, 686.0, 18.0, 2.0, rim);
            for (i, b) in self.backups.iter().take(7).enumerate() {
                let y = 196.0 + (i as f32) * 86.0;
                fill_rounded_rect(&mut pm, 82.0, y, 1344.0, 72.0, 14.0, bg);
                stroke_rounded_rect(&mut pm, 82.0, y, 1344.0, 72.0, 14.0, 1.5, rim);
                draw_text_into(
                    &mut self.font_system,
                    &mut self.swash_cache,
                    &mut pm,
                    &format!("{}  —  {}", b.name, fmt_bytes(b.bytes)),
                    108.0,
                    y + 24.0,
                    1000.0,
                    24.0,
                    14.0,
                    20.0,
                    true,
                    Align::Left,
                    dark_txt,
                );
            }
        } else {
            fill_rounded_rect(
                &mut pm,
                62.0,
                176.0,
                1384.0,
                650.0,
                16.0,
                SkiaColor::from_rgba8(11, 21, 26, 255),
            );
            stroke_rounded_rect(&mut pm, 62.0, 176.0, 1384.0, 650.0, 16.0, 2.0, rim);
            let skip = self.console.len().saturating_sub(26);
            for (i, line) in self.console.iter().skip(skip).enumerate() {
                let y = 194.0 + (i as f32) * 23.0;
                draw_text_into(
                    &mut self.font_system,
                    &mut self.swash_cache,
                    &mut pm,
                    &compact(line, 132),
                    82.0,
                    y,
                    1340.0,
                    22.0,
                    12.5,
                    18.0,
                    false,
                    Align::Left,
                    text_color_from_hex("#d8eceb", (216, 236, 235), 255),
                );
            }
        }

        // Convert premultiplied BGRA/RGBA tiny-skia bytes -> straight RGBA for WGSL shader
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
        // Horizontal grid lines
        for i in 0..=4 {
            let y = 8.0 + (h - 16.0) * (i as f32 / 4.0);
            let line = Path::line(Point::new(0.0, y), Point::new(w, y));
            frame.stroke(
                &line,
                Stroke::default()
                    .with_color(Color::from_rgba(0.0, 0.3, 0.3, 0.14))
                    .with_width(1.0),
            );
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
        draw_series(&mut frame, self.ram, Color::from_rgb8(0x3b, 0x82, 0xf6));
        draw_series(&mut frame, self.cpu, Color::from_rgb8(0x0d, 0x94, 0x88));
        vec![frame.into_geometry()]
    }
}

// --------------------- UI Helpers ---------------------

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
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14))),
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

fn hud_chip<'a>(label: &'static str, msg: McMsg) -> Element<'a, McMsg> {
    button(
        text(label)
            .size(11.5)
            .font(BOLD_FONT)
            .color(Color::from_rgb8(0xe2, 0xf7, 0xf5)),
    )
    .padding([4, 12])
    .on_press(msg)
    .style(|_, st| button::Style {
        background: Some(Background::Color(if matches!(st, button::Status::Hovered) {
            Color::from_rgba(1.0, 1.0, 1.0, 0.2)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
        })),
        border: Border {
            color: Color::from_rgba(0.55, 0.9, 0.88, 0.35),
            width: 1.2,
            radius: 999.0.into(),
        },
        text_color: Color::WHITE,
        ..Default::default()
    })
    .into()
}

fn quick_chip<'a>(label: &'static str, cmd: &'static str, rim: Color, fg: Color) -> Element<'a, McMsg> {
    button(text(label).size(11.5).font(BOLD_FONT).color(fg))
        .padding([4, 12])
        .on_press(McMsg::QuickCmd(cmd))
        .style(move |_, st| {
            let bg = if matches!(st, button::Status::Hovered) {
                Color::from_rgb8(0xdc, 0xf7, 0xf4)
            } else {
                Color::WHITE
            };
            btn_pill(bg, rim, 1.8, 1.5)
        })
        .into()
}

fn power_btn<'a>(
    label: &'static str,
    bg: Color,
    fg: Color,
    rim: Color,
    sig: &'static str,
) -> Element<'a, McMsg> {
    button(text(label).size(12.5).font(BOLD_FONT).color(fg))
        .padding([8, 18])
        .on_press(McMsg::Power(sig))
        .style(move |_, st| {
            let c = if matches!(st, button::Status::Hovered | button::Status::Pressed) {
                mix(bg, Color::WHITE, 0.22)
            } else {
                bg
            };
            btn_pill(c, rim, 2.0, 2.0)
        })
        .into()
}

fn stat_card<'a, M: 'a>(
    title: &'static str,
    val: String,
    sub: String,
    frac: f32,
    bar_col: Color,
    rim: Color,
    fg: Color,
) -> Element<'a, M> {
    let mut c = column![
        text(title)
            .size(11.0)
            .font(BOLD_FONT)
            .color(Color::from_rgb8(0x52, 0x73, 0x75)),
        text(val).size(22.0).font(BOLD_FONT).color(fg),
        text(sub)
            .size(11.5)
            .font(MONO_FONT)
            .color(Color::from_rgb8(0x33, 0x5b, 0x5e)),
    ]
    .spacing(4);
    if frac > 0.0 {
        c = c.push(hud_gauge(frac, bar_col, 240.0));
    }
    container(c)
        .padding([12, 16])
        .width(Length::FillPortion(1))
        .style(move |_| card_style(Color::WHITE, rim))
        .into()
}

fn kv_row<'a, M: 'a>(k: &'static str, v: &str, fg: Color) -> Element<'a, M> {
    row![
        text(k)
            .size(12.0)
            .font(BOLD_FONT)
            .color(Color::from_rgb8(0x52, 0x73, 0x75))
            .width(Length::Fixed(100.0)),
        text(v.to_string()).size(12.0).font(MONO_FONT).color(fg),
    ]
    .spacing(8)
    .into()
}

fn console_line_color(line: &str) -> Color {
    let l = line.to_ascii_lowercase();
    if l.contains("error") || l.contains("exception") || l.contains("severe") || l.contains("failed") {
        Color::from_rgb8(0xf8, 0x71, 0x71)
    } else if l.contains("warn") || l.contains("left the game") {
        Color::from_rgb8(0xfb, 0xbf, 0x24)
    } else if l.contains("joined the game") || l.contains("done (") || l.contains("tps from") {
        Color::from_rgb8(0x4a, 0xde, 0x80)
    } else if line.starts_with('>') || l.contains("issued server command") {
        Color::from_rgb8(0x67, 0xe8, 0xf9)
    } else {
        Color::from_rgb8(0xd8, 0xec, 0xeb)
    }
}

fn pill_style(bg: Color, rim: Color, bw: f32, sy: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: rim,
            width: bw,
            radius: 999.0.into(),
        },
        shadow: hard_shadow(rim, 0.0, sy),
        ..Default::default()
    }
}

fn card_style(bg: Color, rim: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: rim,
            width: 1.8,
            radius: 16.0.into(),
        },
        ..Default::default()
    }
}

fn btn_pill(bg: Color, rim: Color, bw: f32, sy: f32) -> button::Style {
    button::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: rim,
            width: bw,
            radius: 999.0.into(),
        },
        shadow: hard_shadow(rim, 0.0, sy),
        text_color: Color::from_rgb8(0x08, 0x3b, 0x3e),
        ..Default::default()
    }
}

fn light_input(rim: Color, fg: Color) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::WHITE),
        border: Border {
            color: rim,
            width: 1.8,
            radius: 12.0.into(),
        },
        icon: rim,
        placeholder: Color::from_rgb8(0x64, 0x86, 0x88),
        value: fg,
        selection: Color::from_rgba(0.35, 0.85, 0.82, 0.35),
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
