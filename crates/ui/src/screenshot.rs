//! Native SekaiPop-styled Frozen-Screen Region Picker + Slide-in Screenshot Preview Card.
//!
//! Workflow (zero-race frozen capture):
//! 1. `capture_focused_monitor()` grabs the focused Niri output via `grim` BEFORE the overlay maps.
//! 2. `ScreenshotState` renders the frozen picture full-screen under a 48% dim mask with an un-dimmed
//!    selection cutout, corner knobs, live pixel size tag, and a smart floating SekaiPop toolbar:
//!    Copy (`C`), Save (`S`), Annotate (`A` / right-drag -> `swappy`), Copy Text/OCR (`T` -> `tesseract`),
//!    Record (`R` -> `wf-recorder`), Record+Audio (`M` / `Shift+R`), Fullscreen (`F`).
//! 3. After `Copy` or `Save`, `ShotPreviewState` slides in a tactile SekaiPop dark-enamel preview card
//!    at the bottom-right corner with click-to-annotate, Copy, Save, and Close buttons.

use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_pill_btn, v_grad,
};
use iced::mouse;
use iced::widget::canvas::{self, Action, Canvas, Frame, Path, Stroke};
use iced::widget::{
    Space, column, container, float, image as iced_image, mouse_area, row, stack, text,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Event, Length, Point, Rectangle,
    Shadow, Size, Vector,
};
use image::RgbaImage;
use std::io::Write;
use std::path::{Path as FsPath, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wibu_proto::{Request, ThemePalette};

pub const SHOT_PREVIEW_SZ: (u32, u32) = (338, 272);
const PREVIEW_CARD_W: f32 = 304.0;
const PREVIEW_SLIDE_X: f32 = 340.0;
const PREVIEW_ENTER_SECS: f32 = 0.34;
const PREVIEW_EXIT_SECS: f32 = 0.24;
const PREVIEW_STAY: Duration = Duration::from_millis(6500);
const MIN_SEL: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotAction {
    Copy,
    Save,
    Annotate,
    Ocr,
    Qr,
    VisualSearch,
    Record,
    RecordAudio,
}

impl ShotAction {
    pub const ALL: [ShotAction; 8] = [
        ShotAction::Copy,
        ShotAction::Save,
        ShotAction::Annotate,
        ShotAction::Ocr,
        ShotAction::Qr,
        ShotAction::VisualSearch,
        ShotAction::Record,
        ShotAction::RecordAudio,
    ];

    pub fn from_mode_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "save" => Self::Save,
            "annotate" | "swappy" => Self::Annotate,
            "ocr" | "text" => Self::Ocr,
            "qr" | "qrcode" | "barcode" => Self::Qr,
            "lens" | "visual" | "search" | "visual-search" => Self::VisualSearch,
            "record" | "rec" => Self::Record,
            "record-audio" | "recordaudio" | "recordsound" | "audio" => Self::RecordAudio,
            _ => Self::Copy,
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Copy => "\u{e14d}",         // content_copy
            Self::Save => "\u{e161}",         // save
            Self::Annotate => "\u{e746}",     // draw
            Self::Ocr => "\u{e5fa}",          // document_scanner
            Self::Qr => "\u{ef6b}",           // qr_code_scanner
            Self::VisualSearch => "\u{e43f}", // image_search
            Self::Record => "\u{e04b}",       // videocam
            Self::RecordAudio => "\u{e029}",  // mic
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Copy => "Copy",
            Self::Save => "Save",
            Self::Annotate => "Annotate",
            Self::Ocr => "OCR",
            Self::Qr => "QR",
            Self::VisualSearch => "Lens",
            Self::Record => "Record",
            Self::RecordAudio => "Rec+Audio",
        }
    }

    pub const fn key_hint(self) -> &'static str {
        match self {
            Self::Copy => "C",
            Self::Save => "S",
            Self::Annotate => "A",
            Self::Ocr => "T",
            Self::Qr => "Q",
            Self::VisualSearch => "V",
            Self::Record => "R",
            Self::RecordAudio => "M",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragKind {
    New,
    Move,
    TL,
    TR,
    BL,
    BR,
    L,
    R,
    T,
    B,
}

#[derive(Clone)]
pub struct FrozenCapture {
    pub output_name: String,
    pub logical_x: i32,
    pub logical_y: i32,
    pub logical_w: u32,
    pub logical_h: u32,
    pub rgba: Arc<RgbaImage>,
    pub handle: iced_image::Handle,
}

impl std::fmt::Debug for FrozenCapture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrozenCapture")
            .field("output", &self.output_name)
            .field("logical", &(self.logical_w, self.logical_h))
            .finish()
    }
}

impl FrozenCapture {
    pub fn pixels_per_point(&self) -> f32 {
        if self.logical_w > 0 {
            self.rgba.width() as f32 / self.logical_w as f32
        } else {
            1.0
        }
    }
}

#[derive(Debug, Clone)]
pub enum ShotMsg {
    PressLeft(Point),
    PressRight(Point),
    Move(Point),
    ReleaseLeft,
    ReleaseRight,
    SelectFullscreen,
    RunAction(ShotAction),
    Cancel,
}

#[derive(Debug, Clone)]
pub enum PreviewMsg {
    Hover(bool),
    Annotate,
    Copy,
    Save,
    Close,
}

#[derive(Clone)]
pub struct ShotExecResult {
    pub show_preview: bool,
    pub saved: bool,
    pub preview_path: Option<PathBuf>,
    pub preview_handle: Option<iced_image::Handle>,
    pub width: u32,
    pub height: u32,
}

impl std::fmt::Debug for ShotExecResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShotExecResult")
            .field("show_preview", &self.show_preview)
            .field("saved", &self.saved)
            .field("size", &(self.width, self.height))
            .finish()
    }
}

/// Captures the currently focused Niri monitor into RAM using `grim` BEFORE the overlay appears.
pub fn capture_focused_monitor() -> Option<FrozenCapture> {
    let (output_name, logical_x, logical_y, logical_w, logical_h) = query_focused_output();

    let mut cmd = Command::new("grim");
    if !output_name.is_empty() {
        cmd.args(["-o", &output_name]);
    }
    cmd.args(["-t", "png", "-"]);
    let out = cmd.output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }

    let dyn_img = image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Png).ok()?;
    let rgba = dyn_img.to_rgba8();
    let (pw, ph) = rgba.dimensions();
    let lw = if logical_w > 0 { logical_w } else { pw };
    let lh = if logical_h > 0 { logical_h } else { ph };
    let handle = iced_image::Handle::from_rgba(pw, ph, rgba.as_raw().clone());
    Some(FrozenCapture {
        output_name,
        logical_x,
        logical_y,
        logical_w: lw,
        logical_h: lh,
        rgba: Arc::new(rgba),
        handle,
    })
}

fn query_focused_output() -> (String, i32, i32, u32, u32) {
    let Ok(out) = Command::new("niri").args(["msg", "-j", "focused-output"]).output() else {
        return (String::new(), 0, 0, 1920, 1080);
    };
    if !out.status.success() {
        return (String::new(), 0, 0, 1920, 1080);
    }
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return (String::new(), 0, 0, 1920, 1080);
    };
    let name = v
        .get("name")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .to_string();
    let logical = v.get("logical");
    let lx = logical.and_then(|l| l.get("x")).and_then(|n| n.as_i64()).unwrap_or(0) as i32;
    let ly = logical.and_then(|l| l.get("y")).and_then(|n| n.as_i64()).unwrap_or(0) as i32;
    let lw = logical.and_then(|l| l.get("width")).and_then(|n| n.as_u64()).unwrap_or(1920) as u32;
    let lh = logical.and_then(|l| l.get("height")).and_then(|n| n.as_u64()).unwrap_or(1080) as u32;
    (name, lx, ly, lw, lh)
}

pub struct ScreenshotState {
    pub capture: Option<FrozenCapture>,
    pub has_sel: bool,
    pub sel_x: f32,
    pub sel_y: f32,
    pub sel_w: f32,
    pub sel_h: f32,
    pub dragging: bool,
    pub right_drag: bool,
    pub moved: bool,
    pub drag_kind: DragKind,
    anchor: Point,
    press_pt: Point,
    grab_dx: f32,
    grab_dy: f32,
    pub lit_action: ShotAction,
}

impl Default for ScreenshotState {
    fn default() -> Self {
        Self::new()
    }
}

impl ScreenshotState {
    pub fn new() -> Self {
        Self {
            capture: None,
            has_sel: false,
            sel_x: 0.0,
            sel_y: 0.0,
            sel_w: 0.0,
            sel_h: 0.0,
            dragging: false,
            right_drag: false,
            moved: false,
            drag_kind: DragKind::New,
            anchor: Point::ORIGIN,
            press_pt: Point::ORIGIN,
            grab_dx: 0.0,
            grab_dy: 0.0,
            lit_action: ShotAction::Copy,
        }
    }

    pub fn open_with(&mut self, cap: FrozenCapture, default_action: ShotAction) {
        self.capture = Some(cap);
        self.has_sel = false;
        self.sel_x = 0.0;
        self.sel_y = 0.0;
        self.sel_w = 0.0;
        self.sel_h = 0.0;
        self.dragging = false;
        self.right_drag = false;
        self.moved = false;
        self.drag_kind = DragKind::New;
        self.lit_action = default_action;
    }

    pub fn clear(&mut self) {
        self.capture = None;
        self.has_sel = false;
        self.dragging = false;
        self.right_drag = false;
    }

    pub fn surface_size(&self) -> (u32, u32) {
        self.capture
            .as_ref()
            .map(|c| (c.logical_w.max(640), c.logical_h.max(360)))
            .unwrap_or((1920, 1080))
    }

    fn bounds_wh(&self) -> (f32, f32) {
        let (w, h) = self.surface_size();
        (w as f32, h as f32)
    }

    pub fn set_sel(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let (bw, bh) = self.bounds_wh();
        let nx = x.clamp(0.0, (bw - MIN_SEL).max(0.0));
        let ny = y.clamp(0.0, (bh - MIN_SEL).max(0.0));
        self.sel_x = nx;
        self.sel_y = ny;
        self.sel_w = w.clamp(MIN_SEL, (bw - nx).max(MIN_SEL));
        self.sel_h = h.clamp(MIN_SEL, (bh - ny).max(MIN_SEL));
        self.has_sel = true;
    }

    pub fn select_fullscreen(&mut self) {
        let (bw, bh) = self.bounds_wh();
        self.set_sel(0.0, 0.0, bw, bh);
        self.dragging = false;
        self.right_drag = false;
    }

    pub fn hit_kind(&self, p: Point) -> DragKind {
        if !self.has_sel {
            return DragKind::New;
        }
        let x0 = self.sel_x;
        let y0 = self.sel_y;
        let x1 = self.sel_x + self.sel_w;
        let y1 = self.sel_y + self.sel_h;
        let mc = 16.0;
        if (p.x - x0).abs() <= mc && (p.y - y0).abs() <= mc {
            return DragKind::TL;
        }
        if (p.x - x1).abs() <= mc && (p.y - y0).abs() <= mc {
            return DragKind::TR;
        }
        if (p.x - x0).abs() <= mc && (p.y - y1).abs() <= mc {
            return DragKind::BL;
        }
        if (p.x - x1).abs() <= mc && (p.y - y1).abs() <= mc {
            return DragKind::BR;
        }
        let m = 9.0;
        let in_x = p.x >= x0 - m && p.x <= x1 + m;
        let in_y = p.y >= y0 - m && p.y <= y1 + m;
        if (p.x - x0).abs() <= m && in_y {
            return DragKind::L;
        }
        if (p.x - x1).abs() <= m && in_y {
            return DragKind::R;
        }
        if (p.y - y0).abs() <= m && in_x {
            return DragKind::T;
        }
        if (p.y - y1).abs() <= m && in_x {
            return DragKind::B;
        }
        if p.x > x0 && p.x < x1 && p.y > y0 && p.y < y1 {
            return DragKind::Move;
        }
        DragKind::New
    }

    pub fn on_press_left(&mut self, p: Point) {
        self.right_drag = false;
        self.press_pt = p;
        self.moved = false;
        self.drag_kind = self.hit_kind(p);
        self.dragging = true;
        match self.drag_kind {
            DragKind::New => {
                self.has_sel = false;
                self.anchor = p;
            }
            DragKind::Move => {
                self.grab_dx = p.x - self.sel_x;
                self.grab_dy = p.y - self.sel_y;
            }
            _ => {}
        }
    }

    pub fn on_press_right(&mut self, p: Point) {
        if self.dragging {
            return;
        }
        self.right_drag = true;
        self.press_pt = p;
        self.moved = false;
        self.drag_kind = DragKind::New;
        self.dragging = true;
        self.has_sel = false;
        self.anchor = p;
    }

    pub fn on_move(&mut self, p: Point) {
        if !self.dragging {
            return;
        }
        if (p.x - self.press_pt.x).abs() > 3.0 || (p.y - self.press_pt.y).abs() > 3.0 {
            self.moved = true;
        }
        let (bw, bh) = self.bounds_wh();
        match self.drag_kind {
            DragKind::New => {
                let x = self.anchor.x.min(p.x);
                let y = self.anchor.y.min(p.y);
                let w = (p.x - self.anchor.x).abs();
                let h = (p.y - self.anchor.y).abs();
                if w >= MIN_SEL || h >= MIN_SEL {
                    self.set_sel(x, y, w.max(MIN_SEL), h.max(MIN_SEL));
                }
            }
            DragKind::Move => {
                let nx = (p.x - self.grab_dx).clamp(0.0, (bw - self.sel_w).max(0.0));
                let ny = (p.y - self.grab_dy).clamp(0.0, (bh - self.sel_h).max(0.0));
                self.sel_x = nx;
                self.sel_y = ny;
            }
            k => {
                let mut l = self.sel_x;
                let mut t = self.sel_y;
                let mut r = self.sel_x + self.sel_w;
                let mut b = self.sel_y + self.sel_h;
                match k {
                    DragKind::TL => {
                        l = p.x.min(r - MIN_SEL);
                        t = p.y.min(b - MIN_SEL);
                    }
                    DragKind::TR => {
                        r = p.x.max(l + MIN_SEL);
                        t = p.y.min(b - MIN_SEL);
                    }
                    DragKind::BL => {
                        l = p.x.min(r - MIN_SEL);
                        b = p.y.max(t + MIN_SEL);
                    }
                    DragKind::BR => {
                        r = p.x.max(l + MIN_SEL);
                        b = p.y.max(t + MIN_SEL);
                    }
                    DragKind::L => l = p.x.min(r - MIN_SEL),
                    DragKind::R => r = p.x.max(l + MIN_SEL),
                    DragKind::T => t = p.y.min(b - MIN_SEL),
                    DragKind::B => b = p.y.max(t + MIN_SEL),
                    _ => {}
                }
                self.set_sel(l, t, r - l, b - t);
            }
        }
    }

    pub fn on_release_left(&mut self) {
        self.dragging = false;
        if self.drag_kind == DragKind::New && !self.moved {
            self.has_sel = false;
        }
    }

    /// Returns `Some(ShotAction::Annotate)` on right-drag, or `None` on plain right-click (cancel).
    pub fn on_release_right(&mut self) -> Option<ShotAction> {
        if !self.right_drag {
            return None;
        }
        self.right_drag = false;
        self.dragging = false;
        if self.moved && self.has_sel {
            Some(ShotAction::Annotate)
        } else {
            None
        }
    }

    /// Crops the selected rectangle from the frozen capture in pure Rust.
    pub fn selection_crop_args(&self) -> Option<(FrozenCapture, u32, u32, u32, u32, String)> {
        if !self.has_sel {
            return None;
        }
        let cap = self.capture.clone()?;
        let ppp = cap.pixels_per_point();
        let iw = cap.rgba.width();
        let ih = cap.rgba.height();
        let px = ((self.sel_x * ppp).round() as i64).clamp(0, (iw as i64 - 1).max(0)) as u32;
        let py = ((self.sel_y * ppp).round() as i64).clamp(0, (ih as i64 - 1).max(0)) as u32;
        let pw = ((self.sel_w * ppp).round() as i64).clamp(1, (iw.saturating_sub(px)) as i64) as u32;
        let ph = ((self.sel_h * ppp).round() as i64).clamp(1, (ih.saturating_sub(py)) as i64) as u32;
        let gx = cap.logical_x + self.sel_x.round() as i32;
        let gy = cap.logical_y + self.sel_y.round() as i32;
        let gw = (self.sel_w.round() as u32).max(2);
        let gh = (self.sel_h.round() as u32).max(2);
        let slurp_geom = format!("{gx},{gy} {gw}x{gh}");
        Some((cap, px, py, pw, ph, slurp_geom))
    }

    pub fn view<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, ShotMsg> {
        let c = SekaiPalette::from_theme(palette);
        let (bw, bh) = self.bounds_wh();

        let bg_layer: Element<'a, ShotMsg> = if let Some(cap) = &self.capture {
            iced_image(cap.handle.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill)
                .into()
        } else {
            Space::new().width(Length::Fill).height(Length::Fill).into()
        };

        let ppp = self.capture.as_ref().map(|c| c.pixels_per_point()).unwrap_or(1.0);
        let overlay_canvas: Element<'a, ShotMsg> = Canvas::new(ShotOverlayCanvas {
            has_sel: self.has_sel,
            sel_x: self.sel_x,
            sel_y: self.sel_y,
            sel_w: self.sel_w,
            sel_h: self.sel_h,
            dragging: self.dragging,
            right_drag: self.right_drag,
            drag_kind: self.drag_kind,
            ppp,
            c,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        // Top floating hint / quick Fullscreen pill when nothing is picked yet
        let top_hint: Element<'a, ShotMsg> = if !self.has_sel && !self.dragging {
            let hint_pill = sekai_chip_pill(
                row![
                    sekai_diamond(7.5, c.accent_mint, c.ring_white),
                    text("Drag area · Right-drag Annotate · F Fullscreen · Esc cancel")
                        .size(12.0)
                        .font(BOLD_FONT)
                        .color(c.ink),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
                Background::Color(c.surface),
                16.0,
                [6, 14],
                c,
            );
            let fs_btn = container(sekai_pill_btn(
                row![
                    text("\u{e5d0}")
                        .font(MS_FONT)
                        .size(16.0)
                        .color(c.on_accent),
                    text("Fullscreen (F)")
                        .size(11.5)
                        .font(BOLD_FONT)
                        .color(c.on_accent),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
                .into(),
                v_grad(c.accent_mint, c.accent_cyan),
                14.0,
                [5, 12],
                c,
                ShotMsg::SelectFullscreen,
            ))
            .width(Length::Shrink);

            let cancel_btn = container(sekai_pill_btn(
                text("\u{e5cd}")
                    .font(MS_FONT)
                    .size(16.0)
                    .color(c.coral)
                    .into(),
                Background::Color(c.chip_fill),
                14.0,
                [5, 9],
                c,
                ShotMsg::Cancel,
            ))
            .width(Length::Shrink);

            container(
                row![hint_pill, fs_btn, cancel_btn]
                    .spacing(8)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .padding(iced::Padding {
                top: 68.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .into()
        } else {
            Space::new().width(0.0).height(0.0).into()
        };

        // Smart floating SekaiPop toolbar when a region is selected and not actively dragging
        if self.has_sel && !self.dragging {
            let mut bar = row![].spacing(6).align_y(Alignment::Center);
            for act in ShotAction::ALL {
                let lit = act == self.lit_action;
                let bg = if lit {
                    v_grad(c.accent_mint, c.accent_cyan)
                } else {
                    Background::Color(c.surface)
                };
                let fg = if lit { c.on_accent } else { c.ink };
                let key_bg = if lit {
                    Color { a: 0.22, ..c.line }
                } else {
                    c.surface_hover
                };
                let key_cap = container(
                    text(act.key_hint())
                        .size(9.5)
                        .font(BOLD_FONT)
                        .color(if lit { c.on_accent } else { c.accent_mint }),
                )
                .padding([1, 5])
                .style(move |_| container::Style {
                    background: Some(Background::Color(key_bg)),
                    border: Border {
                        radius: 5.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });
                let btn = container(sekai_pill_btn(
                    row![
                        text(act.icon()).font(MS_FONT).size(17.0).color(fg),
                        text(act.label()).size(11.5).font(BOLD_FONT).color(fg),
                        key_cap,
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .into(),
                    bg,
                    13.0,
                    [6, 10],
                    c,
                    ShotMsg::RunAction(act),
                ))
                .width(Length::Shrink);
                bar = bar.push(btn);
            }
            // Fullscreen & Cancel buttons
            bar = bar.push(
                container(sekai_pill_btn(
                    text("\u{e5d0}")
                        .font(MS_FONT)
                        .size(17.0)
                        .color(c.ring_white)
                        .into(),
                    Background::Color(c.chip_fill),
                    13.0,
                    [6, 9],
                    c,
                    ShotMsg::SelectFullscreen,
                ))
                .width(Length::Shrink),
            );
            bar = bar.push(
                container(sekai_pill_btn(
                    text("\u{e5cd}")
                        .font(MS_FONT)
                        .size(17.0)
                        .color(c.coral)
                        .into(),
                    Background::Color(c.chip_fill),
                    13.0,
                    [6, 9],
                    c,
                    ShotMsg::Cancel,
                ))
                .width(Length::Shrink),
            );

            // Smart toolbar placement: below selection -> inside bottom edge -> above selection
            // Generous width estimate: every action pill plus Fullscreen, Cancel, and gaps.
            let approx_w = (ShotAction::ALL.len() as f32 * 84.0 + 180.0).min(bw - 24.0);
            let bar_h = 44.0_f32;
            let sel_bot = self.sel_y + self.sel_h;
            let bar_x = (self.sel_x + self.sel_w * 0.5 - approx_w * 0.5)
                .clamp(12.0, (bw - approx_w - 12.0).max(12.0));
            let bar_y = if sel_bot + 14.0 + bar_h <= bh - 12.0 {
                sel_bot + 14.0
            } else if self.sel_h >= bar_h + 44.0 {
                (sel_bot - bar_h - 14.0).clamp(self.sel_y + 10.0, bh - bar_h - 16.0)
            } else {
                (self.sel_y - bar_h - 14.0).max(12.0)
            };

            let bar_tray = container(
                container(bar)
                    .padding([6, 8])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color { a: 0.94, ..c.surface })),
                        border: Border {
                            color: c.ring_white,
                            width: 1.8,
                            radius: 17.0.into(),
                        },
                        ..Default::default()
                    }),
            )
            .padding(2.0)
            .width(Length::Shrink)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.2,
                    radius: 19.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

            let floating_bar =
                float(bar_tray).translate(move |_, _| Vector::new(bar_x, bar_y));

            stack![bg_layer, overlay_canvas, floating_bar]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            stack![bg_layer, overlay_canvas, top_hint]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
    }
}

struct ShotOverlayCanvas {
    has_sel: bool,
    sel_x: f32,
    sel_y: f32,
    sel_w: f32,
    sel_h: f32,
    dragging: bool,
    right_drag: bool,
    drag_kind: DragKind,
    ppp: f32,
    c: SekaiPalette,
}

impl ShotOverlayCanvas {
    fn hit_kind_local(&self, p: Point) -> DragKind {
        if !self.has_sel {
            return DragKind::New;
        }
        let x0 = self.sel_x;
        let y0 = self.sel_y;
        let x1 = self.sel_x + self.sel_w;
        let y1 = self.sel_y + self.sel_h;
        let mc = 16.0;
        if (p.x - x0).abs() <= mc && (p.y - y0).abs() <= mc {
            return DragKind::TL;
        }
        if (p.x - x1).abs() <= mc && (p.y - y0).abs() <= mc {
            return DragKind::TR;
        }
        if (p.x - x0).abs() <= mc && (p.y - y1).abs() <= mc {
            return DragKind::BL;
        }
        if (p.x - x1).abs() <= mc && (p.y - y1).abs() <= mc {
            return DragKind::BR;
        }
        let m = 9.0;
        let in_x = p.x >= x0 - m && p.x <= x1 + m;
        let in_y = p.y >= y0 - m && p.y <= y1 + m;
        if (p.x - x0).abs() <= m && in_y {
            return DragKind::L;
        }
        if (p.x - x1).abs() <= m && in_y {
            return DragKind::R;
        }
        if (p.y - y0).abs() <= m && in_x {
            return DragKind::T;
        }
        if (p.y - y1).abs() <= m && in_x {
            return DragKind::B;
        }
        if p.x > x0 && p.x < x1 && p.y > y0 && p.y < y1 {
            return DragKind::Move;
        }
        DragKind::New
    }
}

impl canvas::Program<ShotMsg> for ShotOverlayCanvas {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<ShotMsg>> {
        let Event::Mouse(me) = event else {
            return None;
        };
        match me {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let p = cursor.position_in(bounds)?;
                Some(Action::publish(ShotMsg::PressLeft(p)).and_capture())
            }
            mouse::Event::ButtonPressed(mouse::Button::Right) => {
                let p = cursor.position_in(bounds)?;
                Some(Action::publish(ShotMsg::PressRight(p)).and_capture())
            }
            mouse::Event::CursorMoved { .. } => {
                if self.dragging {
                    let p = cursor.position_in(bounds)?;
                    Some(Action::publish(ShotMsg::Move(p)).and_capture())
                } else {
                    None
                }
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                if self.dragging {
                    Some(Action::publish(ShotMsg::ReleaseLeft).and_capture())
                } else {
                    None
                }
            }
            mouse::Event::ButtonReleased(mouse::Button::Right) => {
                if self.dragging || self.right_drag {
                    Some(Action::publish(ShotMsg::ReleaseRight).and_capture())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.dragging {
            return if self.drag_kind == DragKind::Move {
                mouse::Interaction::Grabbing
            } else {
                mouse::Interaction::Crosshair
            };
        }
        let Some(p) = cursor.position_in(bounds) else {
            return mouse::Interaction::Crosshair;
        };
        match self.hit_kind_local(p) {
            DragKind::TL | DragKind::BR => mouse::Interaction::ResizingDiagonallyDown,
            DragKind::TR | DragKind::BL => mouse::Interaction::ResizingDiagonallyUp,
            DragKind::L | DragKind::R => mouse::Interaction::ResizingHorizontally,
            DragKind::T | DragKind::B => mouse::Interaction::ResizingVertically,
            DragKind::Move => mouse::Interaction::Grab,
            DragKind::New => mouse::Interaction::Crosshair,
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let dim = Color::from_rgba(0.0, 0.0, 0.0, 0.48);

        if !self.has_sel {
            frame.fill_rectangle(Point::ORIGIN, Size::new(w, h), dim);
            return vec![frame.into_geometry()];
        }

        let sx = self.sel_x;
        let sy = self.sel_y;
        let sw = self.sel_w;
        let sh = self.sel_h;

        // 4 dimming rectangles around the crystal-clear un-dimmed selection cutout
        if sy > 0.0 {
            frame.fill_rectangle(Point::ORIGIN, Size::new(w, sy), dim);
        }
        let bot_y = sy + sh;
        if bot_y < h {
            frame.fill_rectangle(Point::new(0.0, bot_y), Size::new(w, h - bot_y), dim);
        }
        if sx > 0.0 {
            frame.fill_rectangle(Point::new(0.0, sy), Size::new(sx, sh), dim);
        }
        let right_x = sx + sw;
        if right_x < w {
            frame.fill_rectangle(Point::new(right_x, sy), Size::new(w - right_x, sh), dim);
        }

        // Subtle outer dark shadow stroke + vibrant SekaiPop mint (or pink for right-drag annotate) frame
        let frame_col = if self.right_drag {
            self.c.pink
        } else {
            self.c.accent_mint
        };
        let sel_rect = Path::rectangle(Point::new(sx, sy), Size::new(sw, sh));
        frame.stroke(
            &sel_rect,
            Stroke::default().with_color(self.c.line).with_width(5.0),
        );
        frame.stroke(
            &sel_rect,
            Stroke::default().with_color(frame_col).with_width(2.8),
        );

        // 4 SekaiPop corner knobs (dark fill + crisp white border)
        let knob = 11.0_f32;
        for (kx, ky) in [(sx, sy), (sx + sw, sy), (sx, sy + sh), (sx + sw, sy + sh)] {
            let kr = Path::rounded_rectangle(
                Point::new(kx - knob * 0.5, ky - knob * 0.5),
                Size::new(knob, knob),
                3.5.into(),
            );
            frame.fill(&kr, self.c.line);
            frame.stroke(
                &kr,
                Stroke::default()
                    .with_color(self.c.ring_white)
                    .with_width(2.0),
            );
        }

        // Floating dimension pill cleanly above (or inside top-left of) selection
        let pw = (sw * self.ppp).round() as u32;
        let ph = (sh * self.ppp).round() as u32;
        let tag = if self.right_drag {
            format!("Annotate · {pw} × {ph}")
        } else {
            format!("{pw} × {ph}")
        };
        let tag_w = (tag.len() as f32 * 7.6 + 22.0).max(82.0);
        let tag_h = 25.0_f32;
        let tx = sx.clamp(6.0, (w - tag_w - 6.0).max(6.0));
        let ty = if sy > tag_h + 10.0 {
            sy - tag_h - 8.0
        } else {
            sy + 8.0
        };
        let pill_bg = Path::rounded_rectangle(Point::new(tx, ty), Size::new(tag_w, tag_h), 9.0.into());
        frame.fill(&pill_bg, self.c.line);
        frame.stroke(
            &pill_bg,
            Stroke::default()
                .with_color(self.c.ring_white)
                .with_width(1.6),
        );
        frame.fill_text(canvas::Text {
            content: tag,
            position: Point::new(tx + tag_w * 0.5, ty + tag_h * 0.5),
            color: self.c.ring_white,
            size: 11.5.into(),
            font: BOLD_FONT,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        vec![frame.into_geometry()]
    }
}

// --------------------- Slide-in Screenshot Preview Card ---------------------

pub struct ShotPreviewState {
    pub visible: bool,
    pub saved: bool,
    pub hovered: bool,
    pub path: Option<PathBuf>,
    pub handle: Option<iced_image::Handle>,
    pub width: u32,
    pub height: u32,
    pub slide_x: f32,
    enter_started: Option<Instant>,
    exit_started: Option<Instant>,
    expires_at: Instant,
}

impl Default for ShotPreviewState {
    fn default() -> Self {
        Self::new()
    }
}

impl ShotPreviewState {
    pub fn new() -> Self {
        Self {
            visible: false,
            saved: false,
            hovered: false,
            path: None,
            handle: None,
            width: 0,
            height: 0,
            slide_x: PREVIEW_SLIDE_X,
            enter_started: None,
            exit_started: None,
            expires_at: Instant::now(),
        }
    }

    pub fn show(&mut self, res: ShotExecResult) {
        let now = Instant::now();
        self.visible = true;
        self.saved = res.saved;
        self.hovered = false;
        self.path = res.preview_path;
        self.handle = res.preview_handle;
        self.width = res.width;
        self.height = res.height;
        self.slide_x = PREVIEW_SLIDE_X;
        self.enter_started = Some(now);
        self.exit_started = None;
        self.expires_at = now + PREVIEW_STAY;
    }

    pub fn start_dismiss(&mut self) {
        if self.visible && self.exit_started.is_none() {
            self.enter_started = None;
            self.exit_started = Some(Instant::now());
        }
    }

    pub fn hide_instant(&mut self) {
        self.visible = false;
        self.enter_started = None;
        self.exit_started = None;
        self.slide_x = PREVIEW_SLIDE_X;
    }

    pub fn set_hover(&mut self, hov: bool) {
        self.hovered = hov;
        if !hov && self.visible && self.exit_started.is_none() {
            self.expires_at = self.expires_at.max(Instant::now() + Duration::from_millis(2800));
        }
    }

    pub fn has_active_animation(&self) -> bool {
        self.visible && (self.enter_started.is_some() || self.exit_started.is_some())
    }

    /// Returns `true` when exit animation finishes and the surface should be parked.
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.visible {
            return false;
        }
        if let Some(t0) = self.enter_started {
            let p = (now.saturating_duration_since(t0).as_secs_f32() / PREVIEW_ENTER_SECS)
                .clamp(0.0, 1.0);
            let inv = p - 1.0;
            let k = 1.0 + 1.55 * inv.powi(3) + 0.55 * inv.powi(2);
            self.slide_x = (1.0 - k) * PREVIEW_SLIDE_X;
            if p >= 1.0 {
                self.enter_started = None;
                self.slide_x = 0.0;
            }
        } else if let Some(t0) = self.exit_started {
            let p = (now.saturating_duration_since(t0).as_secs_f32() / PREVIEW_EXIT_SECS)
                .clamp(0.0, 1.0);
            let k = p * p * (0.35 + 0.65 * p);
            self.slide_x = k * PREVIEW_SLIDE_X;
            if p >= 1.0 {
                self.visible = false;
                self.exit_started = None;
                return true;
            }
        } else if !self.hovered && now >= self.expires_at {
            self.exit_started = Some(now);
        }
        false
    }

    pub fn view<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, PreviewMsg> {
        let c = SekaiPalette::from_theme(palette);

        let thumb: Element<'a, PreviewMsg> = if let Some(h) = &self.handle {
            iced_image(h.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Contain)
                .into()
        } else {
            Space::new().width(Length::Fill).height(Length::Fill).into()
        };

        let thumb_box = mouse_area(
            container(thumb)
                .width(Length::Fill)
                .height(152.0)
                .padding(5)
                .center_x(Length::Fill)
                .center_y(152.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: Color {
                            a: 0.55,
                            ..c.surface_divider
                        },
                        width: 1.6,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }),
        )
        .on_press(PreviewMsg::Annotate)
        .on_right_press(PreviewMsg::Close);

        let status_row = row![
            sekai_diamond(7.5, if self.saved { c.green } else { c.accent_mint }, c.ring_white),
            text(if self.saved {
                "Saved & copied"
            } else {
                "Copied to clipboard"
            })
            .size(11.8)
            .font(BOLD_FONT)
            .color(c.ink),
            Space::new().width(Length::Fill),
            text(format!("{} × {}", self.width, self.height))
                .size(10.8)
                .font(MED_FONT)
                .color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let annotate_btn = container(sekai_pill_btn(
            row![
                text("\u{e746}").font(MS_FONT).size(16.0).color(c.on_accent),
                text("Annotate").size(11.5).font(BOLD_FONT).color(c.on_accent),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into(),
            v_grad(c.accent_mint, c.accent_cyan),
            12.0,
            [6, 11],
            c,
            PreviewMsg::Annotate,
        ))
        .width(Length::Shrink);

        let copy_btn = container(sekai_pill_btn(
            text("\u{e14d}")
                .font(MS_FONT)
                .size(16.0)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            12.0,
            [6, 9],
            c,
            PreviewMsg::Copy,
        ))
        .width(Length::Shrink);

        let save_btn = container(sekai_pill_btn(
            text(if self.saved { "\u{e5ca}" } else { "\u{e161}" })
                .font(MS_FONT)
                .size(16.0)
                .color(if self.saved { c.on_accent } else { c.ring_white })
                .into(),
            if self.saved {
                v_grad(mix_col(c.green, c.ring_white, 0.25), c.green)
            } else {
                Background::Color(c.chip_fill)
            },
            12.0,
            [6, 9],
            c,
            PreviewMsg::Save,
        ))
        .width(Length::Shrink);

        let close_btn = container(sekai_pill_btn(
            text("\u{e5cd}").font(MS_FONT).size(16.0).color(c.coral).into(),
            Background::Color(c.chip_fill),
            12.0,
            [6, 9],
            c,
            PreviewMsg::Close,
        ))
        .width(Length::Shrink);

        let btn_row = row![
            annotate_btn,
            copy_btn,
            save_btn,
            Space::new().width(Length::Fill),
            close_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let rem = if self.hovered {
            1.0
        } else {
            (self
                .expires_at
                .saturating_duration_since(Instant::now())
                .as_secs_f32()
                / PREVIEW_STAY.as_secs_f32())
            .clamp(0.0, 1.0)
        };
        let fill_col = if self.hovered { c.yellow } else { c.accent_mint };
        let fill_parts = (rem * 100.0).round().max(1.0) as u16;
        let empty_parts = 100u16.saturating_sub(fill_parts);
        let fill_bar = container(Space::new().width(Length::Fill).height(3.0))
            .width(Length::FillPortion(fill_parts))
            .style(move |_| container::Style {
                background: Some(Background::Color(fill_col)),
                border: Border {
                    radius: 2.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });
        let bar_inner = if empty_parts > 0 {
            row![fill_bar, Space::new().width(Length::FillPortion(empty_parts))]
        } else {
            row![fill_bar]
        };
        let countdown_bar = container(bar_inner.width(Length::Fill).height(3.0))
        .width(Length::Fill)
        .height(3.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface_hover)),
            border: Border {
                radius: 2.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

        let body = column![thumb_box, status_row, btn_row, countdown_bar]
            .spacing(7)
            .width(Length::Fill);

        let card = sekai_card(body.into(), PREVIEW_CARD_W, 10, c);
        let sx = self.slide_x;
        let interactive = mouse_area(card)
            .on_enter(PreviewMsg::Hover(true))
            .on_exit(PreviewMsg::Hover(false))
            .on_right_press(PreviewMsg::Close);

        container(float(interactive).translate(move |_, _| Vector::new(sx, 0.0)))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding {
                top: 4.0,
                right: 10.0,
                bottom: 10.0,
                left: 24.0,
            })
            .into()
    }
}

// --------------------- Pure-Rust Crop & Action Executors ---------------------

fn runtime_shot_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let dir = base.join("wibu-screenshot");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn timestamp_tag() -> String {
    Command::new("date")
        .arg("+%Y-%m-%d_%H-%M-%S")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "capture".into())
}

fn copy_png_to_clipboard(png_bytes: &[u8]) {
    if let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::piped())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(png_bytes);
        }
        let _ = child.wait();
    }
}

fn copy_text_to_clipboard(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy").stdin(Stdio::piped()).spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

fn send_toast(summary: &str, body: &str) {
    let _ = crate::ipc::rpc(&Request::PlaySfx {
        event: "shutter".into(),
    });
    let _ = crate::ipc::rpc(&Request::NotifySend {
        app_name: "Wibu Screenshot".into(),
        summary: summary.into(),
        body: body.into(),
        urgency: 1,
        expire_ms: 4200,
    });
}

fn encode_png(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}

pub fn execute_shot_action(
    action: ShotAction,
    cap: FrozenCapture,
    px: u32,
    py: u32,
    pw: u32,
    ph: u32,
    slurp_geom: String,
) -> ShotExecResult {
    if matches!(action, ShotAction::Record | ShotAction::RecordAudio) {
        start_region_recording(&slurp_geom, action == ShotAction::RecordAudio);
        return ShotExecResult {
            show_preview: false,
            saved: false,
            preview_path: None,
            preview_handle: None,
            width: pw,
            height: ph,
        };
    }

    let cropped = image::imageops::crop_imm(cap.rgba.as_ref(), px, py, pw, ph).to_image();
    let Some(png_bytes) = encode_png(&cropped) else {
        return ShotExecResult {
            show_preview: false,
            saved: false,
            preview_path: None,
            preview_handle: None,
            width: pw,
            height: ph,
        };
    };

    match action {
        ShotAction::Copy => {
            copy_png_to_clipboard(&png_bytes);
            let stash = runtime_shot_dir().join("preview.png");
            let _ = std::fs::write(&stash, &png_bytes);
            let handle = iced_image::Handle::from_rgba(pw, ph, cropped.into_raw());
            ShotExecResult {
                show_preview: true,
                saved: false,
                preview_path: Some(stash),
                preview_handle: Some(handle),
                width: pw,
                height: ph,
            }
        }
        ShotAction::Save => {
            copy_png_to_clipboard(&png_bytes);
            let saved_path = save_png_to_screenshots(&png_bytes);
            let stash = runtime_shot_dir().join("preview.png");
            let _ = std::fs::write(&stash, &png_bytes);
            if let Some(p) = &saved_path {
                send_toast(
                    "Screenshot tersimpan",
                    &p.file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default(),
                );
            }
            let handle = iced_image::Handle::from_rgba(pw, ph, cropped.into_raw());
            ShotExecResult {
                show_preview: true,
                saved: true,
                preview_path: Some(stash),
                preview_handle: Some(handle),
                width: pw,
                height: ph,
            }
        }
        ShotAction::Annotate => {
            let tmp = runtime_shot_dir().join(format!("swappy-{}.png", timestamp_tag()));
            if std::fs::write(&tmp, &png_bytes).is_ok() {
                spawn_swappy(tmp);
            }
            ShotExecResult {
                show_preview: false,
                saved: false,
                preview_path: None,
                preview_handle: None,
                width: pw,
                height: ph,
            }
        }
        ShotAction::Ocr => {
            let tmp = runtime_shot_dir().join(format!("ocr-{}.png", timestamp_tag()));
            if std::fs::write(&tmp, &png_bytes).is_ok() {
                run_ocr(&tmp);
                let _ = std::fs::remove_file(&tmp);
            }
            ShotExecResult {
                show_preview: false,
                saved: false,
                preview_path: None,
                preview_handle: None,
                width: pw,
                height: ph,
            }
        }
        ShotAction::Qr => {
            let tmp = runtime_shot_dir().join(format!("qr-{}.png", timestamp_tag()));
            if std::fs::write(&tmp, &png_bytes).is_ok() {
                run_qr_decode(&tmp);
                let _ = std::fs::remove_file(&tmp);
            }
            ShotExecResult {
                show_preview: false,
                saved: false,
                preview_path: None,
                preview_handle: None,
                width: pw,
                height: ph,
            }
        }
        ShotAction::VisualSearch => {
            copy_png_to_clipboard(&png_bytes);
            let tmp = runtime_shot_dir().join(format!("lens-{}.png", timestamp_tag()));
            if std::fs::write(&tmp, &png_bytes).is_ok() {
                run_visual_search(&tmp);
                let _ = std::fs::remove_file(&tmp);
            }
            ShotExecResult {
                show_preview: false,
                saved: false,
                preview_path: None,
                preview_handle: None,
                width: pw,
                height: ph,
            }
        }
        ShotAction::Record | ShotAction::RecordAudio => unreachable!(),
    }
}

pub fn reuse_preview_copy(path: &FsPath) {
    if let Ok(bytes) = std::fs::read(path) {
        copy_png_to_clipboard(&bytes);
        send_toast("Copied to clipboard", "Screenshot region");
    }
}

pub fn reuse_preview_save(path: &FsPath) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    copy_png_to_clipboard(&bytes);
    if let Some(p) = save_png_to_screenshots(&bytes) {
        send_toast(
            "Screenshot tersimpan",
            &p.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
        );
        return true;
    }
    false
}

pub fn reuse_preview_annotate(path: &FsPath) {
    if let Ok(bytes) = std::fs::read(path) {
        let tmp = runtime_shot_dir().join(format!("swappy-{}.png", timestamp_tag()));
        if std::fs::write(&tmp, &bytes).is_ok() {
            spawn_swappy(tmp);
        }
    }
}

fn save_png_to_screenshots(png_bytes: &[u8]) -> Option<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(home).join("Pictures/Screenshots");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("wibu-{}.png", timestamp_tag()));
    std::fs::write(&path, png_bytes).ok()?;
    Some(path)
}

fn spawn_swappy(file: PathBuf) {
    let path_str = file.to_string_lossy().to_string();
    let _ = Command::new("sh")
        .args([
            "-c",
            "swappy -f \"$1\" >/dev/null 2>&1; rm -f \"$1\"",
            "_",
            &path_str,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn run_visual_search(file: &FsPath) {
    send_toast("Visual Search (Lens)", "Mengunggah sementara (1 jam) ke Litterbox...");
    let file_arg = format!("fileToUpload=@{}", file.to_string_lossy());
    let uploaded_url = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "15",
            "-F",
            "reqtype=fileupload",
            "-F",
            "time=1h",
            "-F",
            &file_arg,
            "https://litterbox.catbox.moe/resources/internals/api.php",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"));

    if let Some(url) = uploaded_url {
        let lens_url = format!("https://lens.google.com/uploadbyurl?url={}", url_encode_simple(&url));
        let _ = Command::new("xdg-open")
            .arg(&lens_url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        send_toast("Google Lens dibuka", &format!("Link sementara 1 jam: {url}"));
    } else {
        let _ = Command::new("xdg-open")
            .arg("https://lens.google.com/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        send_toast(
            "Upload sementara gagal",
            "Gambar sudah di clipboard — tekan Ctrl+V di tab Google Lens",
        );
    }
}

fn url_encode_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn run_ocr(file: &FsPath) {
    let langs = Command::new("tesseract")
        .arg("--list-langs")
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .skip(1)
                .map(str::trim)
                .filter(|l| !l.is_empty() && *l != "osd")
                .collect::<Vec<_>>()
                .join("+")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "eng".into());

    let Ok(out) = Command::new("tesseract")
        .args([&file.to_string_lossy(), "stdout", "-l", &langs])
        .output()
    else {
        send_toast("OCR gagal", "Pastikan tesseract terpasang");
        return;
    };
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        send_toast("OCR", "Tidak ada teks terdeteksi di area ini");
    } else {
        copy_text_to_clipboard(&text);
        let preview: String = text.chars().take(120).collect();
        send_toast("Teks disalin (OCR)", &preview);
    }
}

fn run_qr_decode(file: &FsPath) {
    let Ok(out) = Command::new("zbarimg")
        .args(["--raw", "--quiet", &file.to_string_lossy()])
        .output()
    else {
        send_toast("QR Decoder", "Pasang zbar (sudo pacman -S zbar) untuk scan QR lokal");
        return;
    };
    let decoded = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if decoded.is_empty() {
        send_toast("QR Decoder", "Tidak ada QR / barcode terdeteksi di area ini");
    } else {
        copy_text_to_clipboard(&decoded);
        let preview: String = decoded.chars().take(120).collect();
        send_toast("QR Disalin (100% Lokal)", &preview);
    }
}

fn start_region_recording(geom: &str, with_audio: bool) {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(home).join("Videos/Recordings");
    let _ = std::fs::create_dir_all(&dir);
    let out_file = dir.join(format!("wibu-{}.mp4", timestamp_tag()));

    let mut cmd = Command::new("wf-recorder");
    cmd.args(["-g", geom, "-f", &out_file.to_string_lossy()]);
    if with_audio {
        let sink = Command::new("pactl")
            .arg("get-default-sink")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(s) = sink {
            cmd.arg(format!("--audio={s}.monitor"));
        } else {
            cmd.arg("--audio");
        }
    }
    match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => send_toast(
            if with_audio {
                "Merekam layar + audio"
            } else {
                "Merekam layar"
            },
            "Jalankan wibu-ctl record untuk berhenti",
        ),
        Err(_) => send_toast("Screen Recorder", "wf-recorder tidak ditemukan"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_hit_testing_and_drag_resize_work() {
        let mut st = ScreenshotState::new();
        st.set_sel(100.0, 120.0, 300.0, 200.0);
        assert_eq!(st.hit_kind(Point::new(100.0, 120.0)), DragKind::TL);
        assert_eq!(st.hit_kind(Point::new(400.0, 320.0)), DragKind::BR);
        assert_eq!(st.hit_kind(Point::new(250.0, 220.0)), DragKind::Move);
        assert_eq!(st.hit_kind(Point::new(10.0, 10.0)), DragKind::New);

        st.on_press_left(Point::new(400.0, 320.0));
        assert_eq!(st.drag_kind, DragKind::BR);
        st.on_move(Point::new(500.0, 380.0));
        assert!((st.sel_w - 400.0).abs() < 0.5);
        assert!((st.sel_h - 260.0).abs() < 0.5);
        st.on_release_left();
        assert!(!st.dragging);
    }
}
