//! Wave C — Desktop Scrapbook Widgets, 4-Mode PipeWire FFT Desktop Audio Visualizer
//! & Interactive Edit Desktop Mode (`Mod+Alt+E` / `wibu-ctl ui desktop edit`).
//!
//! Renders on `Layer::Bottom` (and automatically suspends to 0% CPU/GPU & 0 surfaces whenever
//! windows occupy the active Niri workspace if `desktop_auto_suspend` is enabled).
//! In Edit Mode, promotes to `Layer::Overlay` with a 16px snap-to-grid canvas, live drag-and-drop,
//! resize controls, 25-step Undo stack, and built-in/custom layout presets.

use crate::config::local_clock_formatted;
use crate::desktop_info::DesktopExtras;
use crate::lyrics_hud::active_lyric_index;
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_pill_btn, sekai_plate, sekai_slanted_gauge,
};
use crate::spectrum::NUM_BARS;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, row, scrollable, stack, text,
    text_input,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Point, Rectangle, Shadow,
    Size, Vector,
};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::OnceLock;
use wibu_proto::{LaptopStatus, LyricsSnapshot, ThemePalette};

pub const DESKTOP_SZ: (u32, u32) = (1920, 1080);
pub const GRID_SNAP: f32 = 16.0;
const MAX_UNDO: usize = 25;
pub const TODO_INPUT_ID: &str = "wibu-desktop-todo-input";
pub const NOTE_INPUT_ID: &str = "wibu-desktop-note-input";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Clock,
    Todo,
    Notes,
    Profile,
    Lyrics,
    Visualizer,
}

impl WidgetKind {
    pub const ALL: [Self; 6] = [
        Self::Clock,
        Self::Todo,
        Self::Notes,
        Self::Profile,
        Self::Lyrics,
        Self::Visualizer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Clock => "Clock",
            Self::Todo => "To-Do",
            Self::Notes => "Notes",
            Self::Profile => "Profile",
            Self::Lyrics => "Lyrics",
            Self::Visualizer => "Visualizer",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Clock => "\u{e8b5}",
            Self::Todo => "\u{e834}",
            Self::Notes => "\u{f1cc}",
            Self::Profile => "\u{e853}",
            Self::Lyrics => "\u{e05f}",
            Self::Visualizer => "\u{e01d}",
        }
    }

    pub fn min_size(self) -> (f32, f32) {
        match self {
            Self::Clock => (288.0, 160.0),
            Self::Todo => (272.0, 208.0),
            Self::Notes => (272.0, 192.0),
            Self::Profile => (288.0, 192.0),
            Self::Lyrics => (320.0, 160.0),
            Self::Visualizer => (448.0, 144.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VizStyle {
    Tide,
    Bars,
    Ring,
    Scope,
}

impl VizStyle {
    pub const ALL: [Self; 4] = [Self::Tide, Self::Bars, Self::Ring, Self::Scope];

    pub fn label(self) -> &'static str {
        match self {
            Self::Tide => "Tide",
            Self::Bars => "Bars",
            Self::Ring => "Ring",
            Self::Scope => "Scope",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Tide => Self::Bars,
            Self::Bars => Self::Ring,
            Self::Ring => Self::Scope,
            Self::Scope => Self::Tide,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteTint {
    Mint,
    Peach,
    Lavender,
    Butter,
}

impl NoteTint {
    pub const ALL: [Self; 4] = [Self::Mint, Self::Peach, Self::Lavender, Self::Butter];

    fn colors(self, c: SekaiPalette, is_dark: bool) -> (Color, Color) {
        let accent = match self {
            Self::Mint => c.accent_mint,
            Self::Peach => c.peach_top,
            Self::Lavender => c.lavender,
            Self::Butter => c.yellow,
        };
        let body = if is_dark {
            mix_col(c.surface, accent, 0.14)
        } else {
            mix_col(c.surface, accent, 0.24)
        };
        (accent, body)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutPreset {
    SekaiStudio,
    Minimal,
    Audiophile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WidgetLayout {
    pub kind: WidgetKind,
    pub enabled: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TodoEntry {
    pub id: u64,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StickyNote {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub tint: NoteTint,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DesktopWidgetsData {
    pub widgets: Vec<WidgetLayout>,
    pub viz_style: VizStyle,
    pub todos: Vec<TodoEntry>,
    pub notes: Vec<StickyNote>,
    pub active_note: usize,
    pub custom_preset: Option<Vec<WidgetLayout>>,
    pub next_id: u64,
}

impl Default for DesktopWidgetsData {
    fn default() -> Self {
        Self {
            widgets: preset_layouts(LayoutPreset::SekaiStudio),
            viz_style: VizStyle::Tide,
            todos: vec![
                TodoEntry {
                    id: 1,
                    text: "Tekan Mod+Alt+E untuk atur posisi widget".into(),
                    done: false,
                },
                TodoEntry {
                    id: 2,
                    text: "Putar musik untuk lihat Desktop FFT Visualizer".into(),
                    done: false,
                },
            ],
            notes: vec![
                StickyNote {
                    id: 10,
                    title: "Catatan Cepat".into(),
                    body: "Klik tab + atau ketik langsung untuk simpan ide harian di desktop.".into(),
                    tint: NoteTint::Mint,
                },
                StickyNote {
                    id: 11,
                    title: "Preset Audio".into(),
                    body: "IEM & Speaker otomatis ganti EQ saat colok/Bluetooth nyambung.".into(),
                    tint: NoteTint::Lavender,
                },
            ],
            active_note: 0,
            custom_preset: None,
            next_id: 20,
        }
    }
}

pub fn preset_layouts(preset: LayoutPreset) -> Vec<WidgetLayout> {
    match preset {
        LayoutPreset::SekaiStudio => vec![
            WidgetLayout { kind: WidgetKind::Clock, enabled: true, x: 80.0, y: 80.0, w: 320.0, h: 176.0 },
            WidgetLayout { kind: WidgetKind::Todo, enabled: true, x: 80.0, y: 272.0, w: 320.0, h: 256.0 },
            WidgetLayout { kind: WidgetKind::Notes, enabled: true, x: 80.0, y: 544.0, w: 320.0, h: 224.0 },
            WidgetLayout { kind: WidgetKind::Profile, enabled: true, x: 1520.0, y: 80.0, w: 320.0, h: 208.0 },
            WidgetLayout { kind: WidgetKind::Lyrics, enabled: true, x: 1440.0, y: 560.0, w: 400.0, h: 208.0 },
            WidgetLayout { kind: WidgetKind::Visualizer, enabled: true, x: 448.0, y: 800.0, w: 1024.0, h: 208.0 },
        ],
        LayoutPreset::Minimal => vec![
            WidgetLayout { kind: WidgetKind::Clock, enabled: true, x: 80.0, y: 80.0, w: 320.0, h: 176.0 },
            WidgetLayout { kind: WidgetKind::Todo, enabled: false, x: 80.0, y: 272.0, w: 320.0, h: 256.0 },
            WidgetLayout { kind: WidgetKind::Notes, enabled: false, x: 80.0, y: 544.0, w: 320.0, h: 224.0 },
            WidgetLayout { kind: WidgetKind::Profile, enabled: true, x: 1520.0, y: 80.0, w: 320.0, h: 208.0 },
            WidgetLayout { kind: WidgetKind::Lyrics, enabled: false, x: 1440.0, y: 560.0, w: 400.0, h: 208.0 },
            WidgetLayout { kind: WidgetKind::Visualizer, enabled: true, x: 464.0, y: 832.0, w: 992.0, h: 176.0 },
        ],
        LayoutPreset::Audiophile => vec![
            WidgetLayout { kind: WidgetKind::Clock, enabled: true, x: 80.0, y: 80.0, w: 320.0, h: 176.0 },
            WidgetLayout { kind: WidgetKind::Todo, enabled: false, x: 80.0, y: 272.0, w: 320.0, h: 256.0 },
            WidgetLayout { kind: WidgetKind::Notes, enabled: false, x: 80.0, y: 544.0, w: 320.0, h: 224.0 },
            WidgetLayout { kind: WidgetKind::Profile, enabled: true, x: 80.0, y: 272.0, w: 320.0, h: 208.0 },
            WidgetLayout { kind: WidgetKind::Lyrics, enabled: true, x: 1424.0, y: 80.0, w: 416.0, h: 224.0 },
            WidgetLayout { kind: WidgetKind::Visualizer, enabled: true, x: 384.0, y: 768.0, w: 1152.0, h: 240.0 },
        ],
    }
}

#[derive(Debug, Clone)]
pub enum DesktopMsg {
    ExitEditMode,
    ToggleWidget(WidgetKind),
    DragStart(WidgetKind),
    ResizeWidget(WidgetKind, f32, f32),
    SetVizStyle(VizStyle),
    CycleVizStyle,
    ApplyPreset(LayoutPreset),
    SaveCustomPreset,
    LoadCustomPreset,
    Undo,
    ToggleAutoSuspend,
    // To-Do interactions
    TodoDraftChanged(String),
    TodoAdd,
    TodoToggle(u64),
    TodoDelete(u64),
    // Sticky Notes interactions
    NoteSelect(usize),
    NoteAdd,
    NoteDelete(usize),
    NoteSetTint(NoteTint),
    NoteBodyChanged(String),
    // Lyrics quick interactions
    LyricsTogglePlay,
    LyricsNudge(i32),
}

#[derive(Debug, Clone)]
struct DragSession {
    kind: WidgetKind,
    start_x: f32,
    start_y: f32,
    origin_cursor: Option<Point>,
    before_snapshot: Vec<WidgetLayout>,
}

pub struct DesktopWidgetsState {
    pub data: DesktopWidgetsData,
    pub edit_mode: bool,
    pub selected: Option<WidgetKind>,
    pub todo_draft: String,
    pub status_hint: Option<String>,
    pub phase: f32,
    undo_stack: Vec<Vec<WidgetLayout>>,
    dragging: Option<DragSession>,
}

impl Default for DesktopWidgetsState {
    fn default() -> Self {
        Self::load()
    }
}

fn state_file_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("wibu-shell/desktop-widgets.json")
}

fn snap_grid(v: f32) -> f32 {
    (v / GRID_SNAP).round() * GRID_SNAP
}

fn clamp_widget_rect(kind: WidgetKind, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    let (min_w, min_h) = kind.min_size();
    let max_w = (DESKTOP_SZ.0 as f32) - 64.0;
    let max_h = (DESKTOP_SZ.1 as f32) - 120.0;
    let cw = snap_grid(w.clamp(min_w, max_w)).max(min_w);
    let ch = snap_grid(h.clamp(min_h, max_h)).max(min_h);
    let cx = snap_grid(x).clamp(16.0, ((DESKTOP_SZ.0 as f32) - cw - 16.0).max(16.0));
    let cy = snap_grid(y).clamp(64.0, ((DESKTOP_SZ.1 as f32) - ch - 16.0).max(64.0));
    (cx, cy, cw, ch)
}

fn user_host_cached() -> &'static (String, String) {
    static INFO: OnceLock<(String, String)> = OnceLock::new();
    INFO.get_or_init(|| {
        let user = std::env::var("USER").unwrap_or_else(|_| "wibu".into());
        let host = std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "archlinux".into());
        (user, host)
    })
}

fn read_uptime_short() -> String {
    let Ok(raw) = std::fs::read_to_string("/proc/uptime") else {
        return "--".into();
    };
    let secs = raw
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    if hours > 0 {
        format!("{hours}j {mins:02}m")
    } else {
        format!("{mins}m")
    }
}

fn day_progress_frac() -> f32 {
    // SAFETY: localtime_r reads local wall-clock time into stack struct.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return 0.5;
        }
        let secs = (tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec) as f32;
        (secs / 86_400.0).clamp(0.0, 1.0)
    }
}

impl DesktopWidgetsState {
    pub fn load() -> Self {
        let data = std::fs::read_to_string(state_file_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<DesktopWidgetsData>(&raw).ok())
            .map(|mut d| {
                // Ensure every WidgetKind exists even after upgrades
                let defaults = preset_layouts(LayoutPreset::SekaiStudio);
                for def in defaults {
                    if !d.widgets.iter().any(|w| w.kind == def.kind) {
                        d.widgets.push(def);
                    }
                }
                if d.notes.is_empty() {
                    d.notes = DesktopWidgetsData::default().notes;
                }
                d.active_note = d.active_note.min(d.notes.len().saturating_sub(1));
                d
            })
            .unwrap_or_default();

        Self {
            data,
            edit_mode: false,
            selected: None,
            todo_draft: String::new(),
            status_hint: None,
            phase: 0.0,
            undo_stack: Vec::new(),
            dragging: None,
        }
    }

    pub fn save(&self) {
        #[cfg(not(test))]
        {
            let path = state_file_path();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&self.data) {
                let tmp = path.with_extension("tmp");
                if std::fs::write(&tmp, json).is_ok() {
                    let _ = std::fs::rename(tmp, path);
                }
            }
        }
    }

    pub fn is_enabled(&self, kind: WidgetKind) -> bool {
        self.data
            .widgets
            .iter()
            .find(|w| w.kind == kind)
            .map(|w| w.enabled)
            .unwrap_or(false)
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some()
    }

    #[cfg(test)]
    pub fn undo_count(&self) -> usize {
        self.undo_stack.len()
    }

    fn push_undo(&mut self, snap: Vec<WidgetLayout>) {
        if self.undo_stack.last() == Some(&snap) {
            return;
        }
        self.undo_stack.push(snap);
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.remove(0);
        }
    }

    pub fn handle_msg(&mut self, msg: DesktopMsg) -> bool {
        match msg {
            DesktopMsg::ExitEditMode => {
                self.edit_mode = false;
                self.dragging = None;
                self.selected = None;
                self.save();
                false
            }
            DesktopMsg::ToggleWidget(kind) => {
                let snap = self.data.widgets.clone();
                let mut next_en = None;
                if let Some(w) = self.data.widgets.iter_mut().find(|w| w.kind == kind) {
                    w.enabled = !w.enabled;
                    next_en = Some(w.enabled);
                }
                if let Some(en) = next_en {
                    self.push_undo(snap);
                    self.selected = if en { Some(kind) } else { None };
                    self.save();
                }
                true
            }
            DesktopMsg::DragStart(kind) => {
                if !self.edit_mode {
                    return false;
                }
                self.selected = Some(kind);
                if let Some(w) = self.data.widgets.iter().find(|w| w.kind == kind) {
                    self.dragging = Some(DragSession {
                        kind,
                        start_x: w.x,
                        start_y: w.y,
                        origin_cursor: None,
                        before_snapshot: self.data.widgets.clone(),
                    });
                }
                false
            }
            DesktopMsg::ResizeWidget(kind, dw, dh) => {
                let snap = self.data.widgets.clone();
                let mut resized = false;
                if let Some(w) = self.data.widgets.iter_mut().find(|w| w.kind == kind) {
                    let (nx, ny, nw, nh) =
                        clamp_widget_rect(kind, w.x, w.y, w.w + dw, w.h + dh);
                    if (nw - w.w).abs() > 0.5 || (nh - w.h).abs() > 0.5 {
                        w.x = nx;
                        w.y = ny;
                        w.w = nw;
                        w.h = nh;
                        resized = true;
                    }
                }
                if resized {
                    self.push_undo(snap);
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::SetVizStyle(style) => {
                self.data.viz_style = style;
                self.status_hint = Some(format!("Visualizer: {}", style.label()));
                self.save();
                true
            }
            DesktopMsg::CycleVizStyle => {
                let next = self.data.viz_style.next();
                self.data.viz_style = next;
                self.status_hint = Some(format!("Visualizer: {}", next.label()));
                self.save();
                true
            }
            DesktopMsg::ApplyPreset(preset) => {
                let snap = self.data.widgets.clone();
                self.push_undo(snap);
                self.data.widgets = preset_layouts(preset);
                let name = match preset {
                    LayoutPreset::SekaiStudio => "Sekai Studio",
                    LayoutPreset::Minimal => "Minimal",
                    LayoutPreset::Audiophile => "Audiophile",
                };
                self.status_hint = Some(format!("Preset '{name}' diterapkan!"));
                self.save();
                true
            }
            DesktopMsg::SaveCustomPreset => {
                self.data.custom_preset = Some(self.data.widgets.clone());
                self.status_hint = Some("Layout Custom berhasil disimpan!".into());
                self.save();
                true
            }
            DesktopMsg::LoadCustomPreset => {
                if let Some(custom) = self.data.custom_preset.clone() {
                    let snap = self.data.widgets.clone();
                    self.push_undo(snap);
                    self.data.widgets = custom;
                    self.status_hint = Some("Layout Custom dimuat!".into());
                    self.save();
                    return true;
                }
                self.status_hint = Some("Belum ada preset Custom tersimpan".into());
                false
            }
            DesktopMsg::Undo => {
                if let Some(prev) = self.undo_stack.pop() {
                    self.data.widgets = prev;
                    self.status_hint = Some("Undo berhasil!".into());
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::TodoDraftChanged(s) => {
                self.todo_draft = s;
                false
            }
            DesktopMsg::TodoAdd => {
                let trimmed = self.todo_draft.trim().to_string();
                if !trimmed.is_empty() {
                    let id = self.data.next_id;
                    self.data.next_id += 1;
                    self.data.todos.insert(
                        0,
                        TodoEntry {
                            id,
                            text: trimmed,
                            done: false,
                        },
                    );
                    self.todo_draft.clear();
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::TodoToggle(id) => {
                if let Some(item) = self.data.todos.iter_mut().find(|t| t.id == id) {
                    item.done = !item.done;
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::TodoDelete(id) => {
                let before = self.data.todos.len();
                self.data.todos.retain(|t| t.id != id);
                if self.data.todos.len() != before {
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::NoteSelect(idx) => {
                if idx < self.data.notes.len() {
                    self.data.active_note = idx;
                    self.save();
                }
                false
            }
            DesktopMsg::NoteAdd => {
                if self.data.notes.len() < 4 {
                    let id = self.data.next_id;
                    self.data.next_id += 1;
                    let tint = NoteTint::ALL[self.data.notes.len() % NoteTint::ALL.len()];
                    self.data.notes.push(StickyNote {
                        id,
                        title: format!("Catatan #{}", self.data.notes.len() + 1),
                        body: String::new(),
                        tint,
                    });
                    self.data.active_note = self.data.notes.len() - 1;
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::NoteDelete(idx) => {
                if self.data.notes.len() > 1 && idx < self.data.notes.len() {
                    self.data.notes.remove(idx);
                    self.data.active_note =
                        self.data.active_note.min(self.data.notes.len() - 1);
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::NoteSetTint(tint) => {
                if let Some(n) = self.data.notes.get_mut(self.data.active_note) {
                    n.tint = tint;
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::NoteBodyChanged(body) => {
                if let Some(n) = self.data.notes.get_mut(self.data.active_note) {
                    n.body = body;
                    self.save();
                    return true;
                }
                false
            }
            DesktopMsg::ToggleAutoSuspend
            | DesktopMsg::LyricsTogglePlay
            | DesktopMsg::LyricsNudge(_) => false,
        }
    }

    pub fn on_cursor_moved(&mut self, pos: Point) {
        let Some(drag) = self.dragging.as_mut() else {
            return;
        };
        let origin = *drag.origin_cursor.get_or_insert(pos);
        let dx = pos.x - origin.x;
        let dy = pos.y - origin.y;
        let kind = drag.kind;
        let sx = drag.start_x;
        let sy = drag.start_y;
        if let Some(w) = self.data.widgets.iter_mut().find(|w| w.kind == kind) {
            let (nx, ny, _, _) = clamp_widget_rect(kind, sx + dx, sy + dy, w.w, w.h);
            w.x = nx;
            w.y = ny;
        }
    }

    pub fn on_pointer_released(&mut self) {
        if let Some(drag) = self.dragging.take()
            && drag.before_snapshot != self.data.widgets
        {
            self.push_undo(drag.before_snapshot);
            self.save();
        }
    }

    pub fn step_phase(&mut self, dt_secs: f32) {
        self.phase = (self.phase + dt_secs * 2.2) % (TAU * 100.0);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        laptop: &'a LaptopStatus,
        extras: &'a DesktopExtras,
        lyrics: &'a LyricsSnapshot,
        album_art: Option<&'a image::Handle>,
        media_pos_ms: i64,
        spectrum_bars: &'a [f32; NUM_BARS],
        spectrum_peaks: &'a [f32; NUM_BARS],
        clock_24h: bool,
        auto_suspend: bool,
    ) -> Element<'a, DesktopMsg> {
        let c = SekaiPalette::from_theme(palette);
        let mut layers: Vec<Element<'a, DesktopMsg>> = Vec::new();

        // 1. In Edit Mode, render subtle 16px alignment grid backdrop
        if self.edit_mode {
            let active_rect = self
                .selected
                .and_then(|k| self.data.widgets.iter().find(|w| w.kind == k && w.enabled))
                .map(|w| Rectangle::new(Point::new(w.x, w.y), Size::new(w.w, w.h)));
            layers.push(
                Canvas::new(EditGridCanvas {
                    c,
                    active_rect,
                    dragging: self.dragging.is_some(),
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            );
        }

        // 2. Render each enabled desktop widget at its snapped (x, y, w, h)
        for wl in &self.data.widgets {
            if !wl.enabled {
                continue;
            }
            let body: Element<'a, DesktopMsg> = match wl.kind {
                WidgetKind::Clock => self.view_clock(c, extras, clock_24h),
                WidgetKind::Todo => self.view_todo(c),
                WidgetKind::Notes => self.view_notes(c, palette.is_dark),
                WidgetKind::Profile => self.view_profile(c, palette, laptop, extras),
                WidgetKind::Lyrics => {
                    self.view_lyrics(c, extras, lyrics, album_art, media_pos_ms)
                }
                WidgetKind::Visualizer => {
                    self.view_visualizer(c, extras, spectrum_bars, spectrum_peaks)
                }
            };

            let wrapped = if self.edit_mode {
                let is_sel = self.selected == Some(wl.kind);
                self.wrap_edit_chrome(wl, body, is_sel, c)
            } else {
                container(body).width(wl.w).height(wl.h).into()
            };

            let x = wl.x;
            let y = wl.y;
            layers.push(
                float(container(wrapped).width(wl.w).height(wl.h))
                    .translate(move |_, _| Vector::new(x, y))
                    .into(),
            );
        }

        // 3. Floating SekaiPop Edit Toolbar (Top Center) when in Edit Mode
        if self.edit_mode {
            let toolbar = self.view_edit_toolbar(c, auto_suspend);
            layers.push(
                container(toolbar)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 64.0,
                        right: 16.0,
                        bottom: 0.0,
                        left: 16.0,
                    })
                    .center_x(Length::Fill)
                    .into(),
            );
        }

        iced::widget::Stack::with_children(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn wrap_edit_chrome<'a>(
        &'a self,
        wl: &WidgetLayout,
        inner: Element<'a, DesktopMsg>,
        selected: bool,
        c: SekaiPalette,
    ) -> Element<'a, DesktopMsg> {
        let kind = wl.kind;
        let handle = mouse_area(
            container(
                row![
                    text("\u{e945}")
                        .font(MS_FONT)
                        .size(14.0)
                        .color(c.on_accent),
                    text(kind.label())
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.on_accent),
                    Space::new().width(Length::Fill),
                    mini_edit_btn("W-", c, DesktopMsg::ResizeWidget(kind, -32.0, 0.0)),
                    mini_edit_btn("W+", c, DesktopMsg::ResizeWidget(kind, 32.0, 0.0)),
                    mini_edit_btn("H-", c, DesktopMsg::ResizeWidget(kind, 0.0, -32.0)),
                    mini_edit_btn("H+", c, DesktopMsg::ResizeWidget(kind, 0.0, 32.0)),
                    mini_edit_btn("×", c, DesktopMsg::ToggleWidget(kind)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([3, 7])
            .style(move |_| container::Style {
                background: Some(Background::Color(if selected {
                    c.accent_mint
                } else {
                    c.accent_cyan
                })),
                border: Border {
                    color: c.line,
                    width: 1.4,
                    radius: iced::border::Radius {
                        top_left: 12.0,
                        top_right: 12.0,
                        bottom_right: 4.0,
                        bottom_left: 4.0,
                    },
                },
                ..Default::default()
            }),
        )
        .on_press(DesktopMsg::DragStart(kind));

        container(
            column![
                handle,
                container(inner)
                    .width(Length::Fill)
                    .height(Length::Fill),
            ]
            .spacing(2),
        )
        .width(wl.w)
        .height(wl.h)
        .style(move |_| container::Style {
            border: Border {
                color: if selected { c.accent_mint } else { c.ring_white },
                width: if selected { 2.4 } else { 1.4 },
                radius: 15.0.into(),
            },
            ..Default::default()
        })
        .into()
    }

    fn view_edit_toolbar<'a>(
        &'a self,
        c: SekaiPalette,
        auto_suspend: bool,
    ) -> Element<'a, DesktopMsg> {
        let mut widgets_row = row![
            sekai_diamond(8.0, c.accent_mint, Color::TRANSPARENT),
            text("EDIT DESKTOP")
                .font(BOLD_FONT)
                .size(10.5)
                .color(c.ink),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        for kind in WidgetKind::ALL {
            let on = self.is_enabled(kind);
            widgets_row = widgets_row.push(
                button(
                    row![
                        text(kind.icon())
                            .font(MS_FONT)
                            .size(13.0)
                            .color(if on { c.on_accent } else { c.accent_mint }),
                        text(kind.label())
                            .font(BOLD_FONT)
                            .size(9.5)
                            .color(if on { c.on_accent } else { c.ink })
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([4, 8])
                .on_press(DesktopMsg::ToggleWidget(kind))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if on {
                            c.accent_mint
                        } else if hov {
                            mix_col(c.surface_tile, c.accent_cyan, 0.22)
                        } else {
                            c.surface_tile
                        })),
                        border: Border {
                            color: if on { c.line } else { c.surface_divider },
                            width: if on { 1.3 } else { 1.0 },
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
        }

        let undo_lbl = if self.undo_stack.is_empty() {
            "Undo".to_string()
        } else {
            format!("Undo ({})", self.undo_stack.len())
        };

        let mut actions_row = row![
            text("PRESET")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub),
            toolbar_chip(
                "Studio",
                false,
                c,
                DesktopMsg::ApplyPreset(LayoutPreset::SekaiStudio),
            ),
            toolbar_chip(
                "Minimal",
                false,
                c,
                DesktopMsg::ApplyPreset(LayoutPreset::Minimal),
            ),
            toolbar_chip(
                "Audiophile",
                false,
                c,
                DesktopMsg::ApplyPreset(LayoutPreset::Audiophile),
            ),
            toolbar_chip("Simpan", false, c, DesktopMsg::SaveCustomPreset),
            toolbar_chip(
                "Muat",
                self.data.custom_preset.is_some(),
                c,
                DesktopMsg::LoadCustomPreset,
            ),
            Space::new().width(8),
            text("VIZ").font(BOLD_FONT).size(9.5).color(c.ink_sub),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        for st in VizStyle::ALL {
            actions_row = actions_row.push(toolbar_chip(
                st.label(),
                self.data.viz_style == st,
                c,
                DesktopMsg::SetVizStyle(st),
            ));
        }

        actions_row = actions_row
            .push(Space::new().width(8))
            .push(toolbar_chip(
                if auto_suspend {
                    "Auto-Hide ON"
                } else {
                    "Always On"
                },
                auto_suspend,
                c,
                DesktopMsg::ToggleAutoSuspend,
            ))
            .push(toolbar_chip_owned(undo_lbl, false, c, DesktopMsg::Undo))
            .push(
                container(sekai_pill_btn(
                    text("SELESAI (ESC)")
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.on_accent)
                        .wrapping(text::Wrapping::None)
                        .into(),
                    Background::Color(c.accent_mint),
                    10.0,
                    [4, 10],
                    c,
                    DesktopMsg::ExitEditMode,
                ))
                .width(Length::Shrink),
            );

        let hint = self
            .status_hint
            .as_deref()
            .unwrap_or("Tarik bar warna di atas tiap widget untuk pindah (snap 16px) · Ctrl+Z: Undo · Esc: Simpan & Tutup");

        let inner = column![
            widgets_row,
            actions_row,
            text(hint).font(MED_FONT).size(9.8).color(c.ink_sub),
        ]
        .spacing(6)
        .align_x(Alignment::Center);

        sekai_card(inner.into(), 1080.0, 10, c)
    }

    // -----------------------------------------------------------------------
    // 1. Sticker Clock Widget (4 chunky keycaps + Day progress + Weather)
    // -----------------------------------------------------------------------
    fn view_clock<'a>(
        &'a self,
        c: SekaiPalette,
        extras: &'a DesktopExtras,
        clock_24h: bool,
    ) -> Element<'a, DesktopMsg> {
        let (hm, dt) = local_clock_formatted(clock_24h, false);
        let digits: Vec<char> = hm.chars().filter(|ch| ch.is_ascii_digit()).take(4).collect();
        let d0 = digits.first().copied().unwrap_or('0');
        let d1 = digits.get(1).copied().unwrap_or('0');
        let d2 = digits.get(2).copied().unwrap_or('0');
        let d3 = digits.get(3).copied().unwrap_or('0');

        let keycap = |ch: char, accent: Color| {
            container(
                text(ch.to_string())
                    .font(BOLD_FONT)
                    .size(34.0)
                    .color(c.on_accent),
            )
            .width(52.0)
            .height(62.0)
            .center_x(52.0)
            .center_y(62.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(accent)),
                border: Border {
                    color: c.line,
                    width: 2.2,
                    radius: 13.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 3.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            })
        };

        let colon = column![
            sekai_diamond(8.0, c.accent_mint, Color::TRANSPARENT),
            sekai_diamond(8.0, c.accent_cyan, Color::TRANSPARENT),
        ]
        .spacing(8)
        .align_x(Alignment::Center);

        let caps = row![
            keycap(d0, c.accent_mint),
            keycap(d1, c.accent_mint),
            colon,
            keycap(d2, c.accent_cyan),
            keycap(d3, c.accent_cyan),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let day_frac = day_progress_frac();
        let day_pct = (day_frac * 100.0).round() as u8;

        let weather_chip = sekai_chip_pill(
            text(format!("{} · {}", extras.weather_temp, extras.weather_label))
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            9.0,
            [2, 8],
            c,
        );

        let top_row = row![
            sekai_diamond(7.0, c.accent_mint, Color::TRANSPARENT),
            text(dt).font(BOLD_FONT).size(11.5).color(c.ink),
            Space::new().width(Length::Fill),
            weather_chip,
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let day_bar = row![
            text(format!("DAY {day_pct}%"))
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub),
            sekai_slanted_gauge(
                day_frac * 100.0,
                c.accent_mint,
                c.accent_cyan,
                c.surface_hover,
                c.line,
                12.0,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let content = column![top_row, container(caps).width(Length::Fill).center_x(Length::Fill), day_bar]
            .spacing(10);

        desktop_card(content.into(), c)
    }

    // -----------------------------------------------------------------------
    // 2. To-Do Checklist Widget
    // -----------------------------------------------------------------------
    fn view_todo<'a>(&'a self, c: SekaiPalette) -> Element<'a, DesktopMsg> {
        let done_n = self.data.todos.iter().filter(|t| t.done).count();
        let total_n = self.data.todos.len();

        let header = row![
            sekai_diamond(8.0, c.accent_mint, Color::TRANSPARENT),
            text("TO-DO CHECKLIST")
                .font(BOLD_FONT)
                .size(11.0)
                .color(c.ink),
            Space::new().width(Length::Fill),
            container(
                text(format!("{done_n}/{total_n}"))
                    .font(BOLD_FONT)
                    .size(9.5)
                    .color(c.on_accent),
            )
            .padding([2, 7])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.accent_mint)),
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let input_row = row![
            text_input("+ Tambah tugas...", &self.todo_draft)
                .id(TODO_INPUT_ID)
                .on_input(DesktopMsg::TodoDraftChanged)
                .on_submit(DesktopMsg::TodoAdd)
                .padding([5, 9])
                .size(11.0)
                .style(move |_, _| text_input::Style {
                    background: Background::Color(c.surface_tile),
                    border: Border {
                        color: c.surface_divider,
                        width: 1.1,
                        radius: 9.0.into(),
                    },
                    icon: c.accent_mint,
                    placeholder: c.ink_sub,
                    value: c.ink,
                    selection: Color { a: 0.35, ..c.accent_cyan },
                }),
            button(
                text("\u{e145}")
                    .font(MS_FONT)
                    .size(15.0)
                    .color(c.on_accent),
            )
            .padding([4, 7])
            .on_press(DesktopMsg::TodoAdd)
            .style(move |_, _| button::Style {
                background: Some(Background::Color(c.accent_mint)),
                border: Border {
                    color: c.line,
                    width: 1.2,
                    radius: 9.0.into(),
                },
                ..Default::default()
            }),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        let mut list = column![].spacing(5).width(Length::Fill);
        if self.data.todos.is_empty() {
            list = list.push(
                container(
                    text("Semua beres! Tambah tugas baru di atas.")
                        .font(MED_FONT)
                        .size(11.0)
                        .color(c.ink_sub),
                )
                .padding([16, 4])
                .width(Length::Fill)
                .center_x(Length::Fill),
            );
        } else {
            for item in &self.data.todos {
                let done = item.done;
                let id = item.id;
                let chk = button(
                    row![
                        text(if done { "\u{e834}" } else { "\u{e835}" })
                            .font(MS_FONT)
                            .size(16.0)
                            .color(if done { c.green } else { c.accent_mint }),
                        text(item.text.as_str())
                            .font(MED_FONT)
                            .size(11.2)
                            .color(if done { c.ink_sub } else { c.ink }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([5, 7])
                .on_press(DesktopMsg::TodoToggle(id))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if hov {
                            mix_col(c.surface_hover, c.accent_cyan, 0.20)
                        } else {
                            c.surface_hover
                        })),
                        border: Border {
                            color: Color { a: 0.30, ..c.surface_divider },
                            width: 1.0,
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }
                });

                let del = button(
                    text("\u{e5cd}")
                        .font(MS_FONT)
                        .size(13.0)
                        .color(c.coral),
                )
                .padding([4, 5])
                .on_press(DesktopMsg::TodoDelete(id))
                .style(|_, _| button::Style::default());

                list = list.push(row![chk, del].spacing(3).align_y(Alignment::Center));
            }
        }

        let scroll = scrollable(list)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .height(Length::Fill)
            .width(Length::Fill);

        desktop_card(column![header, input_row, scroll].spacing(7).into(), c)
    }

    // -----------------------------------------------------------------------
    // 3. Sticky Notes Widget (4 pastel tints + multi-note tabs)
    // -----------------------------------------------------------------------
    fn view_notes<'a>(&'a self, c: SekaiPalette, is_dark: bool) -> Element<'a, DesktopMsg> {
        let active_idx = self.data.active_note.min(self.data.notes.len().saturating_sub(1));
        let note = &self.data.notes[active_idx];
        let (accent, body_bg) = note.tint.colors(c, is_dark);

        let mut tabs = row![].spacing(4).align_y(Alignment::Center);
        for (i, _n) in self.data.notes.iter().enumerate() {
            let act = i == active_idx;
            tabs = tabs.push(
                button(
                    text(format!("#{}", i + 1))
                        .font(BOLD_FONT)
                        .size(9.5)
                        .color(if act { c.on_accent } else { c.ink }),
                )
                .padding([3, 7])
                .on_press(DesktopMsg::NoteSelect(i))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if act { accent } else { c.surface_tile })),
                    border: Border {
                        color: if act { c.line } else { c.surface_divider },
                        width: 1.0,
                        radius: 7.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }
        if self.data.notes.len() < 4 {
            tabs = tabs.push(
                button(text("+").font(BOLD_FONT).size(10.0).color(c.ink))
                    .padding([3, 6])
                    .on_press(DesktopMsg::NoteAdd)
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(c.surface_tile)),
                        border: Border {
                            color: c.surface_divider,
                            width: 1.0,
                            radius: 7.0.into(),
                        },
                        ..Default::default()
                    }),
            );
        }

        let mut dots = row![].spacing(4).align_y(Alignment::Center);
        for tint in NoteTint::ALL {
            let (tcol, _) = tint.colors(c, is_dark);
            let chosen = tint == note.tint;
            dots = dots.push(
                button(Space::new().width(11.0).height(11.0))
                    .padding(0)
                    .on_press(DesktopMsg::NoteSetTint(tint))
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(tcol)),
                        border: Border {
                            color: if chosen { c.ring_white } else { c.line },
                            width: if chosen { 1.8 } else { 1.0 },
                            radius: 6.0.into(),
                        },
                        ..Default::default()
                    }),
            );
        }
        if self.data.notes.len() > 1 {
            dots = dots.push(
                button(text("\u{e5cd}").font(MS_FONT).size(13.0).color(c.coral))
                    .padding([1, 3])
                    .on_press(DesktopMsg::NoteDelete(active_idx))
                    .style(|_, _| button::Style::default()),
            );
        }

        let top_bar = row![tabs, Space::new().width(Length::Fill), dots]
            .spacing(6)
            .align_y(Alignment::Center);

        let editor = text_input("Tulis catatan singkat di sini...", &note.body)
            .id(NOTE_INPUT_ID)
            .on_input(DesktopMsg::NoteBodyChanged)
            .padding([8, 10])
            .size(11.5)
            .style(move |_, _| text_input::Style {
                background: Background::Color(body_bg),
                border: Border {
                    color: accent,
                    width: 1.3,
                    radius: 10.0.into(),
                },
                icon: accent,
                placeholder: c.ink_sub,
                value: c.ink,
                selection: Color { a: 0.35, ..accent },
            });

        let preview = container(
            text(if note.body.trim().is_empty() {
                "Ketik di kolom atas — otomatis tersimpan ke disk!"
            } else {
                note.body.as_str()
            })
            .font(MED_FONT)
            .size(12.0)
            .color(if note.body.trim().is_empty() {
                c.ink_sub
            } else {
                c.ink
            }),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([8, 10])
        .style(move |_| container::Style {
            background: Some(Background::Color(body_bg)),
            border: Border {
                color: Color { a: 0.45, ..accent },
                width: 1.2,
                radius: 11.0.into(),
            },
            ..Default::default()
        });

        desktop_card(column![top_bar, editor, preview].spacing(7).into(), c)
    }

    // -----------------------------------------------------------------------
    // 4. User Profile Card Widget
    // -----------------------------------------------------------------------
    fn view_profile<'a>(
        &'a self,
        c: SekaiPalette,
        palette: &'a ThemePalette,
        laptop: &'a LaptopStatus,
        extras: &'a DesktopExtras,
    ) -> Element<'a, DesktopMsg> {
        let (user, host) = user_host_cached();
        let initial = user
            .chars()
            .next()
            .unwrap_or('W')
            .to_ascii_uppercase()
            .to_string();
        let uptime = read_uptime_short();
        let bat_pct = laptop.power_supply.battery_capacity.clamp(0, 100);
        let theme_lbl = format!(
            "{} · {}",
            palette.theme_preset.to_ascii_uppercase(),
            palette.theme_mode.to_ascii_uppercase()
        );

        let avatar = container(
            text(initial).font(BOLD_FONT).size(22.0).color(c.ring_white),
        )
        .width(44.0)
        .height(44.0)
        .center_x(44.0)
        .center_y(44.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.chip_fill)),
            border: Border {
                color: c.ring_white,
                width: 2.0,
                radius: 22.0.into(),
            },
            ..Default::default()
        });

        let banner = sekai_plate(
            row![
                avatar,
                column![
                    text(user.as_str())
                        .font(BOLD_FONT)
                        .size(16.0)
                        .color(c.on_accent),
                    text(format!("@{host} · Niri Wayland"))
                        .font(MED_FONT)
                        .size(10.0)
                        .color(Color { a: 0.82, ..c.on_accent }),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
            ]
            .spacing(10)
            .padding([8, 12])
            .align_y(Alignment::Center)
            .into(),
            66.0,
            c.accent_mint,
            c.accent_cyan,
            13.0,
            c,
        );

        let stat_tile = |lbl: &'static str, val: String| {
            container(
                column![
                    text(lbl).font(BOLD_FONT).size(8.8).color(c.ink_sub),
                    text(val).font(BOLD_FONT).size(12.5).color(c.ink),
                ]
                .spacing(2),
            )
            .width(Length::Fill)
            .padding([7, 9])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color { a: 0.35, ..c.surface_divider },
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
        };

        let stats = row![
            stat_tile("UPTIME", uptime),
            stat_tile("CPU / RAM", format!("{}% · {}%", extras.cpu_pct, extras.ram_pct)),
            stat_tile("BATTERY", format!("{bat_pct}%")),
        ]
        .spacing(6);

        let footer = row![
            sekai_diamond(6.5, c.accent_mint, Color::TRANSPARENT),
            text(theme_lbl).font(BOLD_FONT).size(9.5).color(c.ink_sub),
            Space::new().width(Length::Fill),
            text(format!("{}°C", laptop.telemetry.cpu_temp))
                .font(BOLD_FONT)
                .size(10.0)
                .color(c.accent_cyan),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        desktop_card(column![banner, stats, footer].spacing(8).into(), c)
    }

    // -----------------------------------------------------------------------
    // 5. Desktop Synced Lyrics Scrapbook Widget
    // -----------------------------------------------------------------------
    fn view_lyrics<'a>(
        &'a self,
        c: SekaiPalette,
        extras: &'a DesktopExtras,
        lyrics: &'a LyricsSnapshot,
        album_art: Option<&'a image::Handle>,
        media_pos_ms: i64,
    ) -> Element<'a, DesktopMsg> {
        let art_el: Element<'a, DesktopMsg> = if let Some(h) = album_art {
            image(h.clone())
                .width(42.0)
                .height(42.0)
                .content_fit(ContentFit::Cover)
                .into()
        } else {
            container(
                text("\u{e405}")
                    .font(MS_FONT)
                    .size(20.0)
                    .color(c.accent_mint),
            )
            .width(42.0)
            .height(42.0)
            .center_x(42.0)
            .center_y(42.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.chip_fill)),
                ..Default::default()
            })
            .into()
        };

        let art_box = container(art_el)
            .width(42.0)
            .height(42.0)
            .clip(true)
            .style(move |_| container::Style {
                border: Border {
                    color: c.ring_white,
                    width: 1.6,
                    radius: 9.0.into(),
                },
                ..Default::default()
            });

        let title = if extras.media_title.trim().is_empty() {
            "Lyrics Standby"
        } else {
            extras.media_title.as_str()
        };
        let artist = if extras.media_artist.trim().is_empty() {
            "Putar lagu untuk lirik karaoke"
        } else {
            extras.media_artist.as_str()
        };

        let header = row![
            art_box,
            column![
                text(truncate_s(title, 26))
                    .font(BOLD_FONT)
                    .size(12.5)
                    .color(c.ink),
                text(truncate_s(artist, 30))
                    .font(MED_FONT)
                    .size(10.0)
                    .color(c.ink_sub),
            ]
            .spacing(1)
            .width(Length::Fill),
            button(
                text(if extras.media_playing {
                    "\u{e034}"
                } else {
                    "\u{e037}"
                })
                .font(MS_FONT)
                .size(18.0)
                .color(c.on_accent),
            )
            .padding([5, 7])
            .on_press(DesktopMsg::LyricsTogglePlay)
            .style(move |_, _| button::Style {
                background: Some(Background::Color(c.accent_mint)),
                border: Border {
                    color: c.line,
                    width: 1.3,
                    radius: 10.0.into(),
                },
                ..Default::default()
            }),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let lines_el: Element<'a, DesktopMsg> = if extras.media_title.trim().is_empty() {
            container(
                text("♪ LRCLIB + NetEase karaoke siap otomatis saat musik diputar")
                    .font(MED_FONT)
                    .size(11.0)
                    .color(c.ink_sub),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if lyrics.synced && !lyrics.lines.is_empty() {
            let cur = active_lyric_index(&lyrics.lines, media_pos_ms);
            let prev_l = cur
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| lyrics.lines.get(i))
                .map(|l| truncate_s(&l.text, 44))
                .unwrap_or_default();
            let act_l = cur
                .and_then(|i| lyrics.lines.get(i))
                .map(|l| truncate_s(&l.text, 40))
                .unwrap_or_else(|| "♪ · · · ♪".into());
            let next_l = cur
                .and_then(|i| lyrics.lines.get(i + 1))
                .map(|l| truncate_s(&l.text, 44))
                .unwrap_or_default();
            column![
                text(prev_l)
                    .font(MED_FONT)
                    .size(10.5)
                    .color(Color { a: 0.62, ..c.ink_sub }),
                container(
                    text(act_l).font(BOLD_FONT).size(13.5).color(c.on_accent),
                )
                .width(Length::Fill)
                .padding([5, 9])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.accent_mint)),
                    border: Border {
                        color: c.line,
                        width: 1.2,
                        radius: 9.0.into(),
                    },
                    ..Default::default()
                }),
                text(next_l)
                    .font(MED_FONT)
                    .size(10.8)
                    .color(c.ink_sub),
            ]
            .spacing(4)
            .width(Length::Fill)
            .into()
        } else {
            container(
                text(if lyrics.state == "loading" {
                    "Mencari lirik sinkron..."
                } else if lyrics.state == "instrumental" {
                    "♪ Instrumental ♪"
                } else {
                    "Lirik sinkron tidak tersedia"
                })
                .font(MED_FONT)
                .size(11.5)
                .color(c.ink_sub),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        };

        let nudge_bar = row![
            text(if lyrics.source.is_empty() {
                "LYRICS"
            } else {
                lyrics.source.as_str()
            })
            .font(BOLD_FONT)
            .size(9.0)
            .color(c.ink_sub),
            Space::new().width(Length::Fill),
            toolbar_chip("-0.25s", false, c, DesktopMsg::LyricsNudge(-250)),
            text(format!("{:+}ms", lyrics.offset_ms))
                .font(BOLD_FONT)
                .size(9.2)
                .color(c.ink_sub),
            toolbar_chip("+0.25s", false, c, DesktopMsg::LyricsNudge(250)),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        desktop_card(column![header, lines_el, nudge_bar].spacing(7).into(), c)
    }

    // -----------------------------------------------------------------------
    // 6. Desktop PipeWire 2048-pt FFT Audio Visualizer (Tide / Bars / Ring / Scope)
    // -----------------------------------------------------------------------
    fn view_visualizer<'a>(
        &'a self,
        c: SekaiPalette,
        extras: &'a DesktopExtras,
        spectrum_bars: &'a [f32; NUM_BARS],
        spectrum_peaks: &'a [f32; NUM_BARS],
    ) -> Element<'a, DesktopMsg> {
        let style_pill = button(
            row![
                sekai_diamond(6.0, c.accent_mint, Color::TRANSPARENT),
                text(format!("FFT · {}", self.data.viz_style.label().to_ascii_uppercase()))
                    .font(BOLD_FONT)
                    .size(9.5)
                    .color(c.ink),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([3, 9])
        .on_press(DesktopMsg::CycleVizStyle)
        .style(move |_, st| {
            let hov = matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if hov {
                    mix_col(c.surface, c.accent_cyan, 0.22)
                } else {
                    Color { a: 0.78, ..c.surface }
                })),
                border: Border {
                    color: c.surface_divider,
                    width: 1.1,
                    radius: 9.0.into(),
                },
                ..Default::default()
            }
        });

        let canvas = Canvas::new(DesktopVizCanvas {
            bars: *spectrum_bars,
            peaks: *spectrum_peaks,
            style: self.data.viz_style,
            playing: extras.media_playing,
            preview: self.edit_mode,
            phase: self.phase,
            c,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        container(stack![
            canvas,
            container(style_pill)
                .width(Length::Fill)
                .align_x(Alignment::End)
                .padding([6, 10]),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.42,
                ..c.surface
            })),
            border: Border {
                color: Color { a: 0.42, ..c.ring_white },
                width: 1.4,
                radius: 18.0.into(),
            },
            ..Default::default()
        })
        .into()
    }
}

fn desktop_card<'a>(inner: Element<'a, DesktopMsg>, c: SekaiPalette) -> Element<'a, DesktopMsg> {
    container(
        container(inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(11)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.90,
                    ..c.surface
                })),
                border: Border {
                    color: c.ring_white,
                    width: 1.6,
                    radius: 15.0.into(),
                },
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(2)
    .style(move |_| container::Style {
        background: Some(Background::Color(c.line)),
        border: Border {
            color: c.line,
            width: 1.2,
            radius: 17.0.into(),
        },
        shadow: Shadow {
            color: c.line_shadow,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 0.0,
        },
        ..Default::default()
    })
    .into()
}

fn mini_edit_btn<'a>(
    lbl: &'static str,
    c: SekaiPalette,
    msg: DesktopMsg,
) -> Element<'a, DesktopMsg> {
    button(text(lbl).font(BOLD_FONT).size(8.8).color(c.ring_white))
        .padding([1, 5])
        .on_press(msg)
        .style(move |_, _| button::Style {
            background: Some(Background::Color(c.chip_fill)),
            border: Border {
                radius: 5.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

fn toolbar_chip<'a>(
    label: &'a str,
    active: bool,
    c: SekaiPalette,
    msg: DesktopMsg,
) -> Element<'a, DesktopMsg> {
    button(
        text(label)
            .font(BOLD_FONT)
            .size(9.5)
            .color(if active { c.on_accent } else { c.ink })
            .wrapping(text::Wrapping::None),
    )
    .padding([4, 8])
    .on_press(msg)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if active {
                c.accent_mint
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.22)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if active { c.line } else { c.surface_divider },
                width: if active { 1.3 } else { 1.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn toolbar_chip_owned<'a>(
    label: String,
    active: bool,
    c: SekaiPalette,
    msg: DesktopMsg,
) -> Element<'a, DesktopMsg> {
    button(
        text(label)
            .font(BOLD_FONT)
            .size(9.5)
            .color(if active { c.on_accent } else { c.ink })
            .wrapping(text::Wrapping::None),
    )
    .padding([4, 8])
    .on_press(msg)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if active {
                c.accent_mint
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.22)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if active { c.line } else { c.surface_divider },
                width: if active { 1.3 } else { 1.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn truncate_s(s: &str, max_chars: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= max_chars {
        t.to_string()
    } else {
        let mut out: String = t.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

// ---------------------------------------------------------------------------
// Edit Mode 16px Alignment Grid Backdrop Canvas
// ---------------------------------------------------------------------------

struct EditGridCanvas {
    c: SekaiPalette,
    active_rect: Option<Rectangle>,
    dragging: bool,
}

impl canvas::Program<DesktopMsg> for EditGridCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(
            Point::ORIGIN,
            bounds.size(),
            Color::from_rgba(0.0, 0.0, 0.0, 0.22),
        );

        let step = GRID_SNAP * 2.0; // subtle 32px dot matrix representing 16px snap grid
        let dot_col = Color {
            a: 0.28,
            ..self.c.accent_mint
        };
        let mut y = 64.0;
        while y < bounds.height {
            let mut x = 16.0;
            while x < bounds.width {
                frame.fill_rectangle(Point::new(x - 1.0, y - 1.0), Size::new(2.0, 2.0), dot_col);
                x += step;
            }
            y += step;
        }

        if let Some(r) = self.active_rect
            && self.dragging
        {
            let guide_col = Color {
                a: 0.45,
                ..self.c.accent_mint
            };
            let stroke = Stroke::default().with_color(guide_col).with_width(1.0);
            frame.stroke(
                &Path::line(Point::new(r.x, 0.0), Point::new(r.x, bounds.height)),
                stroke,
            );
            frame.stroke(
                &Path::line(Point::new(0.0, r.y), Point::new(bounds.width, r.y)),
                stroke,
            );
        }

        vec![frame.into_geometry()]
    }
}

// ---------------------------------------------------------------------------
// 4-Mode PipeWire FFT Desktop Audio Visualizer Canvas
// ---------------------------------------------------------------------------

struct DesktopVizCanvas {
    bars: [f32; NUM_BARS],
    peaks: [f32; NUM_BARS],
    style: VizStyle,
    playing: bool,
    preview: bool,
    phase: f32,
    c: SekaiPalette,
}

impl DesktopVizCanvas {
    fn sample_levels(&self) -> ([f32; NUM_BARS], [f32; NUM_BARS]) {
        if self.playing {
            return (self.bars, self.peaks);
        }
        let mut out = [0.0_f32; NUM_BARS];
        let mut pk = [0.0_f32; NUM_BARS];
        for i in 0..NUM_BARS {
            let t = i as f32 / (NUM_BARS as f32);
            let env = (t * std::f32::consts::PI).sin().powf(0.75);
            let v = if self.preview {
                let w1 = (self.phase * 1.4 + t * 9.0).sin() * 0.5 + 0.5;
                let w2 = (self.phase * 2.3 - t * 15.0).cos() * 0.5 + 0.5;
                (0.14 + (w1 * 0.48 + w2 * 0.30) * env).clamp(0.04, 0.90)
            } else {
                let breathe = (self.phase * 0.5 + t * 5.0).sin() * 0.5 + 0.5;
                (0.04 + breathe * 0.08 * env).clamp(0.02, 0.14)
            };
            out[i] = v;
            pk[i] = (v + 0.06).min(0.96);
        }
        (out, pk)
    }
}

impl canvas::Program<DesktopMsg> for DesktopVizCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (bars, peaks) = self.sample_levels();
        let w = bounds.width;
        let h = bounds.height;
        let pad_x = 18.0;
        let pad_y = 18.0;
        let inner_w = (w - pad_x * 2.0).max(40.0);
        let inner_h = (h - pad_y * 2.0).max(40.0);

        match self.style {
            VizStyle::Tide => {
                let base_y = h - 12.0;
                let layers = [
                    (0.75_f32, 0.0_f32, Color { a: 0.28, ..self.c.lavender }, self.c.lavender),
                    (0.90_f32, 1.2_f32, Color { a: 0.40, ..self.c.accent_cyan }, self.c.accent_cyan),
                    (1.00_f32, 2.4_f32, Color { a: 0.52, ..self.c.accent_mint }, self.c.ring_white),
                ];
                for (scale, shift, fill_col, stroke_col) in layers {
                    let wave = Path::new(|b| {
                        b.move_to(Point::new(pad_x, base_y));
                        for (i, &lv) in bars.iter().enumerate() {
                            let frac = i as f32 / ((NUM_BARS - 1) as f32);
                            let x = pad_x + frac * inner_w;
                            let ripple = (self.phase * 1.1 + frac * 6.0 + shift).sin() * 4.0;
                            let y = (base_y - (lv * scale * inner_h * 0.92 + 8.0) + ripple)
                                .clamp(pad_y, base_y);
                            b.line_to(Point::new(x, y));
                        }
                        b.line_to(Point::new(pad_x + inner_w, base_y));
                        b.close();
                    });
                    frame.fill(&wave, fill_col);

                    let crest = Path::new(|b| {
                        for (i, &lv) in bars.iter().enumerate() {
                            let frac = i as f32 / ((NUM_BARS - 1) as f32);
                            let x = pad_x + frac * inner_w;
                            let ripple = (self.phase * 1.1 + frac * 6.0 + shift).sin() * 4.0;
                            let y = (base_y - (lv * scale * inner_h * 0.92 + 8.0) + ripple)
                                .clamp(pad_y, base_y);
                            if i == 0 {
                                b.move_to(Point::new(x, y));
                            } else {
                                b.line_to(Point::new(x, y));
                            }
                        }
                    });
                    frame.stroke(&crest, Stroke::default().with_color(stroke_col).with_width(2.0));
                }
            }
            VizStyle::Bars => {
                let count = 32usize;
                let gap = 6.0;
                let bw = ((inner_w - gap * ((count - 1) as f32)) / (count as f32)).max(4.0);
                let base_y = h - 16.0;
                for i in 0..count {
                    let src = (i * NUM_BARS) / count;
                    let lv = bars[src];
                    let pk = peaks[src];
                    let bh = (lv * inner_h * 0.92).max(5.0);
                    let x = pad_x + (i as f32) * (bw + gap);
                    let y = base_y - bh;
                    let col = mix_col(
                        self.c.accent_mint,
                        self.c.accent_cyan,
                        i as f32 / (count as f32),
                    );
                    let rect = Path::rounded_rectangle(
                        Point::new(x, y),
                        Size::new(bw, bh),
                        (bw * 0.35).min(6.0).into(),
                    );
                    frame.fill(&rect, col);
                    frame.stroke(
                        &rect,
                        Stroke::default().with_color(self.c.line).with_width(1.3),
                    );
                    let py = (base_y - pk * inner_h * 0.92 - 4.0).clamp(pad_y, base_y - 4.0);
                    frame.fill_rectangle(
                        Point::new(x, py),
                        Size::new(bw, 3.0),
                        self.c.ring_white,
                    );
                }
            }
            VizStyle::Ring => {
                let cx = w * 0.5;
                let cy = h * 0.52;
                let base_r = (inner_h * 0.29).clamp(24.0, 52.0);
                let max_ext = (inner_h * 0.24).clamp(18.0, 48.0);
                let avg: f32 = bars.iter().take(10).sum::<f32>() / 10.0;

                // Inner glowing circle
                let core = Path::circle(Point::new(cx, cy), base_r + avg * 8.0);
                frame.fill(
                    &core,
                    Color {
                        a: 0.24,
                        ..self.c.accent_mint
                    },
                );
                frame.stroke(
                    &core,
                    Stroke::default()
                        .with_color(self.c.ring_white)
                        .with_width(2.0),
                );

                // Radial spectrum spokes
                for (i, &lv) in bars.iter().enumerate() {
                    let ang = (i as f32 / NUM_BARS as f32) * TAU + self.phase * 0.25;
                    let r0 = base_r + 4.0;
                    let r1 = r0 + 5.0 + lv * max_ext;
                    let p0 = Point::new(cx + ang.cos() * r0, cy + ang.sin() * r0);
                    let p1 = Point::new(cx + ang.cos() * r1, cy + ang.sin() * r1);
                    let col = mix_col(
                        self.c.accent_mint,
                        self.c.pink,
                        i as f32 / NUM_BARS as f32,
                    );
                    frame.stroke(
                        &Path::line(p0, p1),
                        Stroke::default().with_color(col).with_width(3.4),
                    );
                }

                // Center rotating rhythm diamond
                let dr = 10.0 + avg * 9.0;
                let diamond = Path::new(|b| {
                    b.move_to(Point::new(cx, cy - dr));
                    b.line_to(Point::new(cx + dr, cy));
                    b.line_to(Point::new(cx, cy + dr));
                    b.line_to(Point::new(cx - dr, cy));
                    b.close();
                });
                frame.fill(&diamond, self.c.accent_mint);
                frame.stroke(
                    &diamond,
                    Stroke::default().with_color(self.c.line).with_width(1.6),
                );
            }
            VizStyle::Scope => {
                let mid_y = h * 0.54;
                // Subtle oscilloscope grid lines
                for g in [-1.0_f32, 0.0, 1.0] {
                    let gy = mid_y + g * (inner_h * 0.32);
                    frame.stroke(
                        &Path::line(Point::new(pad_x, gy), Point::new(pad_x + inner_w, gy)),
                        Stroke::default()
                            .with_color(Color {
                                a: 0.20,
                                ..self.c.surface_divider
                            })
                            .with_width(1.0),
                    );
                }

                let trace_a = Path::new(|b| {
                    for (i, &lv) in bars.iter().enumerate() {
                        let frac = i as f32 / ((NUM_BARS - 1) as f32);
                        let x = pad_x + frac * inner_w;
                        let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
                        let osc = (self.phase * 2.5 + frac * 14.0).sin() * 0.55 + 0.45 * sign;
                        let y = mid_y - lv * inner_h * 0.45 * osc;
                        if i == 0 {
                            b.move_to(Point::new(x, y));
                        } else {
                            b.line_to(Point::new(x, y));
                        }
                    }
                });
                let trace_b = Path::new(|b| {
                    for (i, &lv) in bars.iter().enumerate() {
                        let frac = i as f32 / ((NUM_BARS - 1) as f32);
                        let x = pad_x + frac * inner_w;
                        let osc = (self.phase * 1.9 - frac * 11.0).cos();
                        let y = mid_y + lv * inner_h * 0.36 * osc;
                        if i == 0 {
                            b.move_to(Point::new(x, y));
                        } else {
                            b.line_to(Point::new(x, y));
                        }
                    }
                });
                frame.stroke(
                    &trace_b,
                    Stroke::default()
                        .with_color(Color {
                            a: 0.65,
                            ..self.c.accent_cyan
                        })
                        .with_width(2.2),
                );
                frame.stroke(
                    &trace_a,
                    Stroke::default()
                        .with_color(Color {
                            a: 0.30,
                            ..self.c.accent_mint
                        })
                        .with_width(6.0),
                );
                frame.stroke(
                    &trace_a,
                    Stroke::default()
                        .with_color(self.c.ring_white)
                        .with_width(2.4),
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_clamps_presets_and_undo_work_cleanly() {
        let mut st = DesktopWidgetsState {
            data: DesktopWidgetsData::default(),
            edit_mode: true,
            selected: None,
            todo_draft: String::new(),
            status_hint: None,
            phase: 0.0,
            undo_stack: Vec::new(),
            dragging: None,
        };
        assert_eq!(snap_grid(23.0), 16.0);
        assert_eq!(snap_grid(25.0), 32.0);
        assert!(st.is_enabled(WidgetKind::Todo));

        // Preset switch pushes to undo stack
        assert!(st.handle_msg(DesktopMsg::ApplyPreset(LayoutPreset::Minimal)));
        assert!(!st.is_enabled(WidgetKind::Todo));
        assert_eq!(st.undo_count(), 1);

        // Undo restores SekaiStudio layout
        assert!(st.handle_msg(DesktopMsg::Undo));
        assert!(st.is_enabled(WidgetKind::Todo));
        assert_eq!(st.undo_count(), 0);
    }

    #[test]
    fn todo_and_sticky_note_crud_mutates_data() {
        let mut st = DesktopWidgetsState {
            data: DesktopWidgetsData::default(),
            edit_mode: false,
            selected: None,
            todo_draft: "Test task Wave C".into(),
            status_hint: None,
            phase: 0.0,
            undo_stack: Vec::new(),
            dragging: None,
        };
        let orig_todos = st.data.todos.len();
        assert!(st.handle_msg(DesktopMsg::TodoAdd));
        assert_eq!(st.data.todos.len(), orig_todos + 1);
        let new_id = st.data.todos[0].id;
        assert!(st.handle_msg(DesktopMsg::TodoToggle(new_id)));
        assert!(st.data.todos[0].done);
        assert!(st.handle_msg(DesktopMsg::TodoDelete(new_id)));
        assert_eq!(st.data.todos.len(), orig_todos);

        let orig_notes = st.data.notes.len();
        assert!(st.handle_msg(DesktopMsg::NoteAdd));
        assert_eq!(st.data.notes.len(), orig_notes + 1);
        assert!(st.handle_msg(DesktopMsg::NoteSetTint(NoteTint::Peach)));
        assert_eq!(st.data.notes[st.data.active_note].tint, NoteTint::Peach);
    }
}
