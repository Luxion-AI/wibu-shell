//! Landscape 2.5D ROG Phone 9 Control Hub ("Armoury Crate" style horizontal side phone).

use crate::config::local_hm_and_date;
use crate::desktop_info::DesktopExtras;
use crate::phone_math::{PhoneOrientation, PhonePose};
use crate::phone_renderer::{PhoneChassisCanvas, PhoneScreenShader, PhoneUiEvent};
use crate::phone_screen::{
    color_from_hex, draw_text_into, fill_rounded_rect, init_font_system, stroke_rounded_rect,
    text_color_from_hex,
};
use crate::theme::hex_rgb;
use cosmic_text::{Align, Color as TextColor, FontSystem, SwashCache};
use iced::widget::canvas::{self, Canvas};
use iced::widget::{Shader, stack};
use iced::{Element, Length};
use std::sync::Arc;
use std::time::Instant;
use tiny_skia::{Color, Pixmap};
use wibu_proto::{LaptopStatus, NiriSnapshot, ThemePalette};

const LAND_W: u32 = 1214;
const LAND_H: u32 = 654;
const HUB_YAW: f32 = 18.0;
const HUB_PITCH: f32 = 12.0;
const OPEN_SECS: f32 = 0.48;
const CLOSE_SECS: f32 = 0.34;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubHit {
    None,
    OpenLauncher,
    OpenPowerMenu,
    PowerMode(String),
    FanMode(String),
    SetBrightness(u8),
    SetVolume(u8),
    ToggleMute,
    MediaToggle,
    KbdRgb(u8, u8, u8, u8),
    ToggleFnLock,
    SetCharge(u8, u8),
    RunCommand(&'static str),
    FocusWorkspace(u64),
    FocusWindow(u64),
}

pub struct HubPhoneState {
    font_system: FontSystem,
    swash_cache: SwashCache,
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
}

impl HubPhoneState {
    pub fn new(
        palette: &ThemePalette,
        laptop: &LaptopStatus,
        niri: &NiriSnapshot,
        extras: &DesktopExtras,
        flat: bool,
    ) -> Self {
        let base_pose = if flat {
            PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 }
        } else {
            PhonePose { yaw: HUB_YAW, pitch: HUB_PITCH, roll: 0.0 }
        };
        let mut st = Self {
            font_system: init_font_system(),
            swash_cache: SwashCache::new(),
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
        };
        st.redraw(palette, laptop, niri, extras);
        st
    }

    pub fn start_open_animation(
        &mut self,
        palette: &ThemePalette,
        laptop: &LaptopStatus,
        niri: &NiriSnapshot,
        extras: &DesktopExtras,
        surface_ready: bool,
    ) {
        self.close_started = None;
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
        self.redraw(palette, laptop, niri, extras);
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

    pub fn hit_test(palette: &ThemePalette, niri: &NiriSnapshot, fx: f32, fy: f32) -> HubHit {
        let (pr, pg, pb) = hex_rgb(&palette.primary);

        // Header quick buttons
        if (988.0..=1070.0).contains(&fx) && (26.0..=72.0).contains(&fy) {
            return HubHit::OpenLauncher;
        }
        if (1080.0..=1168.0).contains(&fx) && (26.0..=72.0).contains(&fy) {
            return HubHit::OpenPowerMenu;
        }

        // Left column: x = 62..414
        if (62.0..=414.0).contains(&fx) {
            // Power profile row (y: 122..182)
            if (122.0..=182.0).contains(&fy) {
                let modes = ["performance", "balanced", "battery"];
                let col = ((fx - 62.0) / 119.0) as usize;
                if let Some(m) = modes.get(col) {
                    return HubHit::PowerMode((*m).to_string());
                }
            }
            // Fan curve row (y: 234..290)
            if (234.0..=290.0).contains(&fy) {
                let fans = ["quiet", "balanced", "silent", "max"];
                let col = ((fx - 62.0) / 89.5) as usize;
                if let Some(f) = fans.get(col) {
                    return HubHit::FanMode((*f).to_string());
                }
            }
            // Charge guard row (y: 344..398)
            if (344.0..=398.0).contains(&fy) {
                let pairs = [(40, 80), (60, 90), (50, 100)];
                let col = ((fx - 62.0) / 119.0) as usize;
                if let Some(&(s, e)) = pairs.get(col) {
                    return HubHit::SetCharge(s, e);
                }
            }
            // Media play/pause button in bottom-left card (y: 526..590)
            if (322.0..=400.0).contains(&fx) && (534.0..=590.0).contains(&fy) {
                return HubHit::MediaToggle;
            }
        }

        // Center column: x = 432..804
        if (432.0..=804.0).contains(&fx) {
            // Brightness slider (y: 108..178, track x: 520..784)
            if (108.0..=178.0).contains(&fy) && (512.0..=792.0).contains(&fx) {
                let frac = ((fx - 520.0) / 264.0).clamp(0.0, 1.0);
                let pct = (10.0 + frac * 90.0).round() as u8;
                return HubHit::SetBrightness(pct.clamp(5, 100));
            }
            // Volume slider (y: 196..266, mute button x: 448..510, track x: 520..784)
            if (196.0..=266.0).contains(&fy) {
                if (442.0..=512.0).contains(&fx) {
                    return HubHit::ToggleMute;
                }
                if (512.0..=792.0).contains(&fx) {
                    let frac = ((fx - 520.0) / 264.0).clamp(0.0, 1.0);
                    let pct = (frac * 100.0).round() as u8;
                    return HubHit::SetVolume(pct);
                }
            }
            // Keyboard RGB (y: 318..380, 5 tiles)
            if (318.0..=380.0).contains(&fy) {
                let col = ((fx - 432.0) / 75.5) as usize;
                return match col {
                    0 => HubHit::KbdRgb(255, pr, pg, pb),
                    1 => HubHit::KbdRgb(255, 60, 220, 210),
                    2 => HubHit::KbdRgb(255, 145, 70, 240),
                    3 => HubHit::KbdRgb(0, pr, pg, pb),
                    4 => HubHit::ToggleFnLock,
                    _ => HubHit::None,
                };
            }
            // Quick actions row (y: 448..514, 4 tiles)
            if (448.0..=514.0).contains(&fy) {
                let col = ((fx - 432.0) / 94.0) as usize;
                return match col {
                    0 => HubHit::RunCommand("screenshot"),
                    1 => HubHit::RunCommand("picker"),
                    2 => HubHit::RunCommand("overview"),
                    3 => HubHit::RunCommand("wallpapers"),
                    _ => HubHit::None,
                };
            }
            // Second utility row (y: 530..596)
            if (530.0..=596.0).contains(&fy) {
                let col = ((fx - 432.0) / 188.0) as usize;
                return match col {
                    0 => HubHit::RunCommand("lock"),
                    1 => HubHit::RunCommand("monitor"),
                    _ => HubHit::None,
                };
            }
        }

        // Right column: x = 822..1168 (Niri Workspaces & Windows)
        if (822.0..=1168.0).contains(&fx) {
            if (130.0..=182.0).contains(&fy) {
                let mut wx = 838.0;
                for ws in niri.workspaces.iter().take(6) {
                    if fx >= wx && fx <= wx + 46.0 {
                        return HubHit::FocusWorkspace(ws.id);
                    }
                    wx += 52.0;
                }
            }
            if (202.0..=576.0).contains(&fy) {
                let row = ((fy - 202.0) / 62.0) as usize;
                if let Some(w) = niri.windows.get(row) {
                    return HubHit::FocusWindow(w.id);
                }
            }
        }

        HubHit::None
    }

    pub fn handle_hover(
        &mut self,
        face: Option<(f32, f32)>,
        palette: &ThemePalette,
        laptop: &LaptopStatus,
        niri: &NiriSnapshot,
        extras: &DesktopExtras,
    ) {
        let next = match face {
            Some((fx, fy)) => Self::hit_test(palette, niri, fx, fy),
            None => HubHit::None,
        };
        if next != self.hover_hit {
            self.hover_hit = next;
            self.redraw(palette, laptop, niri, extras);
        }
    }

    pub fn redraw(
        &mut self,
        palette: &ThemePalette,
        laptop: &LaptopStatus,
        niri: &NiriSnapshot,
        extras: &DesktopExtras,
    ) {
        let mut pm = Pixmap::new(LAND_W, LAND_H).expect("1214x654 pixmap");
        let surf = color_from_hex(&palette.light_surface, (245, 250, 248), 255);
        let surf_var = color_from_hex(&palette.light_surface_var, (226, 240, 237), 255);
        let border = color_from_hex(&palette.sticker_border, (0, 80, 79), 255);
        let shadow = color_from_hex(&palette.sticker_shadow, (0, 62, 61), 255);
        let mint = color_from_hex(&palette.primary, (128, 213, 211), 255);
        let blue = color_from_hex(&palette.tertiary, (167, 212, 245), 255);
        let rose = Color::from_rgba8(244, 63, 94, 255);
        let ink = text_color_from_hex(&palette.sticker_border, (0, 80, 79), 255);
        let muted = text_color_from_hex(&palette.sticker_border, (0, 80, 79), 165);
        let (pr, pg, pb) = hex_rgb(&palette.primary);

        pm.fill(surf);

        // Top Header Strip (x: 62..1168, clears left camera punch-hole!)
        let (hm, date) = local_hm_and_date();
        fill_rounded_rect(&mut pm, 65.0, 29.0, 326.0, 46.0, 23.0, shadow);
        fill_rounded_rect(&mut pm, 62.0, 26.0, 326.0, 46.0, 23.0, mint);
        stroke_rounded_rect(&mut pm, 62.0, 26.0, 326.0, 46.0, 23.0, 2.5, border);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "WIBU ARMOURY HUB", 80.0, 37.0, 290.0, 26.0, 18.0, 22.0, true, Align::Left, ink);

        let stats = format!(
            "{hm} · {date}  |  CPU {}°C  GPU {}°C  BAT {}%",
            laptop.telemetry.cpu_temp, laptop.telemetry.gpu_temp, laptop.power_supply.battery_capacity
        );
        fill_rounded_rect(&mut pm, 404.0, 26.0, 568.0, 46.0, 23.0, Color::WHITE);
        stroke_rounded_rect(&mut pm, 404.0, 26.0, 568.0, 46.0, 23.0, 2.2, border);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, &stats, 420.0, 38.0, 536.0, 24.0, 15.5, 20.0, true, Align::Center, ink);

        self.draw_pill(&mut pm, 988.0, 26.0, 82.0, 46.0, "Apps", self.hover_hit == HubHit::OpenLauncher, false, mint, Color::WHITE, border, shadow, ink);
        self.draw_pill(&mut pm, 1080.0, 26.0, 88.0, 46.0, "Power", self.hover_hit == HubHit::OpenPowerMenu, false, Color::from_rgba8(253, 216, 230, 255), Color::WHITE, border, shadow, ink);

        // === LEFT COLUMN (x: 62..414): Power, Fan, Charge Guard, Connectivity/Media ===
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "POWER PROFILE", 66.0, 96.0, 280.0, 20.0, 13.5, 16.0, true, Align::Left, muted);
        for (i, (id, lbl)) in [("performance", "Perf"), ("balanced", "Balanced"), ("battery", "Battery")].iter().enumerate() {
            let x = 62.0 + (i as f32) * 119.0;
            let active = laptop.mode == *id;
            let hov = matches!(&self.hover_hit, HubHit::PowerMode(m) if m == id);
            self.draw_pill(&mut pm, x, 122.0, 111.0, 60.0, lbl, active, hov, mint, Color::WHITE, border, shadow, ink);
        }

        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "FAN CURVE", 66.0, 208.0, 280.0, 20.0, 13.5, 16.0, true, Align::Left, muted);
        for (i, (id, lbl)) in [("quiet", "Quiet"), ("balanced", "Auto"), ("silent", "Silent"), ("max", "Max")].iter().enumerate() {
            let x = 62.0 + (i as f32) * 89.5;
            let active = laptop.fan_mode == *id;
            let hov = matches!(&self.hover_hit, HubHit::FanMode(f) if f == id);
            self.draw_pill(&mut pm, x, 234.0, 83.5, 56.0, lbl, active, hov, blue, surf_var, border, shadow, ink);
        }

        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "BATTERY CHARGE GUARD", 66.0, 318.0, 320.0, 20.0, 13.5, 16.0, true, Align::Left, muted);
        let charges: [(u8, u8, &str); 3] = [(40, 80, "40-80%"), (60, 90, "60-90%"), (50, 100, "50-100%")];
        for (i, (s, e, lbl)) in charges.iter().enumerate() {
            let x = 62.0 + (i as f32) * 119.0;
            let active = laptop.battery.charge_start == i64::from(*s) && laptop.battery.charge_end == i64::from(*e);
            let hov = self.hover_hit == HubHit::SetCharge(*s, *e);
            self.draw_pill(&mut pm, x, 344.0, 111.0, 54.0, lbl, active, hov, blue, Color::WHITE, border, shadow, ink);
        }

        // Connectivity + Media card (y: 422..608)
        fill_rounded_rect(&mut pm, 65.0, 426.0, 352.0, 182.0, 22.0, shadow);
        fill_rounded_rect(&mut pm, 62.0, 422.0, 352.0, 182.0, 22.0, Color::WHITE);
        stroke_rounded_rect(&mut pm, 62.0, 422.0, 352.0, 182.0, 22.0, 2.5, border);

        let wifi_txt = if extras.wifi_on {
            format!("Wi-Fi: {} ({}%)", extras.wifi_ssid, extras.wifi_signal)
        } else {
            "Wi-Fi: Off".into()
        };
        let bt_txt = format!(
            "Bluetooth: {}   •   Cuaca: {}",
            if extras.bt_on { "ON" } else { "OFF" },
            extras.weather_temp
        );
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "NETWORK & MEDIA", 78.0, 438.0, 300.0, 20.0, 13.0, 16.0, true, Align::Left, muted);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, &wifi_txt, 78.0, 464.0, 320.0, 24.0, 16.0, 20.0, true, Align::Left, ink);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, &bt_txt, 78.0, 492.0, 320.0, 24.0, 14.5, 20.0, false, Align::Left, ink);

        let track_line = if extras.media_title.is_empty() {
            "Tidak ada media aktif".to_string()
        } else {
            let cut: String = extras.media_title.chars().take(24).collect();
            if extras.media_title.chars().count() > 24 { format!("{cut}…") } else { cut }
        };
        fill_rounded_rect(&mut pm, 76.0, 534.0, 238.0, 54.0, 16.0, surf_var);
        stroke_rounded_rect(&mut pm, 76.0, 534.0, 238.0, 54.0, 16.0, 1.8, border);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, &track_line, 88.0, 550.0, 214.0, 24.0, 14.5, 18.0, true, Align::Left, ink);
        let pp_lbl = if extras.media_playing { "Pause" } else { "Play" };
        self.draw_pill(&mut pm, 322.0, 534.0, 78.0, 54.0, pp_lbl, extras.media_playing, self.hover_hit == HubHit::MediaToggle, mint, surf_var, border, shadow, ink);

        // === CENTER COLUMN (x: 432..804): Sliders, KBD RGB, Quick Tools ===
        self.draw_slider_card(&mut pm, 432.0, 108.0, 372.0, 70.0, &format!("BRI {}%", laptop.backlight.percent), ((laptop.backlight.percent as f32) - 10.0) / 90.0, mint, surf_var, border, shadow, ink, false);

        let vol_lbl = if extras.volume_muted { "MUTE".into() } else { format!("{}%", extras.volume_pct) };
        fill_rounded_rect(&mut pm, 435.0, 200.0, 372.0, 70.0, 22.0, shadow);
        fill_rounded_rect(&mut pm, 432.0, 196.0, 372.0, 70.0, 22.0, Color::WHITE);
        stroke_rounded_rect(&mut pm, 432.0, 196.0, 372.0, 70.0, 22.0, 2.5, border);
        self.draw_pill(&mut pm, 444.0, 208.0, 68.0, 46.0, &vol_lbl, extras.volume_muted, self.hover_hit == HubHit::ToggleMute, rose, surf_var, border, shadow, ink);
        self.draw_track(&mut pm, 520.0, 219.0, 264.0, 24.0, (extras.volume_pct as f32) / 100.0, blue, surf_var, border);

        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "KEYBOARD RGB & FNLOCK", 436.0, 292.0, 320.0, 20.0, 13.5, 16.0, true, Align::Left, muted);
        let kbd_defs = [
            ("Match", laptop.keyboard.brightness > 0 && laptop.keyboard.red == i64::from(pr), matches!(self.hover_hit, HubHit::KbdRgb(b, r, _, _) if b > 0 && r == pr), Color::from_rgba8(pr, pg, pb, 255)),
            ("Cyan", laptop.keyboard.brightness > 0 && laptop.keyboard.green > 190 && laptop.keyboard.blue > 190, matches!(self.hover_hit, HubHit::KbdRgb(_, 60, _, _)), Color::from_rgba8(60, 220, 210, 255)),
            ("Violet", laptop.keyboard.brightness > 0 && laptop.keyboard.blue > 200 && laptop.keyboard.red > 110, matches!(self.hover_hit, HubHit::KbdRgb(_, 145, _, _)), Color::from_rgba8(145, 70, 240, 255)),
            ("Off", laptop.keyboard.brightness == 0, matches!(self.hover_hit, HubHit::KbdRgb(0, _, _, _)), surf_var),
            (if laptop.keyboard.fn_lock { "Fn ON" } else { "Fn" }, laptop.keyboard.fn_lock, self.hover_hit == HubHit::ToggleFnLock, mint),
        ];
        for (i, (lbl, active, hov, col)) in kbd_defs.iter().enumerate() {
            let x = 432.0 + (i as f32) * 75.5;
            self.draw_pill(&mut pm, x, 318.0, 70.0, 62.0, lbl, *active, *hov, *col, Color::WHITE, border, shadow, ink);
        }

        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "QUICK ACTIONS", 436.0, 422.0, 280.0, 20.0, 13.5, 16.0, true, Align::Left, muted);
        for (i, (cmd, lbl)) in [("screenshot", "Snip"), ("picker", "Pick"), ("overview", "View"), ("wallpapers", "Wall")].iter().enumerate() {
            let x = 432.0 + (i as f32) * 94.0;
            let hov = self.hover_hit == HubHit::RunCommand(cmd);
            self.draw_pill(&mut pm, x, 448.0, 86.0, 64.0, lbl, false, hov, mint, Color::WHITE, border, shadow, ink);
        }
        self.draw_pill(&mut pm, 432.0, 530.0, 180.0, 62.0, "Lock Screen", false, self.hover_hit == HubHit::RunCommand("lock"), blue, Color::WHITE, border, shadow, ink);
        self.draw_pill(&mut pm, 620.0, 530.0, 184.0, 62.0, "Sys Monitor", false, self.hover_hit == HubHit::RunCommand("monitor"), mint, Color::WHITE, border, shadow, ink);

        // === RIGHT COLUMN (x: 822..1168): Niri Workspaces & Windows ===
        fill_rounded_rect(&mut pm, 825.0, 100.0, 346.0, 508.0, 24.0, shadow);
        fill_rounded_rect(&mut pm, 822.0, 96.0, 346.0, 508.0, 24.0, Color::WHITE);
        stroke_rounded_rect(&mut pm, 822.0, 96.0, 346.0, 508.0, 24.0, 2.5, border);

        let out_name = niri.focused_output.as_deref().unwrap_or("eDP-1");
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, &format!("NIRI · {out_name}"), 840.0, 108.0, 300.0, 20.0, 13.5, 16.0, true, Align::Left, muted);

        let mut wx = 838.0;
        for ws in niri.workspaces.iter().take(6) {
            let active = ws.is_focused || ws.is_active;
            let occupied = niri.windows.iter().any(|w| w.workspace_id == Some(ws.id));
            let hov = self.hover_hit == HubHit::FocusWorkspace(ws.id);
            let bg = if active { Color::from_rgba8(253, 216, 230, 255) } else if occupied || hov { mint } else { surf_var };
            fill_rounded_rect(&mut pm, wx, 134.0, 46.0, 46.0, 23.0, bg);
            stroke_rounded_rect(&mut pm, wx, 134.0, 46.0, 46.0, 23.0, if active { 3.0 } else { 2.0 }, if active { rose } else { border });
            let lbl = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
            draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, &lbl, wx, 145.0, 46.0, 26.0, 17.5, 22.0, true, Align::Center, ink);
            wx += 52.0;
        }

        for (i, w) in niri.windows.iter().take(6).enumerate() {
            let wy = 202.0 + (i as f32) * 62.0;
            let hov = self.hover_hit == HubHit::FocusWindow(w.id);
            let bg = if w.is_focused { mint } else if hov { surf_var } else { surf };
            fill_rounded_rect(&mut pm, 838.0, wy, 314.0, 52.0, 15.0, bg);
            stroke_rounded_rect(&mut pm, 838.0, wy, 314.0, 52.0, 15.0, if w.is_focused { 2.6 } else { 1.8 }, border);

            let app = w.app_id.as_deref().unwrap_or("window");
            let title = w.title.as_deref().unwrap_or("");
            let line = format!("{app} · {title}");
            let trimmed: String = if line.chars().count() > 28 {
                let mut s: String = line.chars().take(27).collect();
                s.push('…');
                s
            } else {
                line
            };
            draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, &trimmed, 852.0, wy + 15.0, 286.0, 24.0, 14.5, 19.0, w.is_focused, Align::Left, ink);
        }

        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "Alt+←→↑↓ tilt · 0 reset · Esc tutup", 822.0, 578.0, 346.0, 22.0, 12.5, 16.0, false, Align::Center, muted);

        self.frame_pixels = Arc::new(pm.take());
        self.tex_gen = self.tex_gen.wrapping_add(1);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slider_card(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        frac: f32,
        fill_col: Color,
        surf_var: Color,
        border: Color,
        shadow: Color,
        ink: TextColor,
        _alt: bool,
    ) {
        fill_rounded_rect(pm, x + 3.0, y + 4.0, w, h, 22.0, shadow);
        fill_rounded_rect(pm, x, y, w, h, 22.0, Color::WHITE);
        stroke_rounded_rect(pm, x, y, w, h, 22.0, 2.5, border);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, label, x + 14.0, y + 23.0, 72.0, 24.0, 14.5, 18.0, true, Align::Left, ink);
        self.draw_track(pm, x + 88.0, y + 23.0, w - 108.0, 24.0, frac, fill_col, surf_var, border);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_track(&self, pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, frac: f32, fill_col: Color, track_col: Color, border: Color) {
        fill_rounded_rect(pm, x, y, w, h, h * 0.5, track_col);
        stroke_rounded_rect(pm, x, y, w, h, h * 0.5, 2.0, border);
        let fill_w = (frac.clamp(0.05, 1.0) * w).max(h);
        fill_rounded_rect(pm, x, y, fill_w, h, h * 0.5, fill_col);
        stroke_rounded_rect(pm, x, y, fill_w, h, h * 0.5, 2.0, border);
        let kx = x + fill_w - (h + 8.0) * 0.5;
        fill_rounded_rect(pm, kx, y - 4.0, h + 8.0, h + 8.0, (h + 8.0) * 0.5, Color::WHITE);
        stroke_rounded_rect(pm, kx, y - 4.0, h + 8.0, h + 8.0, (h + 8.0) * 0.5, 2.6, border);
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
        active_col: Color,
        idle_col: Color,
        border: Color,
        shadow: Color,
        ink: TextColor,
    ) {
        if active || hovered {
            fill_rounded_rect(pm, x + 3.0, y + 4.0, w, h, 18.0, shadow);
        } else if let Some(soft) = Color::from_rgba(shadow.red(), shadow.green(), shadow.blue(), 0.4) {
            fill_rounded_rect(pm, x + 2.0, y + 3.0, w, h, 18.0, soft);
        }
        let bg = if active {
            active_col
        } else if hovered {
            Color::from_rgba(active_col.red(), active_col.green(), active_col.blue(), 0.42).unwrap_or(idle_col)
        } else {
            idle_col
        };
        fill_rounded_rect(pm, x, y, w, h, 18.0, bg);
        stroke_rounded_rect(pm, x, y, w, h, 18.0, if active { 2.9 } else { 2.0 }, border);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, pm, label, x + 4.0, y + (h - 20.0) * 0.5, w - 8.0, 24.0, 15.0, 18.0, true, Align::Center, ink);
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
