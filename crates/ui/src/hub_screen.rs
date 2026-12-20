//! Landscape 2.5D ROG Phone 9 Control Hub — Compact 4-Tab System Command Center
//! (`Quick` | `Audio` | `Net` | `Power`) in SekaiPop Dark-Enamel style.

use crate::config::local_hm_and_date;
use crate::desktop_info::DesktopExtras;
use crate::eq_widget::EqCurvePreset;
use crate::phone_math::{PhoneOrientation, PhonePose};
use crate::phone_renderer::{PhoneChassisCanvas, PhoneScreenShader, PhoneUiEvent};
use crate::phone_screen::{
    draw_icon_into, draw_text_into, fill_rounded_rect, init_font_system, stroke_rounded_rect,
};
use crate::sekai::skia::{
    SkiaSekai, draw_diamond, draw_sekai_bg, draw_sekai_card, draw_sekai_pill, draw_sekai_plate,
    draw_slanted_gauge, draw_sticker_text, mix as skia_mix,
};
use crate::theme::hex_rgb;
use cosmic_text::{Align, Color as TextColor, FontSystem, SwashCache};
use iced::widget::canvas::{self, Canvas};
use iced::widget::{Shader, stack};
use iced::{Element, Length};
use std::sync::Arc;
use std::time::Instant;
use tiny_skia::{Color, Pixmap};
use wibu_proto::{
    AudioSnapshot, LaptopStatus, NiriSnapshot, NotificationSnapshot, SystemControlSnapshot,
    ThemePalette,
};

const LAND_W: u32 = 1214;
const LAND_H: u32 = 654;
const HUB_YAW: f32 = 18.0;
const HUB_PITCH: f32 = 12.0;
const OPEN_SECS: f32 = 0.48;
const CLOSE_SECS: f32 = 0.34;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubTab {
    Quick,
    Audio,
    Net,
    Power,
}

impl HubTab {
    pub const ALL: [Self; 4] = [Self::Quick, Self::Audio, Self::Net, Self::Power];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Quick => "Quick",
            Self::Audio => "Audio",
            Self::Net => "Net",
            Self::Power => "Power",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Quick => Self::Audio,
            Self::Audio => Self::Net,
            Self::Net => Self::Power,
            Self::Power => Self::Quick,
        }
    }
}

/// Borrowed snapshot bundle rendered by `HubPhoneState` (keeps signatures compact).
#[derive(Clone, Copy)]
pub struct HubData<'a> {
    pub palette: &'a ThemePalette,
    pub laptop: &'a LaptopStatus,
    pub niri: &'a NiriSnapshot,
    pub extras: &'a DesktopExtras,
    pub audio: &'a AudioSnapshot,
    pub sysctl: &'a SystemControlSnapshot,
    pub notifs: &'a NotificationSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubHit {
    None,
    SelectTab(HubTab),
    OpenLauncher,
    OpenPowerMenu,
    OpenMcTablet,
    OpenDockClipboard,
    OpenMediaEq,
    OpenEasyEffects,
    // Quick toggles
    ToggleWifi,
    ToggleBt,
    ToggleNightLight,
    SetNightLight(bool, u16),
    ToggleCaffeine,
    ToggleDnd,
    ToggleDspBypass,
    ToggleMic,
    ToggleAirplane,
    ToggleWebcam,
    ToggleDock,
    ThemeSync,
    // Power / hardware
    PowerMode(String),
    FanMode(String),
    SetCharge(u8, u8),
    KbdRgb(u8, u8, u8, u8),
    SetKbdBrightness(u8),
    ToggleFnLock,
    // Sliders
    SetBrightness(u8),
    SetVolume(u8),
    ToggleMute,
    SetMicVolume(u8),
    SetStreamVolume(u32, u8),
    ToggleStreamMute(u32),
    // Audio devices & presets
    SelectSink(String),
    SelectSource(String),
    LoadPreset(String),
    ApplyCurve(EqCurvePreset),
    // Network devices
    WifiScan,
    WifiConnect(String),
    WifiDisconnect,
    BtToggleDevice(String, bool),
    // Media & desktop
    MediaToggle,
    MediaPrev,
    MediaNext,
    RunCommand(&'static str),
    FocusWorkspace(u64),
    FocusWindow(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragTarget {
    Brightness,
    Volume,
    MicVolume,
    KbdBrightness,
    StreamVol(u32),
}

pub struct HubPhoneState {
    font_system: FontSystem,
    swash_cache: SwashCache,
    pub tab: HubTab,
    pub base_pose: PhonePose,
    pub target_pose: PhonePose,
    pub render_pose: PhonePose,
    pub x_shift: f32,
    pub y_lift: f32,
    open_pending: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    last_tick: Instant,
    pub frame_pixels: Arc<Vec<u8>>,
    pub tex_gen: u64,
    pub hover_hit: HubHit,
    drag_target: Option<DragTarget>,
}

impl HubPhoneState {
    pub fn new(data: HubData<'_>, flat: bool) -> Self {
        let base_pose = if flat {
            PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 }
        } else {
            PhonePose { yaw: HUB_YAW, pitch: HUB_PITCH, roll: 0.0 }
        };
        let mut st = Self {
            font_system: init_font_system(),
            swash_cache: SwashCache::new(),
            tab: HubTab::Quick,
            base_pose,
            target_pose: base_pose,
            render_pose: base_pose,
            x_shift: 0.0,
            y_lift: 0.0,
            open_pending: false,
            open_started: None,
            close_started: None,
            last_tick: Instant::now(),
            frame_pixels: Arc::new(Vec::new()),
            tex_gen: 0,
            hover_hit: HubHit::None,
            drag_target: None,
        };
        st.redraw(data);
        st
    }

    pub fn start_open_animation(&mut self, data: HubData<'_>, surface_ready: bool) {
        self.close_started = None;
        self.drag_target = None;
        let now = Instant::now();
        if surface_ready {
            self.open_pending = false;
            self.open_started = Some(now);
        } else {
            self.open_started = None;
            self.open_pending = true;
        }
        self.last_tick = now;
        self.x_shift = 240.0;
        self.y_lift = 290.0;
        self.hover_hit = HubHit::None;
        self.render_pose = PhonePose {
            yaw: self.base_pose.yaw - 26.0,
            pitch: self.base_pose.pitch + 12.0,
            roll: 12.0,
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
        self.drag_target = None;
        self.close_started = Some(Instant::now());
        self.last_tick = Instant::now();
        true
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn has_active_animation(&self) -> bool {
        self.open_pending
            || self.open_started.is_some()
            || self.close_started.is_some()
            || (self.base_pose.yaw - self.target_pose.yaw).abs() > 0.08
            || (self.base_pose.pitch - self.target_pose.pitch).abs() > 0.08
    }

    pub fn step_animations(&mut self, now: Instant) -> (bool, bool) {
        if self.open_pending && self.open_started.is_none() {
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.04);
        self.last_tick = now;

        let prev_x = self.x_shift;
        let prev_y = self.y_lift;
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

        let mut finished_close = false;
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            let lift_k = 1.0 + 2.05 * inv.powi(3) + 1.05 * inv.powi(2);
            let tilt_k = 1.0 - (1.0 - t).powi(3);
            self.x_shift = (1.0 - lift_k) * 240.0;
            self.y_lift = (1.0 - lift_k) * 290.0;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw - (1.0 - tilt_k) * 26.0,
                pitch: self.base_pose.pitch + (1.0 - tilt_k) * 12.0,
                roll: (1.0 - tilt_k) * 12.0,
            };
            if t >= 1.0 {
                self.open_started = None;
                self.x_shift = 0.0;
                self.y_lift = 0.0;
                self.render_pose = self.base_pose;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.45 + 0.55 * t);
            let tilt_k = 1.0 - (1.0 - t).powi(3);
            self.x_shift = k * 420.0;
            self.y_lift = k * 560.0;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw - tilt_k * 20.0,
                pitch: self.base_pose.pitch + tilt_k * 10.0,
                roll: tilt_k * 14.0,
            };
            if t >= 1.0 {
                self.close_started = None;
                finished_close = true;
            }
        } else {
            self.x_shift = 0.0;
            self.y_lift = 0.0;
            self.render_pose = self.base_pose;
        }

        let still_moving = self.open_started.is_some() || self.close_started.is_some();
        let changed = (self.x_shift - prev_x).abs() > 0.05
            || (self.y_lift - prev_y).abs() > 0.05
            || (self.render_pose.yaw - prev_pose.yaw).abs() > 0.02
            || (self.render_pose.pitch - prev_pose.pitch).abs() > 0.02
            || (self.render_pose.roll - prev_pose.roll).abs() > 0.02
            || (was_moving && !still_moving);

        (changed, finished_close)
    }

    pub fn reset_pose(&mut self) {
        self.target_pose = PhonePose { yaw: HUB_YAW, pitch: HUB_PITCH, roll: 0.0 };
    }

    pub fn set_tab(&mut self, tab: HubTab, data: HubData<'_>) {
        if self.tab != tab {
            self.tab = tab;
            self.hover_hit = HubHit::None;
            self.drag_target = None;
            self.redraw(data);
        }
    }

    pub fn begin_click(&mut self, data: HubData<'_>, fx: f32, fy: f32) -> HubHit {
        let hit = self.hit_test(data, fx, fy);
        self.drag_target = match hit {
            HubHit::SetBrightness(_) => Some(DragTarget::Brightness),
            HubHit::SetVolume(_) => Some(DragTarget::Volume),
            HubHit::SetMicVolume(_) => Some(DragTarget::MicVolume),
            HubHit::SetKbdBrightness(_) => Some(DragTarget::KbdBrightness),
            HubHit::SetStreamVolume(id, _) => Some(DragTarget::StreamVol(id)),
            _ => None,
        };
        hit
    }

    pub fn handle_drag(&self, fx: f32) -> HubHit {
        let Some(tgt) = self.drag_target else {
            return HubHit::None;
        };
        match tgt {
            DragTarget::Brightness => {
                let frac = ((fx - 526.0) / 262.0).clamp(0.0, 1.0);
                HubHit::SetBrightness((5.0 + frac * 95.0).round() as u8)
            }
            DragTarget::Volume => {
                let frac = ((fx - 526.0) / 262.0).clamp(0.0, 1.0);
                HubHit::SetVolume((frac * 100.0).round() as u8)
            }
            DragTarget::MicVolume => {
                let (x0, w) = if self.tab == HubTab::Quick {
                    (526.0, 262.0)
                } else {
                    (156.0, 246.0)
                };
                let frac = ((fx - x0) / w).clamp(0.0, 1.0);
                HubHit::SetMicVolume((frac * 100.0).round() as u8)
            }
            DragTarget::KbdBrightness => {
                let frac = ((fx - 526.0) / 262.0).clamp(0.0, 1.0);
                HubHit::SetKbdBrightness((frac * 255.0).round() as u8)
            }
            DragTarget::StreamVol(id) => {
                let frac = ((fx - 452.0) / 258.0).clamp(0.0, 1.0);
                HubHit::SetStreamVolume(id, (frac * 100.0).round() as u8)
            }
        }
    }

    pub fn end_drag(&mut self) {
        self.drag_target = None;
    }

    fn quick_presets(audio: &AudioSnapshot) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in &audio.easyeffects.most_used {
            if !out.contains(p) {
                out.push(p.clone());
            }
            if out.len() >= 6 {
                return out;
            }
        }
        for p in &audio.easyeffects.presets {
            if p == "Wibu Live EQ" {
                continue;
            }
            if !out.contains(p) {
                out.push(p.clone());
            }
            if out.len() >= 6 {
                break;
            }
        }
        out
    }

    pub fn hit_test(&self, data: HubData<'_>, fx: f32, fy: f32) -> HubHit {
        let (pr, pg, pb) = hex_rgb(&data.palette.primary);

        // Always-visible Header Tab Pills (x: 640..988, y: 22..72)
        if (22.0..=72.0).contains(&fy) {
            if (640.0..=988.0).contains(&fx) {
                let idx = ((fx - 640.0) / 88.0) as usize;
                if let Some(&tab) = HubTab::ALL.get(idx) {
                    return HubHit::SelectTab(tab);
                }
            }
            if (1000.0..=1082.0).contains(&fx) {
                return HubHit::OpenLauncher;
            }
            if (1090.0..=1174.0).contains(&fx) {
                return HubHit::OpenPowerMenu;
            }
        }

        match self.tab {
            HubTab::Quick => self.hit_test_quick(data, fx, fy),
            HubTab::Audio => self.hit_test_audio(data, fx, fy),
            HubTab::Net => self.hit_test_net(data, fx, fy),
            HubTab::Power => self.hit_test_power(data, fx, fy, (pr, pg, pb)),
        }
    }

    fn hit_test_quick(&self, data: HubData<'_>, fx: f32, fy: f32) -> HubHit {
        // Left Column (x: 58..418)
        if (58.0..=418.0).contains(&fx) {
            // Row 1 toggles (y: 114..196)
            if (114.0..=196.0).contains(&fy) {
                let col = ((fx - 58.0) / 92.0) as usize;
                return match col {
                    0 => HubHit::ToggleWifi,
                    1 => HubHit::ToggleBt,
                    2 => HubHit::ToggleNightLight,
                    3 => HubHit::ToggleCaffeine,
                    _ => HubHit::None,
                };
            }
            // Row 2 toggles (y: 206..288)
            if (206.0..=288.0).contains(&fy) {
                let col = ((fx - 58.0) / 92.0) as usize;
                return match col {
                    0 => HubHit::ToggleDnd,
                    1 => HubHit::ToggleDspBypass,
                    2 => HubHit::ToggleMic,
                    3 => HubHit::RunCommand("record"),
                    _ => HubHit::None,
                };
            }
            // Power profile 3-pill strip (y: 328..380)
            if (328.0..=380.0).contains(&fy) {
                let modes = ["performance", "balanced", "battery"];
                let col = ((fx - 58.0) / 123.0) as usize;
                if let Some(m) = modes.get(col) {
                    return HubHit::PowerMode((*m).to_string());
                }
            }
            // Active EasyEffects preset pill inside media card (y: 486..522)
            if (72.0..=404.0).contains(&fx) && (486.0..=522.0).contains(&fy) {
                return HubHit::SelectTab(HubTab::Audio);
            }
            // Media controls (y: 534..592)
            if (534.0..=592.0).contains(&fy) {
                if (72.0..=148.0).contains(&fx) {
                    return HubHit::MediaPrev;
                }
                if (156.0..=316.0).contains(&fx) {
                    return HubHit::MediaToggle;
                }
                if (324.0..=404.0).contains(&fx) {
                    return HubHit::MediaNext;
                }
            }
        }

        // Center Column (x: 432..804)
        if (432.0..=804.0).contains(&fx) {
            // Brightness slider (y: 94..166)
            if (94.0..=166.0).contains(&fy) && (518.0..=796.0).contains(&fx) {
                let frac = ((fx - 526.0) / 262.0).clamp(0.0, 1.0);
                return HubHit::SetBrightness((5.0 + frac * 95.0).round() as u8);
            }
            // Volume slider (y: 178..250)
            if (178.0..=250.0).contains(&fy) {
                if (442.0..=516.0).contains(&fx) {
                    return HubHit::ToggleMute;
                }
                if (518.0..=796.0).contains(&fx) {
                    let frac = ((fx - 526.0) / 262.0).clamp(0.0, 1.0);
                    return HubHit::SetVolume((frac * 100.0).round() as u8);
                }
            }
            // Mic gain slider (y: 262..334)
            if (262.0..=334.0).contains(&fy) {
                if (442.0..=516.0).contains(&fx) {
                    return HubHit::ToggleMic;
                }
                if (518.0..=796.0).contains(&fx) {
                    let frac = ((fx - 526.0) / 262.0).clamp(0.0, 1.0);
                    return HubHit::SetMicVolume((frac * 100.0).round() as u8);
                }
            }
            // Utilities Row 1 (y: 376..444)
            if (376.0..=444.0).contains(&fy) {
                let col = ((fx - 432.0) / 127.0) as usize;
                return match col {
                    0 => HubHit::RunCommand("screenshot"),
                    1 => HubHit::RunCommand("ocr"),
                    2 => HubHit::RunCommand("picker"),
                    _ => HubHit::None,
                };
            }
            // Utilities Row 2 (y: 454..522)
            if (454.0..=522.0).contains(&fy) {
                let col = ((fx - 432.0) / 127.0) as usize;
                return match col {
                    0 => HubHit::OpenDockClipboard,
                    1 => HubHit::RunCommand("wallpapers"),
                    2 => HubHit::RunCommand("overview"),
                    _ => HubHit::None,
                };
            }
            // Bottom row (y: 536..604)
            if (536.0..=604.0).contains(&fy) {
                if fx <= 616.0 {
                    return HubHit::RunCommand("lock");
                }
                return HubHit::RunCommand("monitor");
            }
        }

        // Right Column: Niri Workspaces & Windows (x: 818..1174)
        if (818.0..=1174.0).contains(&fx) {
            if (130.0..=182.0).contains(&fy) {
                let mut wx = 834.0;
                for ws in data.niri.workspaces.iter().take(6) {
                    if fx >= wx && fx <= wx + 48.0 {
                        return HubHit::FocusWorkspace(ws.id);
                    }
                    wx += 54.0;
                }
            }
            if (198.0..=558.0).contains(&fy) {
                let row = ((fy - 198.0) / 60.0) as usize;
                if let Some(w) = data.niri.windows.get(row) {
                    return HubHit::FocusWindow(w.id);
                }
            }
        }
        HubHit::None
    }

    fn hit_test_audio(&self, data: HubData<'_>, fx: f32, fy: f32) -> HubHit {
        // Left Column: Sinks + Sources + Mic slider
        if (58.0..=418.0).contains(&fx) {
            if (136.0..=316.0).contains(&fy) {
                let idx = ((fy - 136.0) / 60.0) as usize;
                if let Some(s) = data.audio.sinks.get(idx) {
                    return HubHit::SelectSink(s.name.clone());
                }
            }
            if (388.0..=504.0).contains(&fy) {
                let idx = ((fy - 388.0) / 58.0) as usize;
                if let Some(s) = data.audio.sources.get(idx) {
                    return HubHit::SelectSource(s.name.clone());
                }
            }
            if (520.0..=590.0).contains(&fy) {
                if (72.0..=146.0).contains(&fx) {
                    return HubHit::ToggleMic;
                }
                if (152.0..=406.0).contains(&fx) {
                    let frac = ((fx - 156.0) / 246.0).clamp(0.0, 1.0);
                    return HubHit::SetMicVolume((frac * 100.0).round() as u8);
                }
            }
        }

        // Center Column: Per-App PipeWire Streams (up to 5)
        if (432.0..=804.0).contains(&fx) && (140.0..=570.0).contains(&fy) {
            let idx = ((fy - 140.0) / 86.0) as usize;
            let row_y = 140.0 + (idx as f32) * 86.0;
            if let Some(st) = data.audio.streams.get(idx) {
                if (724.0..=792.0).contains(&fx) && (row_y + 6.0..=row_y + 44.0).contains(&fy) {
                    return HubHit::ToggleStreamMute(st.id);
                }
                if (448.0..=716.0).contains(&fx) && (row_y + 38.0..=row_y + 76.0).contains(&fy) {
                    let frac = ((fx - 452.0) / 258.0).clamp(0.0, 1.0);
                    return HubHit::SetStreamVolume(st.id, (frac * 100.0).round() as u8);
                }
            }
        }

        // Right Column: EasyEffects DSP Deck
        if (818.0..=1174.0).contains(&fx) {
            if (136.0..=196.0).contains(&fy) && (834.0..=980.0).contains(&fx) {
                return HubHit::ToggleDspBypass;
            }
            if (244.0..=474.0).contains(&fy) {
                let presets = Self::quick_presets(data.audio);
                let r = ((fy - 244.0) / 76.0) as usize;
                let col = if fx < 996.0 { 0 } else { 1 };
                let idx = r * 2 + col;
                if let Some(p) = presets.get(idx) {
                    return HubHit::LoadPreset(p.clone());
                }
            }
            if (488.0..=538.0).contains(&fy) {
                if fx < 944.0 {
                    return HubHit::ApplyCurve(EqCurvePreset::Flat);
                } else if fx < 1054.0 {
                    return HubHit::ApplyCurve(EqCurvePreset::Harman);
                } else {
                    return HubHit::ApplyCurve(EqCurvePreset::BassBoost);
                }
            }
            if (548.0..=596.0).contains(&fy) {
                if fx < 996.0 {
                    return HubHit::OpenMediaEq;
                }
                return HubHit::OpenEasyEffects;
            }
        }
        HubHit::None
    }

    fn hit_test_net(&self, data: HubData<'_>, fx: f32, fy: f32) -> HubHit {
        // Left Column: Wi-Fi
        if (58.0..=418.0).contains(&fx) {
            if (106.0..=154.0).contains(&fy) {
                if (226.0..=312.0).contains(&fx) {
                    return HubHit::ToggleWifi;
                }
                if (320.0..=404.0).contains(&fx) {
                    return HubHit::WifiScan;
                }
            }
            if (170.0..=584.0).contains(&fy) {
                let idx = ((fy - 170.0) / 68.0) as usize;
                if let Some(net) = data.sysctl.wifi_networks.get(idx) {
                    if net.active {
                        return HubHit::WifiDisconnect;
                    }
                    return HubHit::WifiConnect(net.ssid.clone());
                }
            }
        }

        // Center Column: Bluetooth
        if (432.0..=804.0).contains(&fx) {
            if (106.0..=154.0).contains(&fy) && (694.0..=790.0).contains(&fx) {
                return HubHit::ToggleBt;
            }
            if (170.0..=584.0).contains(&fy) {
                let idx = ((fy - 170.0) / 68.0) as usize;
                if let Some(dev) = data.sysctl.bt_devices.get(idx) {
                    return HubHit::BtToggleDevice(dev.mac.clone(), !dev.connected);
                }
            }
        }

        // Right Column: Night Light + Airplane + Caffeine
        if (818.0..=1174.0).contains(&fx) {
            if (106.0..=154.0).contains(&fy) && (1060.0..=1158.0).contains(&fx) {
                return HubHit::ToggleNightLight;
            }
            if (170.0..=316.0).contains(&fy) {
                let r = if fy < 244.0 { 0 } else { 1 };
                let col = if fx < 996.0 { 0 } else { 1 };
                return match (r, col) {
                    (0, 0) => HubHit::SetNightLight(true, 3400),
                    (0, 1) => HubHit::SetNightLight(true, 4200),
                    (1, 0) => HubHit::SetNightLight(true, 5000),
                    _ => HubHit::SetNightLight(false, 6500),
                };
            }
            if (376.0..=434.0).contains(&fy) {
                return HubHit::ToggleAirplane;
            }
            if (446.0..=504.0).contains(&fy) {
                return HubHit::ToggleCaffeine;
            }
        }
        HubHit::None
    }

    fn hit_test_power(&self, data: HubData<'_>, fx: f32, fy: f32, prgb: (u8, u8, u8)) -> HubHit {
        let (pr, pg, pb) = prgb;
        let kbd_br = (data.laptop.keyboard.brightness.clamp(32, 255)) as u8;

        // Left Column: Power, Fan, Charge Guard, Hardware toggles
        if (58.0..=418.0).contains(&fx) {
            if (118.0..=176.0).contains(&fy) {
                let modes = ["performance", "balanced", "battery"];
                let col = ((fx - 58.0) / 123.0) as usize;
                if let Some(m) = modes.get(col) {
                    return HubHit::PowerMode((*m).to_string());
                }
            }
            if (220.0..=276.0).contains(&fy) {
                let fans = ["silent", "quiet", "balanced", "max"];
                let col = ((fx - 58.0) / 92.0) as usize;
                if let Some(f) = fans.get(col) {
                    return HubHit::FanMode((*f).to_string());
                }
            }
            if (320.0..=376.0).contains(&fy) {
                let pairs = [(40, 80), (60, 90), (50, 100)];
                let col = ((fx - 58.0) / 123.0) as usize;
                if let Some(&(s, e)) = pairs.get(col) {
                    return HubHit::SetCharge(s, e);
                }
            }
            if (440.0..=512.0).contains(&fy) {
                if fx < 238.0 {
                    return HubHit::ToggleFnLock;
                }
                return HubHit::ToggleWebcam;
            }
            if (524.0..=594.0).contains(&fy) {
                if fx < 238.0 {
                    return HubHit::ThemeSync;
                }
                return HubHit::ToggleDock;
            }
        }

        // Center Column: Keyboard RGB Studio + Shortcuts
        if (432.0..=804.0).contains(&fx) {
            if (128.0..=192.0).contains(&fy) {
                let col = ((fx - 432.0) / 94.0) as usize;
                return match col {
                    0 => HubHit::KbdRgb(kbd_br, pr, pg, pb),
                    1 => HubHit::KbdRgb(kbd_br, 60, 220, 210),
                    2 => HubHit::KbdRgb(kbd_br, 150, 80, 245),
                    3 => HubHit::KbdRgb(kbd_br, 240, 56, 92),
                    _ => HubHit::None,
                };
            }
            if (202.0..=266.0).contains(&fy) {
                let col = ((fx - 432.0) / 94.0) as usize;
                return match col {
                    0 => HubHit::KbdRgb(kbd_br, 255, 196, 70),
                    1 => HubHit::KbdRgb(kbd_br, 100, 235, 170),
                    2 => HubHit::KbdRgb(kbd_br, 245, 248, 255),
                    3 => HubHit::KbdRgb(0, pr, pg, pb),
                    _ => HubHit::None,
                };
            }
            if (284.0..=356.0).contains(&fy) && (518.0..=796.0).contains(&fx) {
                let frac = ((fx - 526.0) / 262.0).clamp(0.0, 1.0);
                return HubHit::SetKbdBrightness((frac * 255.0).round() as u8);
            }
            if (440.0..=512.0).contains(&fy) {
                if fx < 618.0 {
                    return HubHit::OpenPowerMenu;
                }
                return HubHit::OpenMcTablet;
            }
            if (524.0..=594.0).contains(&fy) {
                if fx < 618.0 {
                    return HubHit::RunCommand("lock");
                }
                return HubHit::RunCommand("monitor");
            }
        }
        HubHit::None
    }

    pub fn handle_hover(&mut self, face: Option<(f32, f32)>, data: HubData<'_>) {
        let next = match face {
            Some((fx, fy)) => self.hit_test(data, fx, fy),
            None => HubHit::None,
        };
        if next != self.hover_hit {
            self.hover_hit = next;
            self.redraw(data);
        }
    }

    pub fn redraw(&mut self, data: HubData<'_>) {
        let mut pm = Pixmap::new(LAND_W, LAND_H).expect("1214x654 pixmap");
        let c = SkiaSekai::from_theme(data.palette);

        draw_sekai_bg(&mut pm, c);
        self.draw_header(&mut pm, data, c);

        match self.tab {
            HubTab::Quick => self.draw_tab_quick(&mut pm, data, c),
            HubTab::Audio => self.draw_tab_audio(&mut pm, data, c),
            HubTab::Net => self.draw_tab_net(&mut pm, data, c),
            HubTab::Power => self.draw_tab_power(&mut pm, data, c),
        }

        self.frame_pixels = Arc::new(pm.take());
        self.tex_gen = self.tex_gen.wrapping_add(1);
    }

    fn draw_header(&mut self, pm: &mut Pixmap, data: HubData<'_>, c: SkiaSekai) {
        let (hm, _) = local_hm_and_date();

        // Halftone ARMOURY HUB plate
        draw_sekai_plate(pm, 58.0, 22.0, 272.0, 50.0, 22.0, c.accent_mint, c.accent_cyan, c);
        draw_diamond(pm, 78.0, 47.0, 6.2, c.line, Some(c.ring_white));
        draw_sticker_text(
            &mut self.font_system,
            &mut self.swash_cache,
            pm,
            "ARMOURY HUB",
            92.0,
            33.0,
            232.0,
            26.0,
            19.0,
            22.0,
            Align::Left,
            c.number_fill_text,
            c.white_text,
            c.line_text,
        );

        // Compact live telemetry bar
        let stats = format!(
            "{hm} · CPU {}° · GPU {}° · {}%",
            data.laptop.telemetry.cpu_temp,
            data.laptop.telemetry.gpu_temp,
            data.laptop.power_supply.battery_capacity
        );
        draw_sekai_card(pm, 342.0, 22.0, 286.0, 50.0, 22.0, c);
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            pm,
            &stats,
            352.0,
            37.0,
            266.0,
            22.0,
            14.2,
            18.0,
            true,
            Align::Center,
            c.ink_text,
        );

        // 4 Compact Tab Pills
        for (i, &tab) in HubTab::ALL.iter().enumerate() {
            let x = 640.0 + (i as f32) * 88.0;
            let active = self.tab == tab;
            let hov = self.hover_hit == HubHit::SelectTab(tab);
            let acc = match tab {
                HubTab::Quick => c.accent_mint,
                HubTab::Audio => c.pink,
                HubTab::Net => c.accent_alt,
                HubTab::Power => c.yellow,
            };
            self.draw_pill(pm, x, 24.0, 82.0, 46.0, tab.label(), active, hov, acc, c);
        }

        self.draw_pill(
            pm,
            1000.0,
            24.0,
            82.0,
            46.0,
            "Apps",
            false,
            self.hover_hit == HubHit::OpenLauncher,
            c.accent_mint,
            c,
        );
        draw_sekai_pill(
            pm,
            1090.0,
            24.0,
            84.0,
            46.0,
            16.0,
            false,
            self.hover_hit == HubHit::OpenPowerMenu,
            c.coral,
            c,
        );
        draw_icon_into(
            &mut self.font_system,
            &mut self.swash_cache,
            pm,
            "\u{e8ac}",
            1090.0,
            32.0,
            84.0,
            30.0,
            24.0,
            c.ink_text,
        );
    }

    fn draw_tab_quick(&mut self, pm: &mut Pixmap, data: HubData<'_>, c: SkiaSekai) {
        let ex = data.extras;
        let sc = data.sysctl;
        let ee = &data.audio.easyeffects;

        // === LEFT COLUMN (x: 58..418): 8 Quick Toggles + Power Strip + Media/DSP Mini Card ===
        self.draw_section_hdr(pm, 60.0, 90.0, "QUICK TOGGLES", c.accent_mint, c);

        let wifi_on = sc.wifi_enabled || ex.wifi_on;
        let wifi_sub = if wifi_on {
            let s = if !sc.wifi_ssid.is_empty() { &sc.wifi_ssid } else { &ex.wifi_ssid };
            if s.is_empty() { "ON".into() } else { trim_chars(s, 8) }
        } else {
            "Off".into()
        };
        let bt_on = sc.bt_enabled || ex.bt_on;
        let bt_conn = sc.bt_devices.iter().filter(|d| d.connected).count();
        let bt_sub = if bt_conn > 0 {
            format!("{bt_conn} conn")
        } else if bt_on {
            "ON".into()
        } else {
            "Off".into()
        };
        let nl_sub = if sc.night_light_on {
            format!("{}K", sc.night_light_temp)
        } else {
            "Off".into()
        };
        let dsp_on = ee.running && !ee.bypassed;

        let row1: [(&str, &str, String, bool, HubHit, Color); 4] = [
            ("\u{e63e}", "Wi-Fi", wifi_sub, wifi_on, HubHit::ToggleWifi, c.accent_mint),
            ("\u{e1a7}", "BT", bt_sub, bt_on, HubHit::ToggleBt, c.accent_alt),
            ("\u{ef44}", "Night", nl_sub, sc.night_light_on, HubHit::ToggleNightLight, c.yellow),
            ("\u{e541}", "Awake", if sc.caffeine_on { "ON".into() } else { "Off".into() }, sc.caffeine_on, HubHit::ToggleCaffeine, c.coral),
        ];
        for (i, (ic, title, sub, active, hit, acc)) in row1.iter().enumerate() {
            let x = 58.0 + (i as f32) * 92.0;
            let hov = self.hover_hit == *hit;
            self.draw_toggle_tile(pm, x, 114.0, 84.0, 82.0, ic, title, sub, *active, hov, *acc, c);
        }

        let row2: [(&str, &str, String, bool, HubHit, Color); 4] = [
            ("\u{e7f6}", "DND", if data.notifs.dnd { "Silent".into() } else { "Open".into() }, data.notifs.dnd, HubHit::ToggleDnd, c.pink),
            ("\u{e429}", "DSP", if dsp_on { "ON".into() } else { "Bypass".into() }, dsp_on, HubHit::ToggleDspBypass, c.accent_mint),
            (if ex.mic_muted { "\u{e02b}" } else { "\u{e31d}" }, "Mic", if ex.mic_muted { "Muted".into() } else { "Live".into() }, ex.mic_muted, HubHit::ToggleMic, c.coral),
            (if ex.recording { "\u{e047}" } else { "\u{f679}" }, "Rec", if ex.recording { "REC".into() } else { "Idle".into() }, ex.recording, HubHit::RunCommand("record"), c.coral),
        ];
        for (i, (ic, title, sub, active, hit, acc)) in row2.iter().enumerate() {
            let x = 58.0 + (i as f32) * 92.0;
            let hov = self.hover_hit == *hit;
            self.draw_toggle_tile(pm, x, 206.0, 84.0, 82.0, ic, title, sub, *active, hov, *acc, c);
        }

        self.draw_section_hdr(pm, 60.0, 304.0, "POWER PROFILE", c.yellow, c);
        for (i, (id, lbl, acc)) in [
            ("performance", "Perf", c.coral),
            ("balanced", "Balanced", c.accent_mint),
            ("battery", "Battery", c.green),
        ]
        .iter()
        .enumerate()
        {
            let x = 58.0 + (i as f32) * 123.0;
            let active = data.laptop.mode == *id;
            let hov = matches!(&self.hover_hit, HubHit::PowerMode(m) if m == id);
            self.draw_pill(pm, x, 328.0, 114.0, 52.0, lbl, active, hov, *acc, c);
        }

        // Compact Media + EasyEffects Mini-Card (y: 396..608)
        draw_sekai_card(pm, 58.0, 396.0, 360.0, 212.0, 22.0, c);
        self.draw_section_hdr(pm, 74.0, 410.0, "NOW PLAYING & EASYEFFECTS", c.pink, c);
        let track = if ex.media_title.is_empty() {
            "Tidak ada media aktif".into()
        } else {
            trim_chars(&ex.media_title, 28)
        };
        let artist = if ex.media_artist.is_empty() {
            if ex.media_player.is_empty() { "MPRIS Idle".into() } else { ex.media_player.clone() }
        } else {
            trim_chars(&ex.media_artist, 30)
        };
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &track, 74.0, 434.0, 328.0, 22.0, 15.5, 19.0, true, Align::Left, c.ink_text);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &artist, 74.0, 458.0, 328.0, 20.0, 13.0, 17.0, false, Align::Left, c.ink_sub_text);

        let preset_lbl = if ee.active_preset.is_empty() {
            "Audio Mixer & Presets →".into()
        } else {
            format!("EQ: {}", trim_chars(&ee.active_preset, 26))
        };
        let preset_hov = self.hover_hit == HubHit::SelectTab(HubTab::Audio);
        fill_rounded_rect(pm, 72.0, 486.0, 332.0, 36.0, 12.0, if preset_hov { c.surface_hover } else { c.chip_fill });
        stroke_rounded_rect(pm, 72.0, 486.0, 332.0, 36.0, 12.0, 1.6, if dsp_on { c.accent_mint } else { c.surface_divider });
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &preset_lbl, 84.0, 494.0, 308.0, 20.0, 13.0, 17.0, true, Align::Left, c.ink_text);

        self.draw_pill(pm, 72.0, 534.0, 76.0, 56.0, "Prev", false, self.hover_hit == HubHit::MediaPrev, c.accent_alt, c);
        self.draw_pill(pm, 156.0, 534.0, 160.0, 56.0, if ex.media_playing { "Pause" } else { "Play" }, ex.media_playing, self.hover_hit == HubHit::MediaToggle, c.accent_mint, c);
        self.draw_pill(pm, 324.0, 534.0, 80.0, 56.0, "Next", false, self.hover_hit == HubHit::MediaNext, c.accent_alt, c);

        // === CENTER COLUMN (x: 432..804): 3 Draggable Sliders + 6 Utilities + Lock/btop ===
        draw_sekai_card(pm, 432.0, 94.0, 372.0, 72.0, 22.0, c);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &format!("BRI {}%", data.laptop.backlight.percent), 446.0, 120.0, 76.0, 22.0, 14.0, 18.0, true, Align::Left, c.ink_text);
        draw_slanted_gauge(pm, 526.0, 118.0, 262.0, 24.0, (data.laptop.backlight.percent as f32 - 5.0) / 95.0, c.accent_mint, c);

        let vol_lbl = if ex.volume_muted { "MUTE".into() } else { format!("{}%", ex.volume_pct) };
        draw_sekai_card(pm, 432.0, 178.0, 372.0, 72.0, 22.0, c);
        self.draw_pill(pm, 444.0, 191.0, 70.0, 46.0, &vol_lbl, ex.volume_muted, self.hover_hit == HubHit::ToggleMute, c.coral, c);
        draw_slanted_gauge(pm, 526.0, 202.0, 262.0, 24.0, ex.volume_pct as f32 / 100.0, if ex.volume_muted { c.lavender } else { c.accent_alt }, c);

        let mic_lbl = if ex.mic_muted { "MUTE".into() } else { format!("{}%", data.audio.source_vol_pct) };
        draw_sekai_card(pm, 432.0, 262.0, 372.0, 72.0, 22.0, c);
        self.draw_pill(pm, 444.0, 275.0, 70.0, 46.0, &mic_lbl, ex.mic_muted, self.hover_hit == HubHit::ToggleMic, c.pink, c);
        draw_slanted_gauge(pm, 526.0, 286.0, 262.0, 24.0, data.audio.source_vol_pct as f32 / 100.0, if ex.mic_muted { c.lavender } else { c.pink }, c);

        self.draw_section_hdr(pm, 434.0, 350.0, "UTILITIES & TOOLS", c.yellow, c);
        for (i, (lbl, hit, acc)) in [
            ("Snip", HubHit::RunCommand("screenshot"), c.accent_mint),
            ("OCR", HubHit::RunCommand("ocr"), c.pink),
            ("Picker", HubHit::RunCommand("picker"), c.accent_alt),
        ]
        .iter()
        .enumerate()
        {
            let x = 432.0 + (i as f32) * 127.0;
            self.draw_pill(pm, x, 376.0, 118.0, 66.0, lbl, false, self.hover_hit == *hit, *acc, c);
        }
        for (i, (lbl, hit, acc)) in [
            ("Clip", HubHit::OpenDockClipboard, c.lavender),
            ("Wall", HubHit::RunCommand("wallpapers"), c.yellow),
            ("View", HubHit::RunCommand("overview"), c.accent_mint),
        ]
        .iter()
        .enumerate()
        {
            let x = 432.0 + (i as f32) * 127.0;
            self.draw_pill(pm, x, 454.0, 118.0, 66.0, lbl, false, self.hover_hit == *hit, *acc, c);
        }

        self.draw_pill(pm, 432.0, 536.0, 181.0, 64.0, "Lock Screen", false, self.hover_hit == HubHit::RunCommand("lock"), c.accent_alt, c);
        self.draw_pill(pm, 623.0, 536.0, 181.0, 64.0, "Sys Monitor", false, self.hover_hit == HubHit::RunCommand("monitor"), c.accent_mint, c);

        // === RIGHT COLUMN (x: 818..1174): Niri Workspaces & Active Windows ===
        draw_sekai_card(pm, 818.0, 94.0, 356.0, 514.0, 24.0, c);
        let out_name = data.niri.focused_output.as_deref().unwrap_or("eDP-1");
        self.draw_section_hdr(pm, 836.0, 108.0, &format!("NIRI · {out_name}"), c.pink, c);

        let mut wx = 834.0;
        for ws in data.niri.workspaces.iter().take(6) {
            let active = ws.is_focused || ws.is_active;
            let occupied = data.niri.windows.iter().any(|w| w.workspace_id == Some(ws.id));
            let hov = self.hover_hit == HubHit::FocusWorkspace(ws.id);
            let acc = if active { c.pink } else if occupied { c.accent_mint } else { c.surface_divider };
            draw_sekai_pill(pm, wx, 134.0, 48.0, 46.0, 23.0, active || occupied, hov, acc, c);
            let lbl = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
            let tc = if active || occupied { c.on_accent_text } else { c.ink_text };
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &lbl, wx, 145.0, 48.0, 24.0, 17.0, 21.0, true, Align::Center, tc);
            wx += 54.0;
        }

        for (i, w) in data.niri.windows.iter().take(6).enumerate() {
            let wy = 198.0 + (i as f32) * 60.0;
            let hov = self.hover_hit == HubHit::FocusWindow(w.id);
            draw_sekai_pill(pm, 834.0, wy, 324.0, 50.0, 15.0, w.is_focused, hov, c.accent_mint, c);
            let app = w.app_id.as_deref().unwrap_or("window");
            let title = w.title.as_deref().unwrap_or("");
            let line = trim_chars(&format!("{app} · {title}"), 29);
            let tc = if w.is_focused { c.on_accent_text } else { c.ink_text };
            draw_diamond(pm, 850.0, wy + 25.0, 4.4, if w.is_focused { c.line } else { c.accent_mint }, None);
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &line, 862.0, wy + 15.0, 286.0, 22.0, 14.2, 18.0, w.is_focused, Align::Left, tc);
        }

        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, "Tab / 1-4 ganti tab · Esc / klik luar tutup", 826.0, 578.0, 340.0, 20.0, 12.0, 16.0, false, Align::Center, c.ink_sub_text);
    }

    fn draw_tab_audio(&mut self, pm: &mut Pixmap, data: HubData<'_>, c: SkiaSekai) {
        let a = data.audio;
        let ee = &a.easyeffects;

        // Left Top: Output Sinks
        draw_sekai_card(pm, 58.0, 94.0, 360.0, 238.0, 22.0, c);
        self.draw_section_hdr(pm, 74.0, 108.0, "OUTPUT DEVICES", c.accent_mint, c);
        if a.sinks.is_empty() {
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, "Memuat output PipeWire...", 74.0, 190.0, 328.0, 24.0, 14.0, 18.0, false, Align::Center, c.ink_sub_text);
        }
        for (i, s) in a.sinks.iter().take(3).enumerate() {
            let y = 136.0 + (i as f32) * 60.0;
            let hov = self.hover_hit == HubHit::SelectSink(s.name.clone());
            draw_sekai_pill(pm, 72.0, y, 332.0, 52.0, 15.0, s.is_default, hov, c.accent_mint, c);
            let label = if s.port_label.is_empty() {
                trim_chars(&s.description, 27)
            } else {
                trim_chars(&format!("{} ({})", s.description, s.port_label), 29)
            };
            let tc = if s.is_default { c.on_accent_text } else { c.ink_text };
            draw_diamond(pm, 88.0, y + 26.0, 4.5, if s.is_default { c.line } else { c.accent_mint }, None);
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &label, 102.0, y + 16.0, 290.0, 22.0, 14.0, 18.0, true, Align::Left, tc);
        }

        // Left Bottom: Input Sources + Mic Gain
        draw_sekai_card(pm, 58.0, 346.0, 360.0, 262.0, 22.0, c);
        self.draw_section_hdr(pm, 74.0, 360.0, "INPUT & MICROPHONE", c.pink, c);
        for (i, s) in a.sources.iter().take(2).enumerate() {
            let y = 388.0 + (i as f32) * 58.0;
            let hov = self.hover_hit == HubHit::SelectSource(s.name.clone());
            draw_sekai_pill(pm, 72.0, y, 332.0, 50.0, 15.0, s.is_default, hov, c.pink, c);
            let tc = if s.is_default { c.on_accent_text } else { c.ink_text };
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &trim_chars(&s.description, 28), 86.0, y + 15.0, 304.0, 22.0, 13.8, 18.0, true, Align::Left, tc);
        }
        let mic_lbl = if a.source_muted || data.extras.mic_muted {
            "MUTE".into()
        } else {
            format!("{}%", a.source_vol_pct)
        };
        self.draw_pill(pm, 72.0, 526.0, 74.0, 48.0, &mic_lbl, a.source_muted, self.hover_hit == HubHit::ToggleMic, c.coral, c);
        draw_slanted_gauge(pm, 156.0, 538.0, 246.0, 24.0, a.source_vol_pct as f32 / 100.0, if a.source_muted { c.lavender } else { c.pink }, c);

        // Center Column: Per-App PipeWire Volume Mixer
        draw_sekai_card(pm, 432.0, 94.0, 372.0, 514.0, 24.0, c);
        self.draw_section_hdr(pm, 448.0, 108.0, "PER-APP MIXER (PIPEWIRE)", c.accent_alt, c);
        if a.streams.is_empty() {
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, "Tidak ada aplikasi memutar audio", 448.0, 310.0, 340.0, 24.0, 14.5, 18.0, false, Align::Center, c.ink_sub_text);
        }
        for (i, st) in a.streams.iter().take(5).enumerate() {
            let y = 140.0 + (i as f32) * 86.0;
            fill_rounded_rect(pm, 446.0, y, 344.0, 78.0, 16.0, c.chip_fill);
            stroke_rounded_rect(pm, 446.0, y, 344.0, 78.0, 16.0, 1.4, c.surface_divider);
            let title = if st.media_name.is_empty() {
                trim_chars(&st.app_name, 24)
            } else {
                trim_chars(&format!("{} · {}", st.app_name, st.media_name), 26)
            };
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &title, 456.0, y + 10.0, 260.0, 20.0, 13.8, 17.0, true, Align::Left, c.ink_text);
            let mlbl = if st.muted { "MUTE".into() } else { format!("{}%", st.volume_pct) };
            self.draw_pill(pm, 724.0, y + 8.0, 60.0, 32.0, &mlbl, st.muted, self.hover_hit == HubHit::ToggleStreamMute(st.id), c.coral, c);
            draw_slanted_gauge(pm, 456.0, y + 44.0, 258.0, 20.0, st.volume_pct as f32 / 100.0, if st.muted { c.lavender } else { c.accent_alt }, c);
        }

        // Right Column: EasyEffects Audiophile Deck
        draw_sekai_card(pm, 818.0, 94.0, 356.0, 514.0, 24.0, c);
        self.draw_section_hdr(pm, 836.0, 108.0, "EASYEFFECTS DSP", c.accent_mint, c);

        let dsp_on = ee.running && !ee.bypassed;
        self.draw_pill(pm, 834.0, 136.0, 146.0, 54.0, if dsp_on { "DSP ON" } else { "BYPASSED" }, dsp_on, self.hover_hit == HubHit::ToggleDspBypass, c.accent_mint, c);
        let spec = format!("{}kHz · {} · {}q", ee.sample_rate / 1000, if ee.sample_format.is_empty() { "32f" } else { &ee.sample_format }, ee.quantum.max(256));
        fill_rounded_rect(pm, 990.0, 136.0, 168.0, 54.0, 16.0, c.chip_fill);
        stroke_rounded_rect(pm, 990.0, 136.0, 168.0, 54.0, 16.0, 1.4, c.surface_divider);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &spec, 996.0, 144.0, 156.0, 18.0, 12.2, 16.0, true, Align::Center, c.accent_mint_text(c));
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &trim_chars(&ee.active_preset, 18), 996.0, 166.0, 156.0, 18.0, 11.8, 15.0, false, Align::Center, c.ink_text);

        self.draw_section_hdr(pm, 836.0, 214.0, "FAVORITE PRESETS", c.yellow, c);
        let presets = Self::quick_presets(a);
        for (i, p) in presets.iter().take(6).enumerate() {
            let r = i / 2;
            let col = i % 2;
            let x = 834.0 + (col as f32) * 166.0;
            let y = 244.0 + (r as f32) * 76.0;
            let act = ee.active_preset == *p;
            let hov = self.hover_hit == HubHit::LoadPreset(p.clone());
            self.draw_pill(pm, x, y, 158.0, 64.0, &trim_chars(p, 15), act, hov, c.accent_mint, c);
        }

        // Quick Audiophile Curves
        self.draw_pill(pm, 834.0, 488.0, 104.0, 46.0, "Flat", false, self.hover_hit == HubHit::ApplyCurve(EqCurvePreset::Flat), c.accent_alt, c);
        self.draw_pill(pm, 944.0, 488.0, 104.0, 46.0, "Harman", false, self.hover_hit == HubHit::ApplyCurve(EqCurvePreset::Harman), c.yellow, c);
        self.draw_pill(pm, 1054.0, 488.0, 104.0, 46.0, "Bass+", false, self.hover_hit == HubHit::ApplyCurve(EqCurvePreset::BassBoost), c.pink, c);

        // Open Now Playing EQ & EasyEffects GUI
        self.draw_pill(pm, 834.0, 548.0, 158.0, 46.0, "10-Band EQ", false, self.hover_hit == HubHit::OpenMediaEq, c.accent_mint, c);
        self.draw_pill(pm, 1000.0, 548.0, 158.0, 46.0, "EasyEffects", false, self.hover_hit == HubHit::OpenEasyEffects, c.lavender, c);
    }

    fn draw_tab_net(&mut self, pm: &mut Pixmap, data: HubData<'_>, c: SkiaSekai) {
        let sc = data.sysctl;

        // Left Column: Wi-Fi Manager
        draw_sekai_card(pm, 58.0, 94.0, 360.0, 514.0, 24.0, c);
        self.draw_section_hdr(pm, 74.0, 120.0, "WI-FI", c.accent_mint, c);
        self.draw_pill(pm, 226.0, 108.0, 86.0, 44.0, if sc.wifi_enabled { "ON" } else { "OFF" }, sc.wifi_enabled, self.hover_hit == HubHit::ToggleWifi, c.accent_mint, c);
        self.draw_pill(pm, 320.0, 108.0, 84.0, 44.0, "Scan", false, self.hover_hit == HubHit::WifiScan, c.accent_alt, c);

        if !sc.wifi_enabled {
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, "Wi-Fi dimatikan", 74.0, 310.0, 328.0, 24.0, 15.0, 19.0, false, Align::Center, c.ink_sub_text);
        } else if sc.wifi_networks.is_empty() {
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, "Tekan Scan untuk mencari jaringan", 74.0, 310.0, 328.0, 24.0, 14.0, 18.0, false, Align::Center, c.ink_sub_text);
        }
        for (i, net) in sc.wifi_networks.iter().take(6).enumerate() {
            let y = 170.0 + (i as f32) * 68.0;
            let hov = if net.active {
                self.hover_hit == HubHit::WifiDisconnect
            } else {
                self.hover_hit == HubHit::WifiConnect(net.ssid.clone())
            };
            draw_sekai_pill(pm, 72.0, y, 332.0, 58.0, 16.0, net.active, hov, c.accent_mint, c);
            let tc = if net.active { c.on_accent_text } else { c.ink_text };
            let name = trim_chars(&net.ssid, 20);
            let right = if net.secured {
                format!("WPA {}%", net.signal)
            } else {
                format!("{}%", net.signal)
            };
            draw_diamond(pm, 88.0, y + 29.0, 4.5, if net.active { c.line } else { c.accent_mint }, None);
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &name, 102.0, y + 19.0, 198.0, 22.0, 14.5, 18.0, true, Align::Left, tc);
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &right, 302.0, y + 19.0, 90.0, 22.0, 12.2, 17.0, true, Align::Right, tc);
        }

        // Center Column: Bluetooth Manager
        draw_sekai_card(pm, 432.0, 94.0, 372.0, 514.0, 24.0, c);
        self.draw_section_hdr(pm, 448.0, 120.0, "BLUETOOTH", c.accent_alt, c);
        self.draw_pill(pm, 694.0, 108.0, 96.0, 44.0, if sc.bt_enabled { "ON" } else { "OFF" }, sc.bt_enabled, self.hover_hit == HubHit::ToggleBt, c.accent_alt, c);

        if sc.bt_devices.is_empty() {
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, "Belum ada perangkat Bluetooth ter-pair", 448.0, 310.0, 340.0, 24.0, 14.0, 18.0, false, Align::Center, c.ink_sub_text);
        }
        for (i, dev) in sc.bt_devices.iter().take(6).enumerate() {
            let y = 170.0 + (i as f32) * 68.0;
            let hov = self.hover_hit == HubHit::BtToggleDevice(dev.mac.clone(), !dev.connected);
            draw_sekai_pill(pm, 446.0, y, 344.0, 58.0, 16.0, dev.connected, hov, c.accent_alt, c);
            let tc = if dev.connected { c.on_accent_text } else { c.ink_text };
            let status = match (dev.connected, dev.battery_pct) {
                (true, Some(b)) => format!("ON · {b}%"),
                (true, None) => "Connected".into(),
                _ => "Paired".into(),
            };
            draw_diamond(pm, 462.0, y + 29.0, 4.5, if dev.connected { c.line } else { c.accent_alt }, None);
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &trim_chars(&dev.name, 20), 476.0, y + 19.0, 212.0, 22.0, 14.5, 18.0, true, Align::Left, tc);
            draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &status, 690.0, y + 19.0, 88.0, 22.0, 12.5, 17.0, true, Align::Right, tc);
        }

        // Right Column: Night Light + Airplane + Caffeine
        draw_sekai_card(pm, 818.0, 94.0, 356.0, 238.0, 24.0, c);
        self.draw_section_hdr(pm, 836.0, 120.0, "NIGHT LIGHT", c.yellow, c);
        self.draw_pill(pm, 1060.0, 108.0, 98.0, 44.0, if sc.night_light_on { "ON" } else { "OFF" }, sc.night_light_on, self.hover_hit == HubHit::ToggleNightLight, c.yellow, c);

        let nl_opts = [
            ("3400K Warm", true, 3400u16, c.coral),
            ("4200K Soft", true, 4200u16, c.yellow),
            ("5000K Mild", true, 5000u16, c.accent_mint),
            ("6500K Off", false, 6500u16, c.surface_divider),
        ];
        for (i, (lbl, en, temp, acc)) in nl_opts.iter().enumerate() {
            let x = 834.0 + ((i % 2) as f32) * 166.0;
            let y = 170.0 + ((i / 2) as f32) * 76.0;
            let active = if *en { sc.night_light_on && sc.night_light_temp == *temp } else { !sc.night_light_on };
            let hov = self.hover_hit == HubHit::SetNightLight(*en, *temp);
            self.draw_pill(pm, x, y, 158.0, 64.0, lbl, active, hov, *acc, c);
        }

        draw_sekai_card(pm, 818.0, 346.0, 356.0, 262.0, 24.0, c);
        self.draw_section_hdr(pm, 836.0, 354.0, "SESSION & RADIO", c.pink, c);
        self.draw_pill(pm, 834.0, 378.0, 324.0, 56.0, if sc.airplane_on { "Airplane Mode: ON" } else { "Airplane Mode: OFF" }, sc.airplane_on, self.hover_hit == HubHit::ToggleAirplane, c.coral, c);
        self.draw_pill(pm, 834.0, 446.0, 324.0, 56.0, if sc.caffeine_on { "Caffeine (Keep Awake): ON" } else { "Caffeine (Keep Awake): OFF" }, sc.caffeine_on, self.hover_hit == HubHit::ToggleCaffeine, c.yellow, c);

        let out = data.niri.focused_output.as_deref().unwrap_or("eDP-1");
        let meta = format!("Output: {out}  ·  Owabong {}", data.extras.weather_temp);
        fill_rounded_rect(pm, 834.0, 518.0, 324.0, 70.0, 16.0, c.chip_fill);
        stroke_rounded_rect(pm, 834.0, 518.0, 324.0, 70.0, 16.0, 1.4, c.surface_divider);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &meta, 846.0, 542.0, 300.0, 22.0, 14.0, 18.0, true, Align::Center, c.ink_text);
    }

    fn draw_tab_power(&mut self, pm: &mut Pixmap, data: HubData<'_>, c: SkiaSekai) {
        let lp = data.laptop;
        let (pr, pg, pb) = hex_rgb(&data.palette.primary);

        // Left Column: Power Profile, Fan Curve, Charge Guard, Hardware Toggles
        self.draw_section_hdr(pm, 60.0, 94.0, "POWER PROFILE", c.accent_mint, c);
        for (i, (id, lbl, acc)) in [
            ("performance", "Perf", c.coral),
            ("balanced", "Balanced", c.accent_mint),
            ("battery", "Battery", c.green),
        ]
        .iter()
        .enumerate()
        {
            let x = 58.0 + (i as f32) * 123.0;
            let active = lp.mode == *id;
            let hov = matches!(&self.hover_hit, HubHit::PowerMode(m) if m == id);
            self.draw_pill(pm, x, 118.0, 114.0, 58.0, lbl, active, hov, *acc, c);
        }

        self.draw_section_hdr(pm, 60.0, 196.0, "FAN CURVE", c.accent_alt, c);
        for (i, (id, lbl)) in [
            ("silent", "Silent"),
            ("quiet", "Quiet"),
            ("balanced", "Auto"),
            ("max", "Max"),
        ]
        .iter()
        .enumerate()
        {
            let x = 58.0 + (i as f32) * 92.0;
            let active = lp.fan_mode == *id;
            let hov = matches!(&self.hover_hit, HubHit::FanMode(f) if f == id);
            self.draw_pill(pm, x, 220.0, 84.0, 56.0, lbl, active, hov, if *id == "max" { c.pink } else { c.accent_alt }, c);
        }

        self.draw_section_hdr(pm, 60.0, 296.0, "BATTERY CHARGE GUARD", c.green, c);
        for (i, (s, e, lbl)) in [(40u8, 80u8, "40-80%"), (60, 90, "60-90%"), (50, 100, "50-100%")]
            .iter()
            .enumerate()
        {
            let x = 58.0 + (i as f32) * 123.0;
            let active = lp.battery.charge_start == i64::from(*s) && lp.battery.charge_end == i64::from(*e);
            self.draw_pill(pm, x, 320.0, 114.0, 56.0, lbl, active, self.hover_hit == HubHit::SetCharge(*s, *e), c.green, c);
        }

        self.draw_section_hdr(pm, 60.0, 412.0, "HARDWARE & SHELL", c.lavender, c);
        self.draw_pill(pm, 58.0, 440.0, 174.0, 68.0, if lp.keyboard.fn_lock { "Fn-Lock: ON" } else { "Fn-Lock: OFF" }, lp.keyboard.fn_lock, self.hover_hit == HubHit::ToggleFnLock, c.accent_mint, c);
        self.draw_pill(pm, 244.0, 440.0, 174.0, 68.0, if lp.webcam.enabled { "Webcam: ON" } else { "Webcam: OFF" }, lp.webcam.enabled, self.hover_hit == HubHit::ToggleWebcam, c.pink, c);
        self.draw_pill(pm, 58.0, 524.0, 174.0, 68.0, "Theme Sync", false, self.hover_hit == HubHit::ThemeSync, c.yellow, c);
        self.draw_pill(pm, 244.0, 524.0, 174.0, 68.0, "Toggle Dock", false, self.hover_hit == HubHit::ToggleDock, c.accent_alt, c);

        // Center Column: Keyboard RGB Studio + Shortcuts
        self.draw_section_hdr(pm, 434.0, 98.0, "KEYBOARD RGB STUDIO", c.lavender, c);
        let swatches_r1 = [
            ("Match", Color::from_rgba8(pr, pg, pb, 255), lp.keyboard.brightness > 0 && lp.keyboard.red == i64::from(pr)),
            ("Cyan", Color::from_rgba8(60, 220, 210, 255), lp.keyboard.brightness > 0 && lp.keyboard.red == 60),
            ("Violet", Color::from_rgba8(150, 80, 245, 255), lp.keyboard.brightness > 0 && lp.keyboard.red == 150),
            ("Crimson", Color::from_rgba8(240, 56, 92, 255), lp.keyboard.brightness > 0 && lp.keyboard.red == 240),
        ];
        for (i, (lbl, col, act)) in swatches_r1.iter().enumerate() {
            let x = 432.0 + (i as f32) * 94.0;
            self.draw_pill(pm, x, 128.0, 86.0, 62.0, lbl, *act, false, *col, c);
        }
        let swatches_r2 = [
            ("Amber", Color::from_rgba8(255, 196, 70, 255), lp.keyboard.brightness > 0 && lp.keyboard.red == 255),
            ("Mint", Color::from_rgba8(100, 235, 170, 255), lp.keyboard.brightness > 0 && lp.keyboard.red == 100),
            ("White", Color::from_rgba8(245, 248, 255, 255), lp.keyboard.brightness > 0 && lp.keyboard.red == 245),
            ("Off", c.surface_divider, lp.keyboard.brightness == 0),
        ];
        for (i, (lbl, col, act)) in swatches_r2.iter().enumerate() {
            let x = 432.0 + (i as f32) * 94.0;
            self.draw_pill(pm, x, 202.0, 86.0, 62.0, lbl, *act, false, *col, c);
        }

        let kbd_pct = ((lp.keyboard.brightness.clamp(0, 255) as f32 / 255.0) * 100.0).round() as u8;
        draw_sekai_card(pm, 432.0, 284.0, 372.0, 72.0, 22.0, c);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, &format!("KBD {kbd_pct}%"), 444.0, 311.0, 86.0, 22.0, 12.8, 17.0, true, Align::Left, c.ink_text);
        draw_slanted_gauge(pm, 534.0, 308.0, 254.0, 24.0, kbd_pct as f32 / 100.0, c.lavender, c);

        self.draw_section_hdr(pm, 434.0, 412.0, "QUICK PANELS", c.yellow, c);
        self.draw_pill(pm, 432.0, 440.0, 181.0, 68.0, "Power Deck", false, self.hover_hit == HubHit::OpenPowerMenu, c.coral, c);
        self.draw_pill(pm, 623.0, 440.0, 181.0, 68.0, "MC Tablet", false, self.hover_hit == HubHit::OpenMcTablet, c.accent_mint, c);
        self.draw_pill(pm, 432.0, 524.0, 181.0, 68.0, "Lock Screen", false, self.hover_hit == HubHit::RunCommand("lock"), c.accent_alt, c);
        self.draw_pill(pm, 623.0, 524.0, 181.0, 68.0, "Sys Monitor", false, self.hover_hit == HubHit::RunCommand("monitor"), c.green, c);

        // Right Column: Live Armoury Hardware Telemetry
        draw_sekai_card(pm, 818.0, 94.0, 356.0, 514.0, 24.0, c);
        self.draw_section_hdr(pm, 836.0, 110.0, "ARMOURY TELEMETRY", c.coral, c);

        let tel = &lp.telemetry;
        let cpu_pri = if tel.cpu_power_w >= 0.0 {
            format!("{}°C  ·  {:.1}W  ·  {}%", tel.cpu_temp, tel.cpu_power_w, data.extras.cpu_pct)
        } else {
            format!("{}°C  ·  {}% Load", tel.cpu_temp, data.extras.cpu_pct)
        };
        let cpu_sub = if tel.cpu_fan >= 0 {
            format!("Fan: {}%  ·  Max {:.1} GHz", tel.cpu_fan, lp.cpu_max_ghz)
        } else {
            format!("Profile: {}  ·  Max {:.1} GHz", lp.mode, lp.cpu_max_ghz)
        };
        self.draw_telemetry_block(
            pm,
            834.0,
            142.0,
            "CPU",
            &cpu_pri,
            &cpu_sub,
            data.extras.cpu_pct as f32 / 100.0,
            c.accent_mint,
            c,
        );
        let gpu_pri = if tel.gpu_power_w >= 0.0 && tel.gpu_clock_mhz >= 0 {
            format!("{}°C  ·  {:.1}W  ·  {} MHz", tel.gpu_temp, tel.gpu_power_w, tel.gpu_clock_mhz)
        } else if tel.gpu_clock_mhz >= 0 {
            format!("{}°C  ·  {} MHz", tel.gpu_temp, tel.gpu_clock_mhz)
        } else {
            format!("{}°C  ·  Thermal Active", tel.gpu_temp)
        };
        let gpu_sub = if tel.gpu_fan >= 0 && tel.gpu_max_w >= 0 {
            format!("Fan: {}%  ·  TDP {}W", tel.gpu_fan, tel.gpu_max_w)
        } else if tel.gpu_fan >= 0 {
            format!("Fan: {}%", tel.gpu_fan)
        } else {
            format!("Fan Mode: {}", lp.fan_mode)
        };
        self.draw_telemetry_block(
            pm,
            834.0,
            258.0,
            "GPU",
            &gpu_pri,
            &gpu_sub,
            (tel.gpu_temp as f32 / 95.0).clamp(0.0, 1.0),
            c.pink,
            c,
        );
        self.draw_telemetry_block(
            pm,
            834.0,
            374.0,
            "MEMORY",
            &format!("{:.1} / {:.1} GB  ({}%)", data.extras.mem_used_gb, data.extras.mem_total_gb, data.extras.ram_pct),
            "System RAM usage",
            data.extras.ram_pct as f32 / 100.0,
            c.accent_alt,
            c,
        );
        self.draw_telemetry_block(
            pm,
            834.0,
            490.0,
            "BATTERY",
            &format!("{}%  ·  {}", lp.power_supply.battery_capacity, if lp.power_supply.ac_online { "AC Charging" } else { "Discharging" }),
            &format!("Guard {}-{}%  ·  Profile {}", lp.battery.charge_start, lp.battery.charge_end, lp.mode),
            lp.power_supply.battery_capacity.clamp(0, 100) as f32 / 100.0,
            c.green,
            c,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_telemetry_block(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        title: &str,
        primary: &str,
        sub: &str,
        frac: f32,
        accent: Color,
        c: SkiaSekai,
    ) {
        fill_rounded_rect(pm, x, y, 324.0, 102.0, 18.0, c.chip_fill);
        stroke_rounded_rect(pm, x, y, 324.0, 102.0, 18.0, 1.5, c.surface_divider);
        draw_diamond(pm, x + 16.0, y + 20.0, 4.5, accent, None);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, title, x + 28.0, y + 11.0, 90.0, 18.0, 12.5, 16.0, true, Align::Left, c.ink_sub_text);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, primary, x + 14.0, y + 32.0, 296.0, 22.0, 14.8, 18.0, true, Align::Left, c.ink_text);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, sub, x + 14.0, y + 54.0, 296.0, 18.0, 12.0, 15.0, false, Align::Left, c.ink_sub_text);
        draw_slanted_gauge(pm, x + 14.0, y + 74.0, 296.0, 18.0, frac, accent, c);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle_tile(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        glyph: &str,
        title: &str,
        sub: &str,
        active: bool,
        hovered: bool,
        accent: Color,
        c: SkiaSekai,
    ) {
        let accent_use = if hovered && !active {
            skia_mix(accent, Color::WHITE, 0.16)
        } else {
            accent
        };
        draw_sekai_pill(pm, x, y, w, h, 18.0, active, hovered, accent_use, c);
        let tc = if active { c.on_accent_text } else { c.ink_text };
        let sub_tc = if active {
            TextColor::rgba(c.on_accent_text.r(), c.on_accent_text.g(), c.on_accent_text.b(), 205)
        } else {
            c.ink_sub_text
        };
        draw_icon_into(
            &mut self.font_system,
            &mut self.swash_cache,
            pm,
            glyph,
            x,
            y + 10.0,
            w,
            26.0,
            23.0,
            tc,
        );
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, title, x + 4.0, y + 40.0, w - 8.0, 18.0, 13.0, 16.0, true, Align::Center, tc);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, sub, x + 4.0, y + 58.0, w - 8.0, 16.0, 11.0, 14.0, false, Align::Center, sub_tc);
    }

    fn draw_section_hdr(&mut self, pm: &mut Pixmap, x: f32, y: f32, label: &str, dot_col: Color, c: SkiaSekai) {
        draw_diamond(pm, x + 6.0, y + 9.0, 4.8, dot_col, None);
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            pm,
            label,
            x + 17.0,
            y,
            300.0,
            20.0,
            12.8,
            16.0,
            true,
            Align::Left,
            c.ink_sub_text,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        hovered: bool,
        accent: Color,
        c: SkiaSekai,
    ) {
        let accent_use = if hovered && !active {
            skia_mix(accent, Color::WHITE, 0.15)
        } else {
            accent
        };
        draw_sekai_pill(pm, x, y, w, h, 16.0, active, hovered, accent_use, c);
        let tc = if active { c.on_accent_text } else { c.ink_text };
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            pm,
            label,
            x + 5.0,
            y + (h - 18.0) * 0.5,
            w - 10.0,
            22.0,
            14.2,
            17.0,
            true,
            Align::Center,
            tc,
        );
    }

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        cache: &'a canvas::Cache,
    ) -> Element<'a, PhoneUiEvent> {
        let chassis = Canvas::new(PhoneChassisCanvas {
            orientation: PhoneOrientation::Landscape,
            pose: self.render_pose,
            x_shift: self.x_shift,
            y_lift: self.y_lift,
            peek_fraction: 0.90,
            center_vertical: false,
            moving: self.has_active_animation(),
            palette,
            cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let screen = Shader::new(PhoneScreenShader {
            orientation: PhoneOrientation::Landscape,
            pose: self.render_pose,
            x_shift: self.x_shift,
            y_lift: self.y_lift,
            peek_fraction: 0.90,
            center_vertical: false,
            tex_gen: self.tex_gen,
            pixels: Arc::clone(&self.frame_pixels),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        stack![chassis, screen].into()
    }
}

trait SkiaAccentTextExt {
    fn accent_mint_text(&self, c: SkiaSekai) -> TextColor;
}

impl SkiaAccentTextExt for SkiaSekai {
    fn accent_mint_text(&self, c: SkiaSekai) -> TextColor {
        TextColor::rgba(
            (c.accent_mint.red() * 255.0).round() as u8,
            (c.accent_mint.green() * 255.0).round() as u8,
            (c.accent_mint.blue() * 255.0).round() as u8,
            255,
        )
    }
}

fn trim_chars(s: &str, max: usize) -> String {
    // Strip color-emoji & variation selectors that lack glyphs in Google Sans Flex (prevents tofu boxes).
    let clean: String = s
        .chars()
        .filter(|&ch| {
            !matches!(
                ch as u32,
                0xFE00..=0xFE0F
                    | 0x200D
                    | 0x2600..=0x27BF
                    | 0x1F000..=0x1FFFF
            )
        })
        .collect();
    let trimmed = clean.trim();
    if trimmed.chars().count() <= max {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_data<'a>(
        palette: &'a ThemePalette,
        laptop: &'a LaptopStatus,
        niri: &'a NiriSnapshot,
        extras: &'a DesktopExtras,
        audio: &'a AudioSnapshot,
        sysctl: &'a SystemControlSnapshot,
        notifs: &'a NotificationSnapshot,
    ) -> HubData<'a> {
        HubData {
            palette,
            laptop,
            niri,
            extras,
            audio,
            sysctl,
            notifs,
        }
    }

    #[test]
    fn hit_tests_header_tabs_and_quick_toggles() {
        let palette = ThemePalette::default();
        let laptop = LaptopStatus::default();
        let niri = NiriSnapshot::default();
        let extras = DesktopExtras::default();
        let audio = AudioSnapshot::default();
        let sysctl = SystemControlSnapshot::default();
        let notifs = NotificationSnapshot::default();
        let d = dummy_data(&palette, &laptop, &niri, &extras, &audio, &sysctl, &notifs);
        let mut hub = HubPhoneState::new(d, true);

        assert_eq!(hub.hit_test(d, 680.0, 46.0), HubHit::SelectTab(HubTab::Quick));
        assert_eq!(hub.hit_test(d, 760.0, 46.0), HubHit::SelectTab(HubTab::Audio));
        assert_eq!(hub.hit_test(d, 850.0, 46.0), HubHit::SelectTab(HubTab::Net));
        assert_eq!(hub.hit_test(d, 940.0, 46.0), HubHit::SelectTab(HubTab::Power));

        assert_eq!(hub.hit_test(d, 90.0, 150.0), HubHit::ToggleWifi);
        assert_eq!(hub.hit_test(d, 370.0, 150.0), HubHit::ToggleCaffeine);
        assert_eq!(hub.hit_test(d, 190.0, 240.0), HubHit::ToggleDspBypass);

        hub.set_tab(HubTab::Net, d);
        assert_eq!(hub.hit_test(d, 900.0, 200.0), HubHit::SetNightLight(true, 3400));
        assert_eq!(hub.hit_test(d, 950.0, 470.0), HubHit::ToggleCaffeine);

        hub.set_tab(HubTab::Power, d);
        assert_eq!(hub.hit_test(d, 110.0, 145.0), HubHit::PowerMode("performance".into()));
        assert_eq!(hub.hit_test(d, 300.0, 470.0), HubHit::ToggleWebcam);
    }
}
