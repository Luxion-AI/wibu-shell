//! SekaiPop Multi-Display Visual Studio (`wibu-ctl ui display` / `Mod+Shift+D` / `Fn+F7`).
//!
//! Features:
//! - Interactive drag-and-drop multi-monitor blueprint canvas with magnetic edge & center snapping
//! - 1-click quick layouts (`Extend Right`, `Extend Left`, `Extend Above`, `External Only`, `Laptop Only`, `Align`)
//! - Deduplicated Resolution + Refresh Rate pickers (cleanly handles 27+ TV/monitor modes!)
//! - Per-monitor Power ON/OFF toggle (safely prevents disabling the last active display), Scale, Rotation & VRR
//! - Auto-Hotplug Profiles sidebar (auto-applies saved layout whenever you plug/unplug displays)
//! - 15-second auto-revert safety countdown so a bad TV/projector mode never leaves you stuck!

use crate::anim::Spring1D;
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_keycap, sekai_pill_btn, sekai_plate, sticker_text,
};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Fill, Frame, Path, Stroke};
use iced::widget::{Space, button, column, container, float, mouse_area, row, scrollable, stack, text};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Length, Padding, Point, Rectangle, Shadow,
    Size, Vector,
};
use std::time::{Duration, Instant};
use wibu_proto::{
    DisplayManagerSnapshot, DisplayOutputSpec, DisplayProfile, NiriOutputInfo, NiriOutputMode,
    ThemePalette,
};

const STUDIO_W: f32 = 950.0;
const CANVAS_H: f32 = 228.0;
const SNAP_THRESHOLD_LOGICAL: f32 = 84.0;
const SAFETY_REVERT_SECS: u64 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickLayoutPreset {
    ExtendRight,
    ExtendLeft,
    ExtendAbove,
    ExternalOnly,
    LaptopOnly,
    AlignSnap,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SnapGuide {
    Vertical(f32),
    Horizontal(f32),
}

#[derive(Debug, Clone)]
pub struct DisplayDraft {
    pub name: String,
    pub make: String,
    pub model: String,
    pub physical_w_mm: u32,
    pub physical_h_mm: u32,
    pub modes: Vec<NiriOutputMode>,
    pub vrr_supported: bool,
    pub enabled: bool,
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub transform: String,
    pub vrr: String,
    pub brightness: u8,
    pub temp_k: u32,
}

impl DisplayDraft {
    pub fn from_output(o: &NiriOutputInfo) -> Self {
        let mode = o
            .current_mode
            .and_then(|idx| o.modes.get(idx))
            .or_else(|| o.modes.iter().find(|m| m.is_preferred))
            .or_else(|| o.modes.first());
        let (width, height, refresh_mhz) = mode
            .map(|m| (m.width, m.height, m.refresh_mhz))
            .unwrap_or((
                o.logical_w.max(1920),
                o.logical_h.max(1080),
                60_000,
            ));
        Self {
            name: o.name.clone(),
            make: o.make.clone(),
            model: o.model.clone(),
            physical_w_mm: o.physical_w_mm,
            physical_h_mm: o.physical_h_mm,
            modes: o.modes.clone(),
            vrr_supported: o.vrr_supported,
            enabled: o.enabled,
            width,
            height,
            refresh_mhz,
            scale: if o.scale > 0.1 { o.scale } else { 1.0 },
            x: o.x,
            y: o.y,
            transform: if o.transform.is_empty() {
                "Normal".into()
            } else {
                o.transform.clone()
            },
            vrr: if o.vrr_enabled {
                "on".into()
            } else {
                "off".into()
            },
            brightness: o.brightness.clamp(1, 100),
            temp_k: if o.temp_k == 0 {
                6500
            } else {
                o.temp_k.clamp(2700, 6500)
            },
        }
    }

    pub fn is_laptop_panel(&self) -> bool {
        self.name.starts_with("eDP") || self.name.starts_with("LVDS")
    }

    pub fn is_rotated_90(&self) -> bool {
        matches!(
            self.transform.to_ascii_lowercase().as_str(),
            "90" | "270" | "flipped-90" | "flipped90" | "flipped-270" | "flipped270"
        )
    }

    pub fn logical_size(&self) -> (f32, f32) {
        let sc = self.scale.clamp(0.5, 4.0) as f32;
        let w = (self.width as f32 / sc).max(320.0);
        let h = (self.height as f32 / sc).max(200.0);
        if self.is_rotated_90() {
            (h, w)
        } else {
            (w, h)
        }
    }

    pub fn diagonal_inches(&self) -> Option<f32> {
        if self.physical_w_mm < 50 || self.physical_h_mm < 50 {
            return None;
        }
        let diag_mm = ((self.physical_w_mm as f32).powi(2) + (self.physical_h_mm as f32).powi(2))
            .sqrt();
        Some(diag_mm / 25.4)
    }

    pub fn short_model(&self) -> String {
        let m = self.model.trim();
        if !m.is_empty() {
            return m.chars().take(18).collect();
        }
        let mk = self.make.trim();
        if !mk.is_empty() {
            return mk.chars().take(18).collect();
        }
        if self.is_laptop_panel() {
            "Built-in Panel".into()
        } else {
            "External Display".into()
        }
    }

    pub fn mode_spec(&self) -> String {
        let hz = (self.refresh_mhz as f64) / 1000.0;
        format!("{}x{}@{:.3}", self.width, self.height, hz)
    }

    pub fn to_spec(&self) -> DisplayOutputSpec {
        DisplayOutputSpec {
            name: self.name.clone(),
            enabled: self.enabled,
            mode: Some(self.mode_spec()),
            scale: self.scale,
            x: self.x,
            y: self.y,
            transform: self.transform.clone(),
            vrr: if self.vrr_supported {
                self.vrr.clone()
            } else {
                "off".into()
            },
        }
    }

    /// Deduplicated unique `(width, height)` resolutions sorted highest pixel count first.
    pub fn unique_resolutions(&self) -> Vec<(u32, u32)> {
        let mut res: Vec<(u32, u32)> = Vec::new();
        for m in &self.modes {
            if !res.contains(&(m.width, m.height)) {
                res.push((m.width, m.height));
            }
        }
        res.sort_by(|a, b| {
            let pa = u64::from(a.0) * u64::from(a.1);
            let pb = u64::from(b.0) * u64::from(b.1);
            pb.cmp(&pa).then_with(|| b.0.cmp(&a.0))
        });
        if res.is_empty() {
            res.push((self.width, self.height));
        }
        res
    }

    /// All refresh rates (in mHz, deduplicated, sorted highest first) for the active `(width, height)`.
    pub fn rates_for_current_res(&self) -> Vec<u32> {
        let mut rates: Vec<u32> = self
            .modes
            .iter()
            .filter(|m| m.width == self.width && m.height == self.height)
            .map(|m| m.refresh_mhz)
            .collect();
        rates.sort_by(|a, b| b.cmp(a));
        rates.dedup();
        if rates.is_empty() {
            rates.push(self.refresh_mhz);
        }
        rates
    }
}

#[derive(Debug, Clone)]
pub enum DisplayMsg {
    Noop,
    Close,
    Refresh,
    SelectMonitor(usize),
    DragMove {
        idx: usize,
        x: i32,
        y: i32,
        guides: Vec<SnapGuide>,
    },
    DragEnd,
    ApplyPreset(QuickLayoutPreset),
    ToggleEnabled,
    SetPrimary(String),
    SetResolution(u32, u32),
    SetRefresh(u32),
    SetScale(f64),
    SetTransform(String),
    SetVrr(String),
    SetBrightness(u8),
    StepBrightness(i16),
    SetTempK(u32),
    ResetDraft,
    ApplyBatch { persist: bool },
    ConfirmKeep,
    RevertSafety,
    ApplySavedProfile(String),
    DeleteSavedProfile(String),
    ToggleAutoHotplug,
    ToggleAutoOpenNew,
}

#[derive(Debug, Clone)]
struct SafetyRevertState {
    previous: Vec<DisplayOutputSpec>,
    persist_on_keep: bool,
    deadline: Instant,
}

pub struct DisplayStudioState {
    pub live_outputs: Vec<NiriOutputInfo>,
    pub drafts: Vec<DisplayDraft>,
    pub selected: usize,
    pub primary_output: String,
    pub profiles: Vec<DisplayProfile>,
    pub current_fingerprint: String,
    pub auto_hotplug: bool,
    pub auto_open_on_new: bool,
    pub dirty: bool,
    pub busy: bool,
    pub status: Option<String>,
    snap_guides: Vec<SnapGuide>,
    safety: Option<SafetyRevertState>,
    open_spring: Spring1D,
    closing: bool,
    last_tick: Option<Instant>,
}

impl Default for DisplayStudioState {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayStudioState {
    pub fn new() -> Self {
        Self {
            live_outputs: Vec::new(),
            drafts: Vec::new(),
            selected: 0,
            primary_output: String::new(),
            profiles: Vec::new(),
            current_fingerprint: String::new(),
            auto_hotplug: true,
            auto_open_on_new: false,
            dirty: false,
            busy: false,
            status: None,
            snap_guides: Vec::new(),
            safety: None,
            open_spring: Spring1D::new(0.0, 320.0, 24.0),
            closing: false,
            last_tick: None,
        }
    }

    pub fn start_open(&mut self) {
        self.closing = false;
        self.snap_guides.clear();
        self.open_spring.stiffness = 320.0;
        self.open_spring.damping = 24.0;
        self.open_spring.snap(0.0);
        self.open_spring.set_target(1.0);
        self.last_tick = None;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        self.last_tick = Some(now);
    }

    pub fn start_close(&mut self) {
        self.closing = true;
        self.snap_guides.clear();
        self.open_spring.stiffness = 420.0;
        self.open_spring.damping = 38.0;
        self.open_spring.set_target(0.0);
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn has_safety_pending(&self) -> bool {
        self.safety.is_some()
    }

    pub fn has_active_anim(&self) -> bool {
        !self.open_spring.is_settled() || self.safety.is_some()
    }

    /// Steps animations & safety revert timer.
    /// Returns `(closed, auto_revert_specs_if_expired)`.
    pub fn step_anim(&mut self, now: Instant) -> (bool, Option<Vec<DisplayOutputSpec>>) {
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.016)
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);
        let moving = self.open_spring.step(dt);

        let mut expired_revert = None;
        if let Some(ref s) = self.safety
            && now >= s.deadline
        {
            expired_revert = Some(s.previous.clone());
            self.safety = None;
            self.status = Some("Waktu konfirmasi habis — layout dikembalikan otomatis!".into());
        }

        let closed = self.closing && (!moving || self.open_spring.pos <= 0.02);
        (closed, expired_revert)
    }

    pub fn set_snapshot(&mut self, snap: DisplayManagerSnapshot, msg: Option<String>) {
        self.live_outputs = snap.outputs.clone();
        self.drafts = snap
            .outputs
            .iter()
            .map(DisplayDraft::from_output)
            .collect();
        if self.selected >= self.drafts.len() {
            self.selected = 0;
        }
        self.primary_output = snap.primary_output;
        self.profiles = snap.profiles;
        self.current_fingerprint = snap.current_fingerprint;
        self.auto_hotplug = snap.auto_hotplug;
        self.auto_open_on_new = snap.auto_open_on_new;
        self.dirty = false;
        self.busy = false;
        self.snap_guides.clear();
        if let Some(m) = msg {
            self.status = Some(m);
        }
    }

    /// Updates only per-monitor `brightness` and `temp_k` from a live `DisplaySetColor`
    /// response so unsaved canvas drags / resolution drafts stay intact.
    pub fn sync_color_from_snapshot(
        &mut self,
        snap: DisplayManagerSnapshot,
        msg: Option<String>,
    ) {
        self.live_outputs = snap.outputs;
        for d in &mut self.drafts {
            if let Some(live) = self.live_outputs.iter().find(|o| o.name == d.name) {
                d.brightness = live.brightness.clamp(1, 100);
                d.temp_k = live.temp_k.clamp(2700, 6500);
            }
        }
        if let Some(m) = msg {
            self.status = Some(m);
        }
    }

    pub fn reset_draft(&mut self) {
        self.drafts = self
            .live_outputs
            .iter()
            .map(DisplayDraft::from_output)
            .collect();
        if self.selected >= self.drafts.len() {
            self.selected = 0;
        }
        self.dirty = false;
        self.snap_guides.clear();
        self.status = Some("Draft dikembalikan ke kondisi layar aktif".into());
    }

    pub fn arm_safety_revert(&mut self, persist_on_keep: bool) {
        let previous: Vec<DisplayOutputSpec> = self
            .live_outputs
            .iter()
            .map(|o| DisplayDraft::from_output(o).to_spec())
            .collect();
        self.safety = Some(SafetyRevertState {
            previous,
            persist_on_keep,
            deadline: Instant::now() + Duration::from_secs(SAFETY_REVERT_SECS),
        });
    }

    pub fn take_safety_revert(&mut self) -> Option<Vec<DisplayOutputSpec>> {
        self.safety.take().map(|s| s.previous)
    }

    pub fn confirm_keep(&mut self) -> Option<bool> {
        self.safety.take().map(|s| s.persist_on_keep)
    }

    pub fn draft_specs(&self) -> Vec<DisplayOutputSpec> {
        self.drafts.iter().map(DisplayDraft::to_spec).collect()
    }

    pub fn enabled_count(&self) -> usize {
        self.drafts.iter().filter(|d| d.enabled).count()
    }

    pub fn has_external(&self) -> bool {
        self.drafts.iter().any(|d| !d.is_laptop_panel())
    }

    pub fn primary_idx(&self) -> usize {
        if !self.primary_output.is_empty()
            && let Some(idx) = self
                .drafts
                .iter()
                .position(|d| d.enabled && d.name.eq_ignore_ascii_case(&self.primary_output))
        {
            return idx;
        }
        if let Some(idx) = self
            .drafts
            .iter()
            .position(|d| d.enabled && d.is_laptop_panel())
        {
            return idx;
        }
        self.drafts
            .iter()
            .position(|d| d.enabled)
            .unwrap_or(0)
    }

    pub fn primary_name(&self) -> String {
        self.drafts
            .get(self.primary_idx())
            .map(|d| d.name.clone())
            .unwrap_or_else(|| self.primary_output.clone())
    }

    pub fn apply_quick_preset(&mut self, preset: QuickLayoutPreset) {
        if self.drafts.is_empty() {
            return;
        }
        let laptop_idx = self
            .drafts
            .iter()
            .position(DisplayDraft::is_laptop_panel)
            .unwrap_or(0);
        let anchor_idx = self.primary_idx();

        match preset {
            QuickLayoutPreset::ExtendRight => {
                for d in &mut self.drafts {
                    d.enabled = true;
                }
                let (lw, lh) = self.drafts[anchor_idx].logical_size();
                self.drafts[anchor_idx].x = 0;
                self.drafts[anchor_idx].y = 0;
                let mut cur_x = lw.round() as i32;
                for i in 0..self.drafts.len() {
                    if i == anchor_idx {
                        continue;
                    }
                    let (w, h) = self.drafts[i].logical_size();
                    self.drafts[i].x = cur_x;
                    // Align bottoms cleanly so pointer moves across bottom taskbar smoothly
                    self.drafts[i].y = (lh - h).round() as i32;
                    cur_x += w.round() as i32;
                }
                self.normalize_origin();
                let pname = self.drafts[anchor_idx].name.clone();
                self.status = Some(format!("Preset: Extend Right (Primary {pname} left)"));
            }
            QuickLayoutPreset::ExtendLeft => {
                for d in &mut self.drafts {
                    d.enabled = true;
                }
                let (_, lh) = self.drafts[anchor_idx].logical_size();
                let mut cur_x = 0i32;
                for i in 0..self.drafts.len() {
                    if i == anchor_idx {
                        continue;
                    }
                    let (w, h) = self.drafts[i].logical_size();
                    self.drafts[i].x = cur_x;
                    self.drafts[i].y = (lh - h).round() as i32;
                    cur_x += w.round() as i32;
                }
                self.drafts[anchor_idx].x = cur_x;
                self.drafts[anchor_idx].y = 0;
                self.normalize_origin();
                let pname = self.drafts[anchor_idx].name.clone();
                self.status = Some(format!("Preset: Extend Left (Primary {pname} right)"));
            }
            QuickLayoutPreset::ExtendAbove => {
                for d in &mut self.drafts {
                    d.enabled = true;
                }
                let (lw, _) = self.drafts[anchor_idx].logical_size();
                let mut ext_total_w = 0.0f32;
                let mut ext_max_h = 0.0f32;
                for (i, d) in self.drafts.iter().enumerate() {
                    if i != anchor_idx {
                        let (w, h) = d.logical_size();
                        ext_total_w += w;
                        ext_max_h = ext_max_h.max(h);
                    }
                }
                let mut cur_x = 0i32;
                for i in 0..self.drafts.len() {
                    if i == anchor_idx {
                        continue;
                    }
                    let (w, h) = self.drafts[i].logical_size();
                    self.drafts[i].x = cur_x;
                    self.drafts[i].y = (ext_max_h - h).round() as i32;
                    cur_x += w.round() as i32;
                }
                self.drafts[anchor_idx].x = ((ext_total_w - lw) * 0.5).round() as i32;
                self.drafts[anchor_idx].y = ext_max_h.round() as i32;
                self.normalize_origin();
                let pname = self.drafts[anchor_idx].name.clone();
                self.status = Some(format!("Preset: Extend Above (Secondary above {pname})"));
            }
            QuickLayoutPreset::ExternalOnly => {
                if !self.has_external() {
                    self.status = Some("Tidak ada monitor eksternal yang terhubung".into());
                    return;
                }
                let mut cur_x = 0i32;
                for (i, d) in self.drafts.iter_mut().enumerate() {
                    if i == laptop_idx {
                        d.enabled = false;
                    } else {
                        d.enabled = true;
                        let (w, _) = d.logical_size();
                        d.x = cur_x;
                        d.y = 0;
                        cur_x += w.round() as i32;
                    }
                }
                if let Some(first_ext) = self.drafts.iter().position(|d| d.enabled) {
                    self.selected = first_ext;
                }
                self.status = Some("Preset: External Only (laptop panel off while docked)".into());
            }
            QuickLayoutPreset::LaptopOnly => {
                for (i, d) in self.drafts.iter_mut().enumerate() {
                    d.enabled = i == laptop_idx;
                    if i == laptop_idx {
                        d.x = 0;
                        d.y = 0;
                    }
                }
                self.selected = laptop_idx;
                self.status = Some("Preset: Laptop Only (Hanya layar internal aktif)".into());
            }
            QuickLayoutPreset::AlignSnap => {
                let mut enabled_idxs: Vec<usize> = self
                    .drafts
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.enabled)
                    .map(|(i, _)| i)
                    .collect();
                enabled_idxs.sort_by_key(|&i| (self.drafts[i].x, self.drafts[i].y));
                let mut cur_x = 0i32;
                for idx in enabled_idxs {
                    let (w, _) = self.drafts[idx].logical_size();
                    self.drafts[idx].x = cur_x;
                    self.drafts[idx].y = 0;
                    cur_x += w.round() as i32;
                }
                self.normalize_origin();
                self.status = Some("Semua monitor dirapikan sejajar tanpa celah".into());
            }
        }
        self.dirty = true;
        self.snap_guides.clear();
    }

    fn normalize_origin(&mut self) {
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        for d in &self.drafts {
            if d.enabled {
                min_x = min_x.min(d.x);
                min_y = min_y.min(d.y);
            }
        }
        if min_x != i32::MAX && min_y != i32::MAX {
            for d in &mut self.drafts {
                if d.enabled {
                    d.x -= min_x;
                    d.y -= min_y;
                }
            }
        }
    }

    pub fn update_drag(&mut self, idx: usize, x: i32, y: i32, guides: Vec<SnapGuide>) {
        if let Some(d) = self.drafts.get_mut(idx) {
            d.x = x;
            d.y = y;
            self.selected = idx;
            self.dirty = true;
            self.snap_guides = guides;
        }
    }

    pub fn end_drag(&mut self) {
        self.snap_guides.clear();
        self.normalize_origin();
    }

    pub fn apply_profile_to_draft(&mut self, id: &str) -> bool {
        let Some(prof) = self.profiles.iter().find(|p| p.id == id).cloned() else {
            return false;
        };
        for spec in &prof.outputs {
            if let Some(d) = self.drafts.iter_mut().find(|d| d.name == spec.name) {
                d.enabled = spec.enabled;
                d.scale = spec.scale.clamp(0.5, 4.0);
                d.x = spec.x;
                d.y = spec.y;
                if !spec.transform.is_empty() {
                    d.transform = spec.transform.clone();
                }
                if !spec.vrr.is_empty() {
                    d.vrr = spec.vrr.clone();
                }
                if let Some(ref ms) = spec.mode
                    && let Some((w, h, hz)) = parse_mode_spec(ms)
                {
                    d.width = w;
                    d.height = h;
                    d.refresh_mhz = hz;
                }
            }
        }
        self.dirty = true;
        self.status = Some(format!("Profil '{}' dimuat — menerapkan…", prof.name));
        true
    }

    pub fn view<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, DisplayMsg> {
        let c = SekaiPalette::from_theme(palette);
        let chip_ink = mix_col(c.ring_white, c.ring_white, 0.78);
        let p = self.open_spring.pos.clamp(0.0, 1.10);
        let dim_a = (0.34 * p.min(1.0)).clamp(0.0, 0.38);
        let y_off = (1.0 - p) * 38.0;

        let icon_btn = |cp: &'static str, fg: Color, msg: DisplayMsg| {
            container(sekai_pill_btn(
                text(cp).font(MS_FONT).size(16.0).color(fg).into(),
                Background::Color(c.chip_fill),
                11.0,
                [4, 4],
                c,
                msg,
            ))
            .width(34.0)
        };

        let active_cnt = self.enabled_count();
        let total_cnt = self.drafts.len();
        let hero_title = if total_cnt == 0 {
            "Scanning...".to_string()
        } else if total_cnt == 1 {
            "1 Display".to_string()
        } else {
            format!("{active_cnt}/{total_cnt} Displays")
        };

        let profile_matched = self
            .profiles
            .iter()
            .find(|pr| pr.fingerprint == self.current_fingerprint);

        let status_pill = sekai_chip_pill(
            row![
                sekai_diamond(
                    6.0,
                    if profile_matched.is_some() {
                        c.green
                    } else {
                        c.yellow
                    },
                    Color::TRANSPARENT
                ),
                text(
                    profile_matched
                        .map(|pr| format!("PROFILE: {}", pr.name.to_uppercase()))
                        .unwrap_or_else(|| "UNSAVED TOPOLOGY".into())
                )
                .font(BOLD_FONT)
                .size(9.0)
                .color(chip_ink),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into(),
            Background::Color(c.chip_fill),
            10.0,
            [4, 10],
            c,
        );

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                        text("MULTI-DISPLAY STUDIO")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        hero_title,
                        21.0,
                        220.0,
                        32.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                status_pill,
                icon_btn("\u{e5d5}", chip_ink, DisplayMsg::Refresh),
                icon_btn("\u{e5cd}", chip_ink, DisplayMsg::Close),
            ]
            .spacing(8)
            .padding([8, 14])
            .align_y(Alignment::Center)
            .into(),
            68.0,
            c.accent_mint,
            c.accent_cyan,
            16.0,
            c,
        );

        // Quick 1-Click Layout Preset Bar (Win+P on steroids!)
        let has_ext = self.has_external();
        let preset_btn = |icon: &'static str,
                          label: &'static str,
                          enabled: bool,
                          preset: QuickLayoutPreset| {
            button(
                row![
                    text(icon)
                        .font(MS_FONT)
                        .size(14.5)
                        .color(if enabled { c.accent_mint } else { c.ink_sub }),
                    text(label)
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(if enabled { chip_ink } else { c.ink_sub }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .on_press_maybe(enabled.then_some(DisplayMsg::ApplyPreset(preset)))
            .style(move |_, st| {
                let hov = enabled && matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if !enabled {
                        Color {
                            a: 0.45,
                            ..c.surface_tile
                        }
                    } else if hov {
                        mix_col(c.chip_fill, c.accent_mint, 0.25)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if hov {
                            c.accent_mint
                        } else if enabled {
                            c.ring_white
                        } else {
                            c.surface_divider
                        },
                        width: if hov { 1.5 } else { 1.1 },
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }
            })
        };

        let presets_bar = container(
            row![
                text("QUICK LAYOUT")
                    .font(BOLD_FONT)
                    .size(9.5)
                    .color(c.ink_sub),
                preset_btn("\u{e5c8}", "Extend Right", has_ext, QuickLayoutPreset::ExtendRight),
                preset_btn("\u{e5c4}", "Extend Left", has_ext, QuickLayoutPreset::ExtendLeft),
                preset_btn("\u{e5d8}", "Extend Above", has_ext, QuickLayoutPreset::ExtendAbove),
                preset_btn("\u{e30c}", "External Only", has_ext, QuickLayoutPreset::ExternalOnly),
                preset_btn("\u{e31e}", "Laptop Only", has_ext, QuickLayoutPreset::LaptopOnly),
                Space::new().width(Length::Fill),
                preset_btn("\u{e9b0}", "Align & Snap", total_cnt >= 1, QuickLayoutPreset::AlignSnap),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([7, 10])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface_hover)),
            border: Border {
                color: c.line,
                width: 1.3,
                radius: 13.0.into(),
            },
            ..Default::default()
        });

        // Interactive Drag-and-Drop Multi-Monitor Blueprint Canvas
        let topo_canvas: Element<'a, DisplayMsg> = if self.drafts.is_empty() {
            container(
                column![
                    text("\u{e32a}").font(MS_FONT).size(32.0).color(c.accent_mint),
                    text("Memuat monitor dari Niri (`niri msg -j outputs`)…")
                        .font(MED_FONT)
                        .size(12.0)
                        .color(c.ink_sub),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(CANVAS_H)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: c.line,
                    width: 1.5,
                    radius: 16.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            container(
                Canvas::new(TopologyCanvas {
                    c,
                    chip_ink,
                    is_light: palette.theme_mode == "light",
                    drafts: self.drafts.clone(),
                    selected: self.selected,
                    primary_name: self.primary_name(),
                    guides: self.snap_guides.clone(),
                })
                .width(Length::Fill)
                .height(CANVAS_H),
            )
            .width(Length::Fill)
            .height(CANVAS_H)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: c.ring_white,
                    width: 1.8,
                    radius: 16.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 3.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            })
            .into()
        };

        // Two-Column Body: Left = Selected Monitor Controls | Right = Auto-Hotplug Profiles
        let left_inspector = self.view_inspector(c, chip_ink);
        let right_profiles = self.view_profiles_panel(c, chip_ink);

        let split_body = row![
            container(left_inspector)
                .width(Length::FillPortion(63))
                .height(Length::Fixed(246.0)),
            container(right_profiles)
                .width(Length::FillPortion(37))
                .height(Length::Fixed(246.0)),
        ]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fixed(246.0));

        // Bottom Action Footer OR 15-Second Safety Auto-Revert Banner
        let footer = self.view_footer(c, chip_ink);

        let card = container(sekai_card(
            column![header, presets_bar, topo_canvas, split_body, footer]
                .spacing(9)
                .height(Length::Shrink)
                .into(),
            STUDIO_W,
            14,
            c,
        ))
        .height(Length::Shrink);

        let backdrop = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color {
                        a: dim_a,
                        ..c.line
                    })),
                    ..Default::default()
                }
            }),
        )
        .on_press(DisplayMsg::Close)
        .on_right_press(DisplayMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(DisplayMsg::Noop))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding(Padding::from(14)),
        )
        .translate(move |_, _| Vector::new(0.0, y_off));

        stack![backdrop, fg]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_inspector<'a>(&'a self, c: SekaiPalette, chip_ink: Color) -> Element<'a, DisplayMsg> {
        let Some(cur) = self.drafts.get(self.selected) else {
            return container(Space::new().height(160.0)).into();
        };
        let can_disable = !cur.enabled || self.enabled_count() > 1;
        let inch_str = cur
            .diagonal_inches()
            .map(|d| format!(" · {:.1}\"", d))
            .unwrap_or_default();
        let (lw, lh) = cur.logical_size();

        let power_btn = button(
            row![
                text("\u{e8ac}")
                    .font(MS_FONT)
                    .size(14.0)
                    .color(if cur.enabled { c.on_accent } else { c.ink_sub }),
                text(if cur.enabled { "ON" } else { "OFF" })
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(if cur.enabled { c.on_accent } else { c.ink_sub }),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([4, 11])
        .on_press_maybe(can_disable.then_some(DisplayMsg::ToggleEnabled))
        .style(move |_, st| {
            let hov = can_disable && matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if cur.enabled {
                    if hov {
                        mix_col(c.green, c.ring_white, 0.14)
                    } else {
                        c.green
                    }
                } else {
                    c.surface_tile
                })),
                border: Border {
                    color: if cur.enabled { c.ring_white } else { c.line },
                    width: 1.4,
                    radius: 9.0.into(),
                },
                ..Default::default()
            }
        });

        let is_primary = cur.enabled && self.selected == self.primary_idx();
        let primary_target = cur.name.clone();
        let role_btn = button(
            row![
                text(if is_primary { "\u{e838}" } else { "\u{e83a}" })
                    .font(MS_FONT)
                    .size(13.0)
                    .color(if is_primary { c.on_accent } else { c.ink }),
                text(if is_primary { "PRIMARY" } else { "Set Primary" })
                    .font(BOLD_FONT)
                    .size(9.8)
                    .color(if is_primary { c.on_accent } else { c.ink })
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .on_press_maybe((!is_primary && cur.enabled).then_some(DisplayMsg::SetPrimary(primary_target)))
        .style(move |_, st| {
            let hov = !is_primary && cur.enabled && matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if is_primary {
                    c.accent_mint
                } else if hov {
                    c.surface_hover
                } else {
                    c.surface_tile
                })),
                border: Border {
                    color: if is_primary { c.ring_white } else { c.surface_divider },
                    width: 1.3,
                    radius: 9.0.into(),
                },
                ..Default::default()
            }
        });

        let mon_hdr = row![
            sekai_chip_pill(
                text(format!("#{} · {}", self.selected + 1, cur.name))
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(c.on_accent)
                    .into(),
                Background::Color(c.accent_mint),
                9.0,
                [3, 9],
                c,
            ),
            column![
                text(format!("{}{}", cur.short_model(), inch_str))
                    .font(BOLD_FONT)
                    .size(11.5)
                    .color(c.ink)
                    .wrapping(text::Wrapping::None),
                text(format!(
                    "{} · Logical {:.0}×{:.0} · ({}, {})",
                    if is_primary {
                        "Primary"
                    } else if cur.enabled {
                        "Secondary"
                    } else {
                        "Off"
                    },
                    lw,
                    lh,
                    cur.x,
                    cur.y
                ))
                .font(MED_FONT)
                .size(9.5)
                .color(c.ink_sub),
            ]
            .spacing(1)
            .width(Length::Fill),
            role_btn,
            power_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Deduplicated Resolutions row (scrollable horizontally for TVs with many modes!)
        let mut res_row = row![].spacing(5).align_y(Alignment::Center);
        for (rw, rh) in cur.unique_resolutions() {
            let active = cur.width == rw && cur.height == rh;
            res_row = res_row.push(pill_opt(
                format!("{rw}×{rh}"),
                active,
                cur.enabled,
                c,
                DisplayMsg::SetResolution(rw, rh),
            ));
        }
        let res_block = row![
            text("RES")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub)
                .width(42.0),
            scrollable(res_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                ))
                .width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Refresh Rates for selected resolution
        let mut hz_row = row![].spacing(5).align_y(Alignment::Center);
        for mhz in cur.rates_for_current_res() {
            let hz = (mhz as f64) / 1000.0;
            let lbl = if (hz - hz.round()).abs() < 0.02 {
                format!("{:.0} Hz", hz.round())
            } else {
                format!("{:.2} Hz", hz)
            };
            let active = cur.refresh_mhz == mhz;
            hz_row = hz_row.push(pill_opt(
                lbl,
                active,
                cur.enabled,
                c,
                DisplayMsg::SetRefresh(mhz),
            ));
        }
        let hz_block = row![
            text("RATE")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub)
                .width(42.0),
            scrollable(hz_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                ))
                .width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Scale pills
        let mut scale_row = row![
            text("SCALE")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub)
                .width(42.0),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        for sc in [0.75f64, 1.0, 1.25, 1.5, 1.75, 2.0] {
            let lbl = if (sc - 1.0).abs() < 0.01 {
                "1.0×".into()
            } else if (sc - 2.0).abs() < 0.01 {
                "2.0×".into()
            } else {
                format!("{sc}×")
            };
            scale_row = scale_row.push(pill_opt(
                lbl,
                (cur.scale - sc).abs() < 0.03,
                cur.enabled,
                c,
                DisplayMsg::SetScale(sc),
            ));
        }

        // Rotation + VRR row
        let mut rot_vrr_row = row![
            text("ROT")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub)
                .width(42.0),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        for (lbl, tr_val) in [("0°", "Normal"), ("90°", "90"), ("180°", "180"), ("270°", "270")] {
            let act = cur.transform.eq_ignore_ascii_case(tr_val);
            rot_vrr_row = rot_vrr_row.push(pill_opt(
                lbl.into(),
                act,
                cur.enabled,
                c,
                DisplayMsg::SetTransform(tr_val.into()),
            ));
        }
        rot_vrr_row = rot_vrr_row
            .push(Space::new().width(8))
            .push(text("VRR").font(BOLD_FONT).size(9.5).color(c.ink_sub));
        if cur.vrr_supported {
            for (lbl, v_val) in [("Off", "off"), ("On", "on"), ("Auto", "on-demand")] {
                let act = cur.vrr.eq_ignore_ascii_case(v_val);
                rot_vrr_row = rot_vrr_row.push(pill_opt(
                    lbl.into(),
                    act,
                    cur.enabled,
                    c,
                    DisplayMsg::SetVrr(v_val.into()),
                ));
            }
        } else {
            rot_vrr_row = rot_vrr_row.push(
                container(
                    text("FIXED HZ")
                        .font(BOLD_FONT)
                        .size(9.0)
                        .color(chip_ink),
                )
                .padding([3, 8])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: c.surface_divider,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        // Instant Per-Monitor Brightness Row (HW LED on laptop, CRTC Gamma LUT on external TV/monitor)
        let mut bright_row = row![
            text("LIGHT")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub)
                .width(42.0),
            pill_opt(
                "-10%".into(),
                false,
                cur.enabled,
                c,
                DisplayMsg::StepBrightness(-10),
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        for pct in [30u8, 50, 70, 85, 100] {
            let act = cur.brightness.abs_diff(pct) <= 2;
            bright_row = bright_row.push(pill_opt(
                format!("{pct}%"),
                act,
                cur.enabled,
                c,
                DisplayMsg::SetBrightness(pct),
            ));
        }
        bright_row = bright_row
            .push(pill_opt(
                "+10%".into(),
                false,
                cur.enabled,
                c,
                DisplayMsg::StepBrightness(10),
            ))
            .push(Space::new().width(Length::Fill))
            .push(
                container(
                    text(format!("{}%", cur.brightness))
                        .font(BOLD_FONT)
                        .size(9.5)
                        .color(if cur.brightness < 100 {
                            c.on_accent
                        } else {
                            chip_ink
                        }),
                )
                .padding([3, 8])
                .style(move |_| container::Style {
                    background: Some(Background::Color(if cur.brightness < 100 {
                        c.accent_cyan
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if cur.brightness < 100 {
                            c.line
                        } else {
                            c.surface_divider
                        },
                        width: 1.1,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
            );

        // Instant Per-Monitor Color Warmth (Kelvin) Row
        let mut temp_row = row![
            text("WARM")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub)
                .width(42.0),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        for (lbl, k) in [
            ("6500K", 6500u32),
            ("5000K", 5000),
            ("4000K", 4000),
            ("3200K", 3200),
        ] {
            let act = cur.temp_k.abs_diff(k) <= 150;
            temp_row = temp_row.push(pill_opt(
                lbl.into(),
                act,
                cur.enabled,
                c,
                DisplayMsg::SetTempK(k),
            ));
        }
        let drv_tag = if cur.is_laptop_panel() {
            "HW BACKLIGHT"
        } else {
            "GAMMA LUT · LIVE"
        };
        temp_row = temp_row
            .push(Space::new().width(Length::Fill))
            .push(
                container(text(drv_tag).font(BOLD_FONT).size(8.5).color(chip_ink))
                    .padding([3, 7])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        border: Border {
                            color: c.surface_divider,
                            width: 1.0,
                            radius: 7.5.into(),
                        },
                        ..Default::default()
                    }),
            );

        container(
            column![
                mon_hdr,
                res_block,
                hz_block,
                scale_row,
                rot_vrr_row,
                bright_row,
                temp_row,
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([10, 12])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface_hover)),
            border: Border {
                color: c.line,
                width: 1.4,
                radius: 14.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 2.5),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
    }

    fn view_profiles_panel<'a>(
        &'a self,
        c: SekaiPalette,
        chip_ink: Color,
    ) -> Element<'a, DisplayMsg> {
        let toggle_chip = |lbl: &'static str, on: bool, msg: DisplayMsg| {
            button(
                text(format!("{lbl}: {}", if on { "ON" } else { "OFF" }))
                    .font(BOLD_FONT)
                    .size(9.2)
                    .color(if on { c.on_accent } else { chip_ink }),
            )
            .padding([4, 8])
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
                        mix_col(c.chip_fill, c.ring_white, 0.14)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if on { c.ring_white } else { c.surface_divider },
                        width: 1.2,
                        radius: 8.5.into(),
                    },
                    ..Default::default()
                }
            })
        };

        let active_pri = self.primary_name();
        let hdr = row![
            sekai_diamond(6.5, c.accent_cyan, Color::TRANSPARENT),
            text("AUTO-HOTPLUG PROFILES")
                .font(BOLD_FONT)
                .size(9.8)
                .color(c.ink),
            Space::new().width(Length::Fill),
            if !active_pri.is_empty() {
                Element::from(sekai_chip_pill(
                    text(format!("★ {active_pri}"))
                        .font(BOLD_FONT)
                        .size(8.6)
                        .color(c.on_accent)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    Background::Color(c.accent_mint),
                    7.0,
                    [2, 7],
                    c,
                ))
            } else {
                Space::new().width(0.0).into()
            },
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let toggles = row![
            toggle_chip("Auto-Apply", self.auto_hotplug, DisplayMsg::ToggleAutoHotplug),
            toggle_chip("Auto-Popup", self.auto_open_on_new, DisplayMsg::ToggleAutoOpenNew),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        let list_el: Element<'a, DisplayMsg> = if self.profiles.is_empty() {
            container(
                text("No saved profiles yet.\nClick 'Save & Auto-Profile' to remember layouts on hotplug.")
                    .font(MED_FONT)
                    .size(10.0)
                    .color(c.ink_sub),
            )
            .width(Length::Fill)
            .height(154.0)
            .center_y(Length::Fill)
            .padding([6, 4])
            .into()
        } else {
            let mut col = column![].spacing(5);
            for prof in &self.profiles {
                let is_cur = prof.fingerprint == self.current_fingerprint;
                let pid_apply = prof.id.clone();
                let pid_del = prof.id.clone();
                let active_n = prof.outputs.iter().filter(|o| o.enabled).count();
                let short_name: String = prof.name.chars().take(20).collect();

                let row_item = container(
                    row![
                        column![
                            row![
                                text(short_name)
                                    .font(BOLD_FONT)
                                    .size(10.5)
                                    .color(if is_cur { c.accent_mint } else { c.ink }),
                                if is_cur {
                                    container(
                                        text("MATCH")
                                            .font(BOLD_FONT)
                                            .size(8.0)
                                            .color(c.on_accent),
                                    )
                                    .padding([1, 5])
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(c.accent_mint)),
                                        border: Border {
                                            radius: 5.0.into(),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    })
                                } else {
                                    container(Space::new())
                                },
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                            text(if prof.primary_output.is_empty() {
                                format!("{active_n}/{} active", prof.outputs.len())
                            } else {
                                format!("{active_n}/{} active · ★ {}", prof.outputs.len(), prof.primary_output)
                            })
                            .font(MED_FONT)
                            .size(9.0)
                            .color(c.ink_sub),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                        button(
                            text("PAKAI")
                                .font(BOLD_FONT)
                                .size(9.0)
                                .color(c.on_accent),
                        )
                        .padding([4, 8])
                        .on_press(DisplayMsg::ApplySavedProfile(pid_apply))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    mix_col(c.accent_mint, c.ring_white, 0.14)
                                } else {
                                    c.accent_mint
                                })),
                                border: Border {
                                    color: c.line,
                                    width: 1.1,
                                    radius: 7.5.into(),
                                },
                                ..Default::default()
                            }
                        }),
                        button(
                            text("\u{e872}")
                                .font(MS_FONT)
                                .size(13.5)
                                .color(c.coral),
                        )
                        .padding([3, 6])
                        .on_press(DisplayMsg::DeleteSavedProfile(pid_del))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    mix_col(c.chip_fill, c.coral, 0.28)
                                } else {
                                    c.chip_fill
                                })),
                                border: Border {
                                    color: c.surface_divider,
                                    width: 1.0,
                                    radius: 7.5.into(),
                                },
                                ..Default::default()
                            }
                        }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 8])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_tile)),
                    border: Border {
                        color: if is_cur { c.accent_mint } else { c.surface_divider },
                        width: if is_cur { 1.3 } else { 1.0 },
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                });
                col = col.push(row_item);
            }
            scrollable(col)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(154.0)
                .width(Length::Fill)
                .into()
        };

        container(column![hdr, toggles, list_el].spacing(7))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([10, 12])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: c.line,
                    width: 1.4,
                    radius: 14.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 2.5),
                    blur_radius: 0.0,
                },
                ..Default::default()
            })
            .into()
    }

    fn view_footer<'a>(&'a self, c: SekaiPalette, chip_ink: Color) -> Element<'a, DisplayMsg> {
        if let Some(ref s) = self.safety {
            let rem = s
                .deadline
                .saturating_duration_since(Instant::now())
                .as_secs()
                .max(1);
            return container(
                row![
                    text("\u{e002}").font(MS_FONT).size(18.0).color(c.on_accent),
                    text(format!(
                        "Layout applied! Keep these settings? Reverting in {rem}s…"
                    ))
                    .font(BOLD_FONT)
                    .size(11.0)
                    .color(c.on_accent)
                    .width(Length::Fill),
                    button(
                        text("Batalkan (Esc)")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(chip_ink),
                    )
                    .padding([6, 12])
                    .on_press(DisplayMsg::RevertSafety)
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        border: Border {
                            color: c.ring_white,
                            width: 1.4,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    }),
                    button(
                        text("Pertahankan (Enter)")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.on_accent),
                    )
                    .padding([6, 14])
                    .on_press(DisplayMsg::ConfirmKeep)
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(c.green)),
                        border: Border {
                            color: c.line,
                            width: 1.6,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    }),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.yellow)),
                border: Border {
                    color: c.line,
                    width: 1.8,
                    radius: 13.0.into(),
                },
                ..Default::default()
            })
            .into();
        }

        let status_txt = self.status.as_deref().unwrap_or(if self.dirty {
            "Perubahan siap diterapkan — geser monitor di kanvas untuk atur posisi!"
        } else {
            "Drag screens on the canvas · Save profiles for automatic hotplug switching"
        });

        let footer_btn = |lbl: &'static str, primary: bool, enabled: bool, msg: DisplayMsg| {
            button(
                text(lbl)
                    .font(BOLD_FONT)
                    .size(10.5)
                    .color(if !enabled {
                        c.ink_sub
                    } else if primary {
                        c.on_accent
                    } else {
                        chip_ink
                    }),
            )
            .padding([6, 13])
            .on_press_maybe(enabled.then_some(msg))
            .style(move |_, st| {
                let hov = enabled && matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if !enabled {
                        c.surface_tile
                    } else if primary {
                        if hov {
                            mix_col(c.accent_mint, c.ring_white, 0.14)
                        } else {
                            c.accent_mint
                        }
                    } else if hov {
                        mix_col(c.chip_fill, c.ring_white, 0.14)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if primary { c.line } else { c.ring_white },
                        width: 1.4,
                        radius: 10.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }
            })
        };

        row![
            sekai_diamond(
                6.5,
                if self.dirty { c.yellow } else { c.accent_mint },
                Color::TRANSPARENT
            ),
            text(status_txt)
                .font(MED_FONT)
                .size(10.2)
                .color(c.ink_sub)
                .width(Length::Fill),
            sekai_keycap("Esc", c),
            footer_btn("Reset", false, self.dirty && !self.busy, DisplayMsg::ResetDraft),
            footer_btn(
                "Uji Live",
                false,
                !self.drafts.is_empty() && !self.busy,
                DisplayMsg::ApplyBatch { persist: false },
            ),
            footer_btn(
                "Save & Auto-Profile",
                true,
                !self.drafts.is_empty() && !self.busy,
                DisplayMsg::ApplyBatch { persist: true },
            ),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into()
    }
}

fn pill_opt<'a>(
    label: String,
    active: bool,
    enabled: bool,
    c: SekaiPalette,
    msg: DisplayMsg,
) -> Element<'a, DisplayMsg> {
    button(
        text(label)
            .font(BOLD_FONT)
            .size(9.8)
            .color(if !enabled {
                c.ink_sub
            } else if active {
                c.on_accent
            } else {
                c.ink
            }),
    )
    .padding([4, 9])
    .on_press_maybe(enabled.then_some(msg))
    .style(move |_, st| {
        let hov = enabled && matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if !enabled {
                Color {
                    a: 0.45,
                    ..c.surface_tile
                }
            } else if active {
                c.accent_mint
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.24)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if active { c.line } else { c.surface_divider },
                width: if active { 1.5 } else { 1.0 },
                radius: 8.5.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn parse_mode_spec(spec: &str) -> Option<(u32, u32, u32)> {
    let (res, hz_str) = spec.split_once('@')?;
    let (w_s, h_s) = res.split_once('x')?;
    let w = w_s.trim().parse::<u32>().ok()?;
    let h = h_s.trim().parse::<u32>().ok()?;
    let hz = hz_str.trim().parse::<f64>().ok()?;
    Some((w, h, (hz * 1000.0).round() as u32))
}

// ============================================================================
// Interactive Drag-and-Drop Multi-Monitor Blueprint Canvas + Magnetic Snapping
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct ViewportTransform {
    scale: f32,
    offset_x: f32,
    offset_y: f32,
    min_x: f32,
    min_y: f32,
    span_w: f32,
    span_h: f32,
}

impl ViewportTransform {
    fn compute(drafts: &[DisplayDraft], bounds: Size) -> Self {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for d in drafts {
            let (w, h) = d.logical_size();
            let x = d.x as f32;
            let y = d.y as f32;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + w);
            max_y = max_y.max(y + h);
        }
        if !min_x.is_finite() {
            min_x = 0.0;
            min_y = 0.0;
            max_x = 1920.0;
            max_y = 1080.0;
        }
        let span_w = (max_x - min_x).max(640.0);
        let span_h = (max_y - min_y).max(480.0);
        // Leave generous drag room around the current layout
        let pad_logical_x = (span_w * 0.24).max(380.0);
        let pad_logical_y = (span_h * 0.28).max(300.0);
        let world_w = span_w + pad_logical_x * 2.0;
        let world_h = span_h + pad_logical_y * 2.0;
        let sx = (bounds.width - 36.0).max(100.0) / world_w;
        let sy = (bounds.height - 44.0).max(80.0) / world_h;
        let scale = sx.min(sy).clamp(0.025, 0.14);
        let world_cx = (min_x + max_x) * 0.5;
        let world_cy = (min_y + max_y) * 0.5;
        let offset_x = bounds.width * 0.5 - world_cx * scale;
        let offset_y = bounds.height * 0.5 - world_cy * scale;
        Self {
            scale,
            offset_x,
            offset_y,
            min_x,
            min_y,
            span_w,
            span_h,
        }
    }

    fn to_screen(self, lx: f32, ly: f32) -> Point {
        Point::new(lx * self.scale + self.offset_x, ly * self.scale + self.offset_y)
    }

    fn to_logical(self, p: Point) -> (f32, f32) {
        (
            (p.x - self.offset_x) / self.scale,
            (p.y - self.offset_y) / self.scale,
        )
    }

    fn monitor_rect(&self, d: &DisplayDraft) -> Rectangle {
        let (w, h) = d.logical_size();
        let tl = self.to_screen(d.x as f32, d.y as f32);
        Rectangle::new(tl, Size::new(w * self.scale, h * self.scale))
    }
}

/// Magnetically snaps a dragged monitor's `(raw_x, raw_y)` to neighboring monitors' edges & centers.
pub fn snap_monitor_pos(
    drafts: &[DisplayDraft],
    idx: usize,
    raw_x: f32,
    raw_y: f32,
) -> (i32, i32, Vec<SnapGuide>) {
    let Some(me) = drafts.get(idx) else {
        return (raw_x.round() as i32, raw_y.round() as i32, Vec::new());
    };
    let (mw, mh) = me.logical_size();
    let mut best_dx = SNAP_THRESHOLD_LOGICAL + 1.0;
    let mut snapped_x = raw_x;
    let mut guide_x: Option<f32> = None;

    let mut best_dy = SNAP_THRESHOLD_LOGICAL + 1.0;
    let mut snapped_y = raw_y;
    let mut guide_y: Option<f32> = None;

    for (j, other) in drafts.iter().enumerate() {
        if j == idx {
            continue;
        }
        let (ow, oh) = other.logical_size();
        let ox = other.x as f32;
        let oy = other.y as f32;

        // Horizontal snap candidates: (target_my_x, guide_line_x)
        let x_cands = [
            (ox + ow, ox + ow),                 // my left flush to other right
            (ox - mw, ox),                      // my right flush to other left
            (ox, ox),                           // left aligned
            (ox + ow - mw, ox + ow),            // right aligned
            (ox + (ow - mw) * 0.5, ox + ow * 0.5), // center aligned
        ];
        for (tx, gx) in x_cands {
            let d = (raw_x - tx).abs();
            if d < best_dx {
                best_dx = d;
                snapped_x = tx;
                guide_x = Some(gx);
            }
        }

        // Vertical snap candidates: (target_my_y, guide_line_y)
        let y_cands = [
            (oy + oh, oy + oh),                 // my top flush to other bottom
            (oy - mh, oy),                      // my bottom flush to other top
            (oy, oy),                           // top aligned
            (oy + oh - mh, oy + oh),            // bottom aligned
            (oy + (oh - mh) * 0.5, oy + oh * 0.5), // center aligned
        ];
        for (ty, gy) in y_cands {
            let d = (raw_y - ty).abs();
            if d < best_dy {
                best_dy = d;
                snapped_y = ty;
                guide_y = Some(gy);
            }
        }
    }

    let mut guides = Vec::new();
    if best_dx <= SNAP_THRESHOLD_LOGICAL
        && let Some(gx) = guide_x
    {
        guides.push(SnapGuide::Vertical(gx));
    } else {
        snapped_x = (raw_x / 10.0).round() * 10.0;
    }
    if best_dy <= SNAP_THRESHOLD_LOGICAL
        && let Some(gy) = guide_y
    {
        guides.push(SnapGuide::Horizontal(gy));
    } else {
        snapped_y = (raw_y / 10.0).round() * 10.0;
    }

    (snapped_x.round() as i32, snapped_y.round() as i32, guides)
}

#[derive(Debug, Default)]
struct DragState {
    dragging: Option<(usize, f32, f32, ViewportTransform)>,
    hovered: Option<usize>,
}

struct TopologyCanvas {
    c: SekaiPalette,
    chip_ink: Color,
    is_light: bool,
    drafts: Vec<DisplayDraft>,
    selected: usize,
    primary_name: String,
    guides: Vec<SnapGuide>,
}

impl TopologyCanvas {
    fn hit_monitor(&self, p: Point, vp: &ViewportTransform) -> Option<usize> {
        // Test selected monitor first so overlapping drags stay responsive
        if let Some(d) = self.drafts.get(self.selected)
            && vp.monitor_rect(d).contains(p)
        {
            return Some(self.selected);
        }
        for (i, d) in self.drafts.iter().enumerate().rev() {
            if vp.monitor_rect(d).contains(p) {
                return Some(i);
            }
        }
        None
    }
}

impl canvas::Program<DisplayMsg> for TopologyCanvas {
    type State = DragState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<DisplayMsg>> {
        let vp = ViewportTransform::compute(&self.drafts, bounds.size());
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let pt = cursor.position_in(bounds)?;
                if let Some(idx) = self.hit_monitor(pt, &vp) {
                    let (lx, ly) = vp.to_logical(pt);
                    let d = &self.drafts[idx];
                    // Lock viewport during active drag so monitor doesn't jitter as bounds shift!
                    state.dragging = Some((idx, lx - d.x as f32, ly - d.y as f32, vp));
                    return Some(
                        canvas::Action::publish(DisplayMsg::SelectMonitor(idx)).and_capture(),
                    );
                }
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let pt = cursor.position_in(bounds);
                if let Some((idx, grab_dx, grab_dy, locked_vp)) = state.dragging {
                    if let Some(p) = pt {
                        let (lx, ly) = locked_vp.to_logical(p);
                        let (sx, sy, guides) =
                            snap_monitor_pos(&self.drafts, idx, lx - grab_dx, ly - grab_dy);
                        return Some(
                            canvas::Action::publish(DisplayMsg::DragMove {
                                idx,
                                x: sx,
                                y: sy,
                                guides,
                            })
                            .and_capture(),
                        );
                    }
                    return None;
                }
                state.hovered = pt.and_then(|p| self.hit_monitor(p, &vp));
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging.take().is_some() {
                    return Some(canvas::Action::publish(DisplayMsg::DragEnd).and_capture());
                }
                None
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging.is_some() {
            return mouse::Interaction::Grabbing;
        }
        let vp = ViewportTransform::compute(&self.drafts, bounds.size());
        if cursor
            .position_in(bounds)
            .and_then(|p| self.hit_monitor(p, &vp))
            .is_some()
        {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::Idle
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = self.c;
        let vp = state
            .dragging
            .map(|(_, _, _, locked)| locked)
            .unwrap_or_else(|| ViewportTransform::compute(&self.drafts, bounds.size()));

        // 1. SekaiPop Blueprint Dot Grid
        let dot_base = if self.is_light { c.line } else { c.ring_white };
        let dot_col = Color {
            a: if self.is_light { 0.14 } else { 0.11 },
            ..dot_base
        };
        let step = 24.0;
        let mut gy = 14.0;
        while gy < bounds.height {
            let mut gx = 16.0;
            while gx < bounds.width {
                frame.fill(&Path::circle(Point::new(gx, gy), 1.2), dot_col);
                gx += step;
            }
            gy += step;
        }

        // Subtle origin crosshair at logical (0, 0)
        let orig = vp.to_screen(0.0, 0.0);
        let axis_col = Color {
            a: 0.22,
            ..c.accent_cyan
        };
        frame.stroke(
            &Path::line(Point::new(orig.x, 8.0), Point::new(orig.x, bounds.height - 8.0)),
            Stroke::default().with_color(axis_col).with_width(1.0),
        );
        frame.stroke(
            &Path::line(Point::new(8.0, orig.y), Point::new(bounds.width - 8.0, orig.y)),
            Stroke::default().with_color(axis_col).with_width(1.0),
        );

        // 2. Magnetic Snap Alignment Guides (active during drag!)
        for g in &self.guides {
            match *g {
                SnapGuide::Vertical(lx) => {
                    let sx = vp.to_screen(lx, 0.0).x;
                    frame.stroke(
                        &Path::line(Point::new(sx, 6.0), Point::new(sx, bounds.height - 6.0)),
                        Stroke::default().with_color(c.accent_mint).with_width(2.0),
                    );
                }
                SnapGuide::Horizontal(ly) => {
                    let sy = vp.to_screen(0.0, ly).y;
                    frame.stroke(
                        &Path::line(Point::new(6.0, sy), Point::new(bounds.width - 6.0, sy)),
                        Stroke::default().with_color(c.accent_mint).with_width(2.0),
                    );
                }
            }
        }

        // 3. Draw all monitors (unselected first, selected on top)
        let mut order: Vec<usize> = (0..self.drafts.len()).collect();
        order.sort_by_key(|&i| i == self.selected);

        for idx in order {
            let d = &self.drafts[idx];
            let rect = vp.monitor_rect(d);
            let is_sel = idx == self.selected;
            let is_hov = state.hovered == Some(idx);

            // Stylized monitor stand foot underneath enabled monitors
            if d.enabled && rect.width >= 56.0 {
                let neck_w = (rect.width * 0.14).clamp(10.0, 22.0);
                let neck_h = 8.0;
                let base_w = (rect.width * 0.34).clamp(26.0, 56.0);
                let cx = rect.x + rect.width * 0.5;
                let by = rect.y + rect.height;
                frame.fill(
                    &Path::rectangle(
                        Point::new(cx - neck_w * 0.5, by),
                        Size::new(neck_w, neck_h),
                    ),
                    c.line,
                );
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(cx - base_w * 0.5, by + neck_h - 1.0),
                        Size::new(base_w, 5.0),
                        2.5.into(),
                    ),
                    if is_sel { c.accent_mint } else { c.line },
                );
            }

            // Hard offset shadow
            let sh_off = if is_sel { 5.5 } else { 3.5 };
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(rect.x + 2.5, rect.y + sh_off),
                    rect.size(),
                    12.0.into(),
                ),
                c.line_shadow,
            );

            // Screen body fill
            let body = Path::rounded_rectangle(rect.position(), rect.size(), 12.0.into());
            if !d.enabled {
                frame.fill(
                    &body,
                    Color {
                        a: 0.72,
                        ..c.surface_tile
                    },
                );
            } else if is_sel {
                let grad = canvas::gradient::Linear::new(
                    Point::new(rect.x, rect.y),
                    Point::new(rect.x + rect.width, rect.y + rect.height),
                )
                .add_stop(0.0, mix_col(c.accent_mint, c.ring_white, 0.16))
                .add_stop(1.0, c.accent_cyan);
                frame.fill(&body, Fill::from(canvas::Gradient::Linear(grad)));
            } else {
                let grad = canvas::gradient::Linear::new(
                    Point::new(rect.x, rect.y),
                    Point::new(rect.x, rect.y + rect.height),
                )
                .add_stop(
                    0.0,
                    if is_hov {
                        mix_col(c.surface, c.accent_cyan, 0.22)
                    } else {
                        mix_col(c.surface, c.surface_tile, 0.45)
                    },
                )
                .add_stop(1.0, c.surface);
                frame.fill(&body, Fill::from(canvas::Gradient::Linear(grad)));
            }

            // Slanted glossy screen reflection band on enabled screens
            if d.enabled && rect.width > 64.0 {
                let sheen = Path::new(|b| {
                    b.move_to(Point::new(rect.x + rect.width * 0.18, rect.y + 3.0));
                    b.line_to(Point::new(rect.x + rect.width * 0.36, rect.y + 3.0));
                    b.line_to(Point::new(
                        rect.x + rect.width * 0.22,
                        rect.y + rect.height - 3.0,
                    ));
                    b.line_to(Point::new(
                        rect.x + rect.width * 0.06,
                        rect.y + rect.height - 3.0,
                    ));
                    b.close();
                });
                frame.fill(
                    &sheen,
                    Color {
                        a: if is_sel { 0.22 } else { 0.08 },
                        ..c.ring_white
                    },
                );
            }

            // Visual dimming/warmth tint preview directly on the canvas screen card
            if d.enabled && d.brightness < 100 {
                let dim_strength = ((100.0 - f32::from(d.brightness)) / 100.0 * 0.42).clamp(0.0, 0.36);
                frame.fill(
                    &body,
                    Color {
                        a: dim_strength,
                        ..c.line
                    },
                );
            }
            if d.enabled && d.temp_k < 6200 {
                let warm_strength = ((6500.0 - d.temp_k as f32) / 3800.0 * 0.24).clamp(0.0, 0.22);
                frame.fill(
                    &body,
                    Color {
                        a: warm_strength,
                        ..c.yellow
                    },
                );
            }

            // Outer dark ink bezel + crisp white inner ring
            frame.stroke(
                &body,
                Stroke::default()
                    .with_color(c.line)
                    .with_width(if is_sel { 3.2 } else { 2.2 }),
            );
            let inner = Path::rounded_rectangle(
                Point::new(rect.x + 2.5, rect.y + 2.5),
                Size::new((rect.width - 5.0).max(4.0), (rect.height - 5.0).max(4.0)),
                10.0.into(),
            );
            frame.stroke(
                &inner,
                Stroke::default()
                    .with_color(if is_sel {
                        c.ring_white
                    } else if is_hov {
                        c.accent_mint
                    } else {
                        Color {
                            a: 0.55,
                            ..c.ring_white
                        }
                    })
                    .with_width(if is_sel { 2.0 } else { 1.2 }),
            );

            // Top-left circled display number badge (1, 2, 3...)
            let badge_c = Point::new(rect.x + 17.0, rect.y + 17.0);
            frame.fill(&Path::circle(badge_c, 10.5), c.chip_fill);
            frame.stroke(
                &Path::circle(badge_c, 10.5),
                Stroke::default().with_color(c.ring_white).with_width(1.3),
            );
            frame.fill_text(canvas::Text {
                content: format!("{}", idx + 1),
                position: badge_c,
                color: self.chip_ink,
                size: 11.0.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

            // Top-right role (PRIMARY / SECONDARY) + coordinate / OFF pill
            let is_primary_card =
                d.enabled && d.name.eq_ignore_ascii_case(&self.primary_name);
            let tag_txt = if !d.enabled {
                "OFF".to_string()
            } else if is_primary_card {
                "PRIMARY".to_string()
            } else {
                "SECONDARY".to_string()
            };
            let tag_w = (tag_txt.chars().count() as f32 * 5.8 + 14.0).clamp(40.0, 84.0);
            if rect.width > tag_w + 38.0 {
                let tx = rect.x + rect.width - tag_w - 7.0;
                let ty = rect.y + 8.0;
                let tp = Path::rounded_rectangle(
                    Point::new(tx, ty),
                    Size::new(tag_w, 17.0),
                    6.0.into(),
                );
                let pill_bg = if !d.enabled {
                    c.coral
                } else if is_primary_card {
                    if is_sel { c.chip_fill } else { c.accent_mint }
                } else {
                    c.chip_fill
                };
                let pill_fg = if !d.enabled {
                    c.on_accent
                } else if is_primary_card {
                    if is_sel { c.accent_mint } else { c.on_accent }
                } else {
                    self.chip_ink
                };
                frame.fill(&tp, pill_bg);
                frame.fill_text(canvas::Text {
                    content: tag_txt,
                    position: Point::new(tx + tag_w * 0.5, ty + 8.5),
                    color: pill_fg,
                    size: 8.6.into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }

            // Center Port Name + Model + Inch
            let fg_main = if is_sel && d.enabled { c.on_accent } else { c.ink };
            let fg_sub = if is_sel && d.enabled {
                Color {
                    a: 0.80,
                    ..c.on_accent
                }
            } else {
                c.ink_sub
            };
            let cx = rect.x + rect.width * 0.5;
            let cy = rect.y + rect.height * 0.5;
            frame.fill_text(canvas::Text {
                content: d.name.clone(),
                position: Point::new(cx, cy - 11.0),
                color: fg_main,
                size: 13.5.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

            if rect.height >= 72.0 {
                let sub = match d.diagonal_inches() {
                    Some(inch) => format!("{} · {:.0}\"", d.short_model(), inch),
                    None => d.short_model(),
                };
                frame.fill_text(canvas::Text {
                    content: sub,
                    position: Point::new(cx, cy + 5.0),
                    color: fg_sub,
                    size: 9.5.into(),
                    font: MED_FONT,
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }

            // Bottom resolution + Hz + scale (+ brightness/warmth if adjusted) pill
            if rect.height >= 88.0 && rect.width >= 106.0 {
                let hz = (d.refresh_mhz as f64 / 1000.0).round() as u32;
                let mut spec_lbl = format!("{}×{} · {}Hz", d.width, d.height, hz);
                if (d.scale - 1.0).abs() > 0.02 || (d.brightness == 100 && d.temp_k >= 6400) {
                    spec_lbl.push_str(&format!(" · {:.2}×", d.scale));
                }
                if d.brightness < 100 {
                    spec_lbl.push_str(&format!(" · {}%", d.brightness));
                }
                if d.temp_k < 6400 {
                    spec_lbl.push_str(&format!(" · {}K", d.temp_k));
                }
                let sw = (spec_lbl.chars().count() as f32 * 5.2 + 14.0)
                    .min(rect.width - 14.0)
                    .max(60.0);
                let sx = cx - sw * 0.5;
                let sy = rect.y + rect.height - 23.0;
                let sp = Path::rounded_rectangle(
                    Point::new(sx, sy),
                    Size::new(sw, 16.5),
                    6.0.into(),
                );
                frame.fill(&sp, c.chip_fill);
                frame.fill_text(canvas::Text {
                    content: spec_lbl,
                    position: Point::new(cx, sy + 8.2),
                    color: self.chip_ink,
                    size: 8.8.into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }
        }

        // 4. Top-left hint + Top-right total logical canvas dimension pill
        frame.fill_text(canvas::Text {
            content: "DRAG MONITOR TO ARRANGE · MAGNETIC SNAP".into(),
            position: Point::new(14.0, 14.0),
            color: Color { a: 0.65, ..c.ink_sub },
            size: 8.8.into(),
            font: BOLD_FONT,
            align_x: iced::alignment::Horizontal::Left.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        let bb_txt = format!(
            "DESKTOP {:.0} × {:.0}  (min {:.0}, {:.0})",
            vp.span_w, vp.span_h, vp.min_x, vp.min_y
        );
        frame.fill_text(canvas::Text {
            content: bb_txt,
            position: Point::new(bounds.width - 14.0, 14.0),
            color: Color { a: 0.78, ..c.accent_mint },
            size: 8.8.into(),
            font: BOLD_FONT,
            align_x: iced::alignment::Horizontal::Right.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_draft(name: &str, w: u32, h: u32, x: i32, y: i32) -> DisplayDraft {
        DisplayDraft {
            name: name.into(),
            make: "Test".into(),
            model: "Panel".into(),
            physical_w_mm: 340,
            physical_h_mm: 190,
            modes: vec![
                NiriOutputMode {
                    width: 1920,
                    height: 1080,
                    refresh_mhz: 144_000,
                    is_preferred: true,
                },
                NiriOutputMode {
                    width: 1920,
                    height: 1080,
                    refresh_mhz: 60_000,
                    is_preferred: false,
                },
                NiriOutputMode {
                    width: 3840,
                    height: 2160,
                    refresh_mhz: 30_000,
                    is_preferred: false,
                },
            ],
            vrr_supported: true,
            enabled: true,
            width: w,
            height: h,
            refresh_mhz: 144_000,
            scale: 1.0,
            x,
            y,
            transform: "Normal".into(),
            vrr: "off".into(),
            brightness: 100,
            temp_k: 6500,
        }
    }

    #[test]
    fn magnetic_snap_flushes_adjacent_monitors() {
        let drafts = vec![
            make_draft("eDP-1", 1920, 1080, 0, 0),
            make_draft("HDMI-A-2", 1920, 1080, 1955, 28),
        ];
        let (sx, sy, guides) = snap_monitor_pos(&drafts, 1, 1955.0, 28.0);
        assert_eq!(sx, 1920);
        assert_eq!(sy, 0);
        assert_eq!(guides.len(), 2);
    }

    #[test]
    fn presets_and_resolution_dedup_work_cleanly() {
        let mut st = DisplayStudioState::new();
        st.drafts = vec![
            make_draft("eDP-1", 1920, 1080, 0, 0),
            make_draft("HDMI-A-2", 1920, 1080, 1920, 0),
        ];
        assert_eq!(st.drafts[0].unique_resolutions(), vec![(3840, 2160), (1920, 1080)]);
        assert_eq!(st.drafts[0].rates_for_current_res(), vec![144_000, 60_000]);

        st.apply_quick_preset(QuickLayoutPreset::ExtendAbove);
        assert_eq!(st.drafts[1].y, 0);
        assert_eq!(st.drafts[0].y, 1080);

        st.apply_quick_preset(QuickLayoutPreset::ExternalOnly);
        assert!(!st.drafts[0].enabled);
        assert!(st.drafts[1].enabled);

        st.apply_quick_preset(QuickLayoutPreset::LaptopOnly);
        assert!(st.drafts[0].enabled);
        assert!(!st.drafts[1].enabled);
    }
}
