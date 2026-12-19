use crate::calc::evaluate_calc;
use crate::config::{local_hm_and_date, read_proc_net_totals};
use crate::phone_math::{DEFAULT_PITCH, DEFAULT_YAW, PhonePose};
use crate::phone_renderer::{PhoneChassisCanvas, PhoneScreenShader, PhoneUiEvent};
use crate::phone_screen::{PhoneHit, PhoneScreenRenderer};
use iced::widget::canvas::{self, Canvas};
use iced::widget::{Shader, stack};
use iced::{Element, Length};
use std::sync::Arc;
use std::time::Instant;
use wibu_proto::{AppEntry, AppKind, ThemePalette};

pub const GRID_COLS: usize = 4;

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

pub struct LauncherState {
    pub apps: Vec<AppEntry>,
    pub query: String,
    pub filter: LauncherFilter,
    pub selected_idx: usize,
    pub hover_idx: Option<usize>,
    pub key_nav: bool,
    pub scroll_y: f32,
    pub pose: PhonePose,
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
        let pose = if flat {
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
        let mut st = Self {
            apps,
            query: String::new(),
            filter: LauncherFilter::All,
            selected_idx: 0,
            hover_idx: None,
            key_nav: false,
            scroll_y: 0.0,
            pose,
            renderer: PhoneScreenRenderer::new(),
            frame_pixels: Arc::new(Vec::new()),
            tex_gen: 0,
            net_last: read_proc_net_totals(),
            net_last_at: Instant::now(),
            down_bps: 0,
            up_bps: 0,
        };
        st.redraw_screen(palette);
        st
    }

    pub fn set_apps(&mut self, apps: Vec<AppEntry>, palette: &ThemePalette) {
        self.apps = apps;
        self.clamp_selection();
        self.redraw_screen(palette);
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

    pub fn clamp_selection(&mut self) {
        let items = self.filtered();
        let len = items.len();
        if len == 0 {
            self.selected_idx = 0;
        } else if self.selected_idx >= len {
            self.selected_idx = len - 1;
        }
        let has_calc = evaluate_calc(&self.query).is_some();
        let max_s = PhoneScreenRenderer::max_scroll(len, has_calc);
        self.scroll_y = self.scroll_y.clamp(0.0, max_s);
    }

    pub fn ensure_visible(&mut self) {
        let has_calc = evaluate_calc(&self.query).is_some();
        let grid_top = PhoneScreenRenderer::grid_top(has_calc);
        let cell_h = 152.0_f32;
        let vp_h = 1178.0 - grid_top;
        let row = (self.selected_idx / GRID_COLS) as f32;
        let row_top = row * cell_h;
        let row_bot = row_top + cell_h;
        if row_top < self.scroll_y {
            self.scroll_y = row_top;
        } else if row_bot > self.scroll_y + vp_h {
            self.scroll_y = row_bot - vp_h;
        }
        self.clamp_selection();
    }

    pub fn move_selection(&mut self, dx: isize, dy: isize, palette: &ThemePalette) {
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
        let items = self.filtered();
        items.get(self.selected_idx).copied()
    }

    pub fn hit_test_face(&self, fx: f32, fy: f32) -> PhoneHit {
        let items = self.filtered();
        PhoneScreenRenderer::hit_test(&items, &self.query, self.scroll_y, fx, fy)
    }

    pub fn handle_scroll(&mut self, dy: f32, palette: &ThemePalette) {
        let len = self.filtered().len();
        let has_calc = evaluate_calc(&self.query).is_some();
        let max_s = PhoneScreenRenderer::max_scroll(len, has_calc);
        let next = (self.scroll_y + dy).clamp(0.0, max_s);
        if (next - self.scroll_y).abs() > 0.25 {
            self.scroll_y = next;
            self.redraw_screen(palette);
        }
    }

    pub fn handle_hover(&mut self, face: Option<(f32, f32)>, palette: &ThemePalette) {
        let next_hover = match face {
            Some((fx, fy)) => match self.hit_test_face(fx, fy) {
                PhoneHit::AppTile(idx) => Some(idx),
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
        let bytes = self.renderer.render(crate::phone_screen::ScreenRenderArgs {
            apps: &items,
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
            pose: self.pose,
            palette,
            cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let screen = Shader::new(PhoneScreenShader {
            pose: self.pose,
            tex_gen: self.tex_gen,
            pixels: Arc::clone(&self.frame_pixels),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        stack![chassis, screen].into()
    }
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
