use crate::config::{local_hm_and_date, read_proc_net_totals};
use crate::omni::{
    OmniAction, OmniBanner, OmniItem, build_omni_banner, build_omni_items, is_omni_list_mode,
};
use crate::phone_math::{DEFAULT_PITCH, DEFAULT_YAW, PhonePose};
use crate::phone_renderer::{PhoneChassisCanvas, PhoneScreenShader, PhoneUiEvent};
use crate::phone_screen::{OMNI_ROW_H, PhoneHit, PhoneScreenRenderer};
use iced::widget::canvas::{self, Canvas};
use iced::widget::{Shader, stack};
use iced::{Element, Length};
use std::sync::Arc;
use std::time::Instant;
use wibu_proto::{AppEntry, AppKind, ClipboardItem, NiriSnapshot, ThemePalette};

pub const GRID_COLS: usize = 4;

const OPEN_ANIM_SECS: f32 = 0.42;
const CLOSE_ANIM_SECS: f32 = 0.34;
const ENTER_LIFT_PX: f32 = 460.0;
const EXIT_DROP_PX: f32 = 820.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherFilter {
    All,
    Web,
    Panel,
}

impl LauncherFilter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Web,
            Self::Web => Self::Panel,
            Self::Panel => Self::All,
        }
    }

    pub fn toggle(self, target: Self) -> Self {
        if self == target { Self::All } else { target }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AnimTickResult {
    pub changed_chassis: bool,
    pub finished_close: bool,
}

pub struct LauncherState {
    pub apps: Vec<AppEntry>,
    pub niri: NiriSnapshot,
    pub clips: Vec<ClipboardItem>,
    pub tr_cache: Option<(String, String)>,
    pub tr_loading: bool,
    pub query: String,
    pub filter: LauncherFilter,
    pub selected_idx: usize,
    pub hover_idx: Option<usize>,
    pub key_nav: bool,
    pub scroll_y: f32,
    pub target_scroll_y: f32,
    pub base_pose: PhonePose,
    pub target_pose: PhonePose,
    pub render_pose: PhonePose,
    pub y_lift: f32,
    open_pending: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    last_tick: Instant,
    pub renderer: PhoneScreenRenderer,
    pub frame_pixels: Arc<Vec<u8>>,
    pub tex_gen: u64,
    net_last: (u64, u64),
    net_last_at: Instant,
    pub down_bps: u64,
    pub up_bps: u64,
}

impl LauncherState {
    pub fn new(apps: Vec<AppEntry>, palette: &ThemePalette, flat: bool) -> Self {
        let base_pose = if flat {
            PhonePose {
                yaw: 0.0,
                pitch: 0.0,
                roll: 0.0,
            }
        } else {
            PhonePose {
                yaw: DEFAULT_YAW,
                pitch: DEFAULT_PITCH,
                roll: 0.0,
            }
        };
        let now = Instant::now();
        let mut st = Self {
            apps,
            niri: NiriSnapshot::default(),
            clips: Vec::new(),
            tr_cache: None,
            tr_loading: false,
            query: String::new(),
            filter: LauncherFilter::All,
            selected_idx: 0,
            hover_idx: None,
            key_nav: false,
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            base_pose,
            target_pose: base_pose,
            render_pose: base_pose,
            y_lift: 0.0,
            open_pending: false,
            open_started: None,
            close_started: None,
            last_tick: now,
            renderer: PhoneScreenRenderer::new(),
            frame_pixels: Arc::new(Vec::new()),
            tex_gen: 0,
            net_last: read_proc_net_totals(),
            net_last_at: now,
            down_bps: 0,
            up_bps: 0,
        };
        st.renderer.prewarm_icons(&st.apps, 28);
        st.redraw_screen(palette);
        st
    }

    pub fn start_open_animation(&mut self, palette: &ThemePalette, surface_ready: bool) {
        self.query.clear();
        self.filter = LauncherFilter::All;
        self.selected_idx = 0;
        self.hover_idx = None;
        self.key_nav = false;
        self.scroll_y = 0.0;
        self.target_scroll_y = 0.0;
        self.close_started = None;
        let now = Instant::now();
        if surface_ready {
            // Persistent pre-warmed surface is already mapped -> start on Frame 0!
            self.open_pending = false;
            self.open_started = Some(now);
        } else {
            self.open_started = None;
            self.open_pending = true;
        }
        self.last_tick = now;
        self.y_lift = ENTER_LIFT_PX;
        self.render_pose = PhonePose {
            yaw: self.base_pose.yaw - 15.0,
            pitch: self.base_pose.pitch + 9.0,
            roll: 9.0,
        };
        self.redraw_screen(palette);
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
        self.close_started = Some(Instant::now());
        self.last_tick = Instant::now();
        true
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn is_transitioning(&self) -> bool {
        self.open_pending || self.open_started.is_some() || self.close_started.is_some()
    }

    pub fn has_active_animation(&self) -> bool {
        self.open_pending
            || self.open_started.is_some()
            || self.close_started.is_some()
            || (self.scroll_y - self.target_scroll_y).abs() > 0.35
            || (self.base_pose.yaw - self.target_pose.yaw).abs() > 0.08
            || (self.base_pose.pitch - self.target_pose.pitch).abs() > 0.08
    }

    pub fn step_animations(&mut self, now: Instant, palette: &ThemePalette) -> AnimTickResult {
        if self.open_pending && self.open_started.is_none() {
            if now.saturating_duration_since(self.last_tick) < std::time::Duration::from_millis(120) {
                return AnimTickResult::default();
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

        let mut res = AnimTickResult::default();
        let prev_lift = self.y_lift;
        let prev_pose = self.render_pose;
        let was_moving = self.open_started.is_some() || self.close_started.is_some();

        let pose_alpha = 1.0 - (-dt * 14.0).exp();
        self.base_pose.yaw += (self.target_pose.yaw - self.base_pose.yaw) * pose_alpha;
        self.base_pose.pitch += (self.target_pose.pitch - self.base_pose.pitch) * pose_alpha;
        if (self.base_pose.yaw - self.target_pose.yaw).abs() <= 0.08 {
            self.base_pose.yaw = self.target_pose.yaw;
        }
        if (self.base_pose.pitch - self.target_pose.pitch).abs() <= 0.08 {
            self.base_pose.pitch = self.target_pose.pitch;
        }

        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_ANIM_SECS).clamp(0.0, 1.0);
            let lift_k = ease_out_back(t, 0.95);
            let tilt_k = ease_out_cubic(t);
            self.y_lift = (1.0 - lift_k) * ENTER_LIFT_PX;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw - (1.0 - tilt_k) * 15.0,
                pitch: self.base_pose.pitch + (1.0 - tilt_k) * 9.0,
                roll: (1.0 - tilt_k) * 9.0,
            };
            if t >= 1.0 {
                self.open_started = None;
                self.y_lift = 0.0;
                self.render_pose = self.base_pose;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_ANIM_SECS).clamp(0.0, 1.0);
            // Smooth acceleration all the way below the bottom edge (820px > 714px visible height)
            let drop_k = t * t * (0.45 + 0.55 * t);
            let tilt_k = ease_out_cubic(t);
            self.y_lift = drop_k * EXIT_DROP_PX;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw - tilt_k * 14.0,
                pitch: self.base_pose.pitch + tilt_k * 8.0,
                roll: tilt_k * 11.0,
            };
            if t >= 1.0 {
                self.close_started = None;
                res.finished_close = true;
            }
        } else {
            self.y_lift = 0.0;
            self.render_pose = self.base_pose;
        }

        let still_moving = self.open_started.is_some() || self.close_started.is_some();
        if (self.y_lift - prev_lift).abs() > 0.05
            || (self.render_pose.yaw - prev_pose.yaw).abs() > 0.02
            || (self.render_pose.pitch - prev_pose.pitch).abs() > 0.02
            || (self.render_pose.roll - prev_pose.roll).abs() > 0.02
            || (was_moving && !still_moving)
        {
            res.changed_chassis = true;
        }

        let scroll_diff = self.target_scroll_y - self.scroll_y;
        if scroll_diff.abs() > 0.35 {
            let scroll_alpha = 1.0 - (-dt * 18.0).exp();
            self.scroll_y += scroll_diff * scroll_alpha;
            if (self.target_scroll_y - self.scroll_y).abs() <= 0.35 {
                self.scroll_y = self.target_scroll_y;
            }
            self.redraw_screen(palette);
        }

        res
    }

    pub fn set_apps(&mut self, apps: Vec<AppEntry>, palette: &ThemePalette) {
        self.apps = apps;
        self.renderer.prewarm_icons(&self.apps, 28);
        self.clamp_selection();
        self.redraw_screen(palette);
    }

    pub fn reset_pose(&mut self) {
        self.target_pose = PhonePose {
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            roll: 0.0,
        };
    }

    pub fn tick_metrics(&mut self, palette: &ThemePalette) {
        let now = Instant::now();
        let dt = now.duration_since(self.net_last_at).as_secs_f64();
        let cur = read_proc_net_totals();
        if dt >= 0.4 {
            self.down_bps = ((cur.0.saturating_sub(self.net_last.0)) as f64 / dt) as u64;
            self.up_bps = ((cur.1.saturating_sub(self.net_last.1)) as f64 / dt) as u64;
            self.net_last = cur;
            self.net_last_at = now;
        }
        self.redraw_screen(palette);
    }

    pub fn filtered(&self) -> Vec<&AppEntry> {
        filter_entries(&self.apps, &self.query, self.filter)
    }

    pub fn omni_mode(&self) -> bool {
        is_omni_list_mode(&self.query)
    }

    pub fn tr_pair(&self) -> Option<(&str, &str)> {
        self.tr_cache
            .as_ref()
            .map(|(q, t)| (q.as_str(), t.as_str()))
    }

    pub fn omni_banner(&self) -> Option<OmniBanner> {
        build_omni_banner(&self.query, &self.niri, self.tr_pair(), self.tr_loading)
    }

    pub fn omni_items(&self) -> Vec<OmniItem> {
        if self.omni_mode() {
            build_omni_items(&self.query, &self.niri, &self.clips, self.tr_pair())
        } else {
            Vec::new()
        }
    }

    pub fn selected_omni_action(&self) -> Option<OmniAction> {
        if self.omni_mode() {
            let items = self.omni_items();
            return items
                .get(self.selected_idx)
                .map(|it| it.action.clone())
                .or_else(|| self.omni_banner().and_then(|b| b.action));
        }
        None
    }

    pub fn clamp_selection(&mut self) {
        let has_banner = self.omni_banner().is_some();
        if self.omni_mode() {
            let len = self.omni_items().len();
            if len == 0 {
                self.selected_idx = 0;
            } else if self.selected_idx >= len {
                self.selected_idx = len - 1;
            }
            let max_s = PhoneScreenRenderer::max_scroll_omni(len, has_banner);
            self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_s);
            self.scroll_y = self.scroll_y.clamp(0.0, max_s);
            return;
        }
        let items = self.filtered();
        let len = items.len();
        if len == 0 {
            self.selected_idx = 0;
        } else if self.selected_idx >= len {
            self.selected_idx = len - 1;
        }
        let max_s = PhoneScreenRenderer::max_scroll(len, has_banner);
        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_s);
        self.scroll_y = self.scroll_y.clamp(0.0, max_s);
    }

    pub fn ensure_visible(&mut self) {
        let has_banner = self.omni_banner().is_some();
        let grid_top = PhoneScreenRenderer::grid_top(has_banner);
        let vp_h = 1178.0 - grid_top;
        if self.omni_mode() {
            let row_top = (self.selected_idx as f32) * OMNI_ROW_H;
            let row_bot = row_top + OMNI_ROW_H;
            if row_top < self.target_scroll_y {
                self.target_scroll_y = row_top;
            } else if row_bot > self.target_scroll_y + vp_h {
                self.target_scroll_y = row_bot - vp_h;
            }
            let max_s = PhoneScreenRenderer::max_scroll_omni(self.omni_items().len(), has_banner);
            self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_s);
            return;
        }
        let cell_h = 152.0_f32;
        let row = (self.selected_idx / GRID_COLS) as f32;
        let row_top = row * cell_h;
        let row_bot = row_top + cell_h;
        if row_top < self.target_scroll_y {
            self.target_scroll_y = row_top;
        } else if row_bot > self.target_scroll_y + vp_h {
            self.target_scroll_y = row_bot - vp_h;
        }
        let len = self.filtered().len();
        let max_s = PhoneScreenRenderer::max_scroll(len, has_banner);
        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_s);
    }

    pub fn move_selection(&mut self, dx: isize, dy: isize, palette: &ThemePalette) {
        if self.omni_mode() {
            let len = self.omni_items().len();
            if len == 0 {
                self.selected_idx = 0;
                return;
            }
            self.key_nav = true;
            let step = if dy != 0 { dy } else { dx };
            let next = (self.selected_idx as isize + step).clamp(0, len as isize - 1) as usize;
            self.selected_idx = next;
            self.ensure_visible();
            self.redraw_screen(palette);
            return;
        }
        let len = self.filtered().len();
        if len == 0 {
            self.selected_idx = 0;
            return;
        }
        self.key_nav = true;
        let delta = dx + dy * (GRID_COLS as isize);
        let cur = self.selected_idx as isize;
        let next = cur + delta;
        if next >= 0 && (next as usize) < len {
            self.selected_idx = next as usize;
        } else if delta > 0 && dy != 0 {
            self.selected_idx = len - 1;
        }
        self.ensure_visible();
        self.redraw_screen(palette);
    }

    pub fn selected_entry(&self) -> Option<&AppEntry> {
        if self.omni_mode() {
            return None;
        }
        let items = self.filtered();
        items.get(self.selected_idx).copied()
    }

    pub fn hit_test_face(&self, fx: f32, fy: f32) -> PhoneHit {
        let items = self.filtered();
        let omni_mode = self.omni_mode();
        let omni_count = if omni_mode { self.omni_items().len() } else { 0 };
        let has_banner = self.omni_banner().is_some();
        PhoneScreenRenderer::hit_test(
            &items,
            omni_mode,
            omni_count,
            has_banner,
            &self.query,
            self.scroll_y,
            fx,
            fy,
        )
    }

    pub fn handle_scroll(&mut self, dy: f32) {
        let has_banner = self.omni_banner().is_some();
        let max_s = if self.omni_mode() {
            PhoneScreenRenderer::max_scroll_omni(self.omni_items().len(), has_banner)
        } else {
            PhoneScreenRenderer::max_scroll(self.filtered().len(), has_banner)
        };
        self.target_scroll_y = (self.target_scroll_y + dy).clamp(0.0, max_s);
    }

    pub fn handle_hover(&mut self, face: Option<(f32, f32)>, palette: &ThemePalette) {
        let next_hover = match face {
            Some((fx, fy)) => match self.hit_test_face(fx, fy) {
                PhoneHit::AppTile(idx) | PhoneHit::OmniRow(idx) => Some(idx),
                _ => None,
            },
            None => None,
        };
        if next_hover != self.hover_idx {
            self.hover_idx = next_hover;
            self.redraw_screen(palette);
        }
    }

    pub fn redraw_screen(&mut self, palette: &ThemePalette) {
        let (hm, date) = local_hm_and_date();
        let items = filter_entries(&self.apps, &self.query, self.filter);
        let omni_mode = self.omni_mode();
        let omni_banner = self.omni_banner();
        let omni_items = self.omni_items();
        let bytes = self.renderer.render(crate::phone_screen::ScreenRenderArgs {
            apps: &items,
            omni_mode,
            omni_banner: omni_banner.as_ref(),
            omni_items: &omni_items,
            query: &self.query,
            filter: self.filter,
            selected_idx: self.selected_idx,
            hover_idx: self.hover_idx,
            key_nav: self.key_nav,
            scroll_y: self.scroll_y,
            clock_hm: &hm,
            date_str: &date,
            down_bps: self.down_bps,
            up_bps: self.up_bps,
            palette,
        });
        self.frame_pixels = Arc::new(bytes);
        self.tex_gen = self.tex_gen.wrapping_add(1);
    }

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        cache: &'a canvas::Cache,
    ) -> Element<'a, PhoneUiEvent> {
        let chassis = Canvas::new(PhoneChassisCanvas {
            orientation: crate::phone_math::PhoneOrientation::Portrait,
            pose: self.render_pose,
            x_shift: 0.0,
            y_lift: self.y_lift,
            peek_fraction: 0.85,
            center_vertical: false,
            moving: self.has_active_animation(),
            palette,
            cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let screen = Shader::new(PhoneScreenShader {
            orientation: crate::phone_math::PhoneOrientation::Portrait,
            pose: self.render_pose,
            x_shift: 0.0,
            y_lift: self.y_lift,
            peek_fraction: 0.85,
            center_vertical: false,
            tex_gen: self.tex_gen,
            pixels: Arc::clone(&self.frame_pixels),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        stack![chassis, screen].into()
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn ease_out_back(t: f32, overshoot: f32) -> f32 {
    let s = overshoot;
    let inv = t - 1.0;
    1.0 + (s + 1.0) * inv.powi(3) + s * inv.powi(2)
}

fn filter_entries<'a>(apps: &'a [AppEntry], query: &str, filter: LauncherFilter) -> Vec<&'a AppEntry> {
    let q = query.trim().to_ascii_lowercase();
    let terms: Vec<&str> = q.split_whitespace().collect();

    let mut scored: Vec<(i32, &'a AppEntry)> = apps
        .iter()
        .filter(|app| match filter {
            LauncherFilter::All => true,
            LauncherFilter::Web => app.kind == AppKind::Web,
            LauncherFilter::Panel => app.kind == AppKind::Panel,
        })
        .filter_map(|app| {
            if terms.is_empty() {
                return Some((0, app));
            }
            let score = score_entry(app, &q, &terms)?;
            Some((score, app))
        })
        .collect();

    if !terms.is_empty() {
        scored.sort_by(|(sa, a), (sb, b)| {
            sb.cmp(sa)
                .then_with(|| b.launch_count.cmp(&a.launch_count))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
    }
    scored.into_iter().map(|(_, e)| e).collect()
}

fn score_entry(app: &AppEntry, full_q: &str, terms: &[&str]) -> Option<i32> {
    let name_low = app.name.to_ascii_lowercase();
    let kw_low = app.keywords.to_ascii_lowercase();
    for term in terms {
        if !name_low.contains(term) && !kw_low.contains(term) {
            return None;
        }
    }
    let mut score = 10;
    if name_low == full_q {
        score += 500;
    } else if name_low.starts_with(full_q) {
        score += 240;
    } else if name_low.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(full_q)) {
        score += 140;
    } else if name_low.contains(full_q) {
        score += 80;
    }
    if app.kind == AppKind::Panel {
        score += 6;
    }
    Some(score)
}
