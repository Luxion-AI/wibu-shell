use crate::config::local_hm_and_date;
use crate::phone_math::{DEFAULT_PITCH, DEFAULT_YAW, PhonePose};
use crate::phone_renderer::{PhoneChassisCanvas, PhoneScreenShader, PhoneUiEvent};
use crate::phone_screen::{
    SCREEN_H, SCREEN_W, color_from_hex, draw_text_into, fill_rounded_rect, init_font_system,
    stroke_rounded_rect, text_color_from_hex,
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

const OPEN_ANIM_SECS: f32 = 0.44;
const CLOSE_ANIM_SECS: f32 = 0.21;
const ENTER_LIFT_PX: f32 = 420.0;
const EXIT_DROP_PX: f32 = 450.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubHit {
    None,
    OpenLauncher,
    OpenPowerMenu,
    PowerMode(String),
    FanMode(String),
    SetBrightness(u8),
    KbdRgb(u8, u8, u8, u8),
    ToggleFnLock,
    SetCharge(u8, u8),
    FocusWorkspace(u64),
    FocusWindow(u64),
}

pub struct HubPhoneState {
    font_system: FontSystem,
    swash_cache: SwashCache,
    pub base_pose: PhonePose,
    pub target_pose: PhonePose,
    pub render_pose: PhonePose,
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
        flat: bool,
    ) -> Self {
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
        let mut st = Self {
            font_system: init_font_system(),
            swash_cache: SwashCache::new(),
            base_pose,
            target_pose: base_pose,
            render_pose: base_pose,
            y_lift: 0.0,
            open_pending: false,
            open_started: None,
            close_started: None,
            last_tick: Instant::now(),
            frame_pixels: Arc::new(Vec::new()),
            tex_gen: 0,
            hover_hit: HubHit::None,
        };
        st.redraw(palette, laptop, niri);
        st
    }

    pub fn start_open_animation(
        &mut self,
        palette: &ThemePalette,
        laptop: &LaptopStatus,
        niri: &NiriSnapshot,
    ) {
        self.close_started = None;
        self.open_started = None;
        self.open_pending = true;
        self.last_tick = Instant::now();
        self.y_lift = ENTER_LIFT_PX;
        self.hover_hit = HubHit::None;
        self.render_pose = PhonePose {
            yaw: self.base_pose.yaw - 15.0,
            pitch: self.base_pose.pitch + 9.0,
            roll: 9.0,
        };
        self.redraw(palette, laptop, niri);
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

        let mut finished_close = false;
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_ANIM_SECS).clamp(0.0, 1.0);
            let lift_k = 1.0 + 1.95 * (t - 1.0).powi(3) + 0.95 * (t - 1.0).powi(2);
            let tilt_k = 1.0 - (1.0 - t).powi(3);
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
            let drop_k = t * t * t;
            self.y_lift = drop_k * EXIT_DROP_PX;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw - drop_k * 10.0,
                pitch: self.base_pose.pitch + drop_k * 6.0,
                roll: drop_k * 8.0,
            };
            if t >= 1.0 {
                self.close_started = None;
                finished_close = true;
            }
        } else {
            self.y_lift = 0.0;
            self.render_pose = self.base_pose;
        }

        let still_moving = self.open_started.is_some() || self.close_started.is_some();
        let changed = (self.y_lift - prev_lift).abs() > 0.05
            || (self.render_pose.yaw - prev_pose.yaw).abs() > 0.02
            || (self.render_pose.pitch - prev_pose.pitch).abs() > 0.02
            || (self.render_pose.roll - prev_pose.roll).abs() > 0.02
            || (was_moving && !still_moving);

        (changed, finished_close)
    }

    pub fn reset_pose(&mut self) {
        self.target_pose = PhonePose {
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            roll: 0.0,
        };
    }

    pub fn hit_test(palette: &ThemePalette, niri: &NiriSnapshot, fx: f32, fy: f32) -> HubHit {
        let (pr, pg, pb) = hex_rgb(&palette.primary);

        // Banner quick buttons
        if (450.0..=524.0).contains(&fx) && (136.0..=186.0).contains(&fy) {
            return HubHit::OpenLauncher;
        }
        if (532.0..=610.0).contains(&fx) && (136.0..=186.0).contains(&fy) {
            return HubHit::OpenPowerMenu;
        }

        // Power Mode row (y: 232..298, 3 cols across 34..620)
        if (232.0..=298.0).contains(&fy) && (34.0..=620.0).contains(&fx) {
            let modes = ["performance", "balanced", "battery"];
            let col = ((fx - 34.0) / 199.0) as usize;
            if let Some(m) = modes.get(col) {
                return HubHit::PowerMode((*m).to_string());
            }
        }

        // Fan Mode row (y: 314..374, 4 cols)
        if (314.0..=374.0).contains(&fy) && (34.0..=620.0).contains(&fx) {
            let fans = ["quiet", "balanced", "silent", "max"];
            let col = ((fx - 34.0) / 149.0) as usize;
            if let Some(f) = fans.get(col) {
                return HubHit::FanMode((*f).to_string());
            }
        }

        // Brightness interactive slider pill (y: 392..462, track x: 158..598)
        if (392.0..=462.0).contains(&fy) && (150.0..=606.0).contains(&fx) {
            let frac = ((fx - 158.0) / 440.0).clamp(0.0, 1.0);
            let pct = (10.0 + frac * 90.0).round() as u8;
            return HubHit::SetBrightness(pct.clamp(5, 100));
        }

        // Keyboard RGB row (y: 482..544, 5 cols)
        if (482.0..=544.0).contains(&fy) && (34.0..=620.0).contains(&fx) {
            let col = ((fx - 34.0) / 119.0) as usize;
            return match col {
                0 => HubHit::KbdRgb(255, pr, pg, pb),
                1 => HubHit::KbdRgb(255, 60, 220, 210),
                2 => HubHit::KbdRgb(255, 145, 70, 240),
                3 => HubHit::KbdRgb(0, pr, pg, pb),
                4 => HubHit::ToggleFnLock,
                _ => HubHit::None,
            };
        }

        // Battery charge limits (y: 564..622, 3 cols)
        if (564.0..=622.0).contains(&fy) && (34.0..=620.0).contains(&fx) {
            let pairs = [(40, 80), (60, 90), (50, 100)];
            let col = ((fx - 34.0) / 199.0) as usize;
            if let Some(&(s, e)) = pairs.get(col) {
                return HubHit::SetCharge(s, e);
            }
        }

        // Workspaces row inside Niri section (y: 682..730)
        if (682.0..=734.0).contains(&fy) && (50.0..=604.0).contains(&fx) {
            let mut x = 50.0;
            for ws in niri.workspaces.iter().take(9) {
                if fx >= x && fx <= x + 46.0 {
                    return HubHit::FocusWorkspace(ws.id);
                }
                x += 54.0;
            }
        }

        // Open windows list (y: 750..1130, 5 rows * 72px)
        if (750.0..=1130.0).contains(&fy) && (50.0..=604.0).contains(&fx) {
            let row = ((fy - 750.0) / 74.0) as usize;
            if let Some(w) = niri.windows.get(row) {
                return HubHit::FocusWindow(w.id);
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
    ) {
        let next = match face {
            Some((fx, fy)) => Self::hit_test(palette, niri, fx, fy),
            None => HubHit::None,
        };
        if next != self.hover_hit {
            self.hover_hit = next;
            self.redraw(palette, laptop, niri);
        }
    }

    pub fn redraw(&mut self, palette: &ThemePalette, laptop: &LaptopStatus, niri: &NiriSnapshot) {
        let mut pixmap = Pixmap::new(SCREEN_W, SCREEN_H).expect("654x1214 pixmap");
        let surf_col = color_from_hex(&palette.light_surface, (245, 250, 248), 255);
        let surf_var = color_from_hex(&palette.light_surface_var, (226, 240, 237), 255);
        let border_col = color_from_hex(&palette.sticker_border, (0, 80, 79), 255);
        let shadow_col = color_from_hex(&palette.sticker_shadow, (0, 62, 61), 255);
        let mint_col = color_from_hex(&palette.primary, (128, 213, 211), 255);
        let blue_col = color_from_hex(&palette.tertiary, (167, 212, 245), 255);
        let rose_col = Color::from_rgba8(244, 63, 94, 255);
        let ink_tc = text_color_from_hex(&palette.sticker_border, (0, 80, 79), 255);
        let muted_tc = text_color_from_hex(&palette.sticker_border, (0, 80, 79), 165);
        let (pr, pg, pb) = hex_rgb(&palette.primary);

        pixmap.fill(surf_col);

        // Top header (center clear for punch-hole camera)
        let (hm, date) = local_hm_and_date();
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, &hm, 56.0, 34.0, 190.0, 30.0, 24.0, 26.0, true, Align::Left, ink_tc);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, &date, 56.0, 63.0, 210.0, 26.0, 18.5, 22.0, false, Align::Left, ink_tc);

        let temp_line = format!("CPU {}°C  GPU {}°C", laptop.telemetry.cpu_temp, laptop.telemetry.gpu_temp);
        let bat_line = format!("BAT {}%", laptop.power_supply.battery_capacity);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, &temp_line, 376.0, 36.0, 222.0, 26.0, 17.0, 22.0, true, Align::Right, ink_tc);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, &bat_line, 376.0, 62.0, 222.0, 26.0, 17.0, 22.0, false, Align::Right, ink_tc);

        // Banner Card (y: 114..208)
        fill_rounded_rect(&mut pixmap, 38.0, 118.0, 586.0, 92.0, 28.0, shadow_col);
        fill_rounded_rect(&mut pixmap, 34.0, 114.0, 586.0, 92.0, 28.0, mint_col);
        stroke_rounded_rect(&mut pixmap, 34.0, 114.0, 586.0, 92.0, 28.0, 3.0, border_col);

        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, "WIBU CONTROL HUB", 56.0, 130.0, 390.0, 30.0, 21.0, 24.0, true, Align::Left, ink_tc);
        let fan_info = if laptop.telemetry.cpu_fan >= 0 {
            format!("{} · {} · {} RPM", laptop.mode, laptop.fan_mode, laptop.telemetry.cpu_fan)
        } else {
            format!("Mode: {} · Fan: {}", laptop.mode, laptop.fan_mode)
        };
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, &fan_info, 56.0, 164.0, 390.0, 26.0, 16.0, 20.0, false, Align::Left, ink_tc);

        self.draw_tile(
            &mut pixmap,
            450.0,
            136.0,
            74.0,
            50.0,
            "Apps",
            self.hover_hit == HubHit::OpenLauncher,
            false,
            Color::WHITE,
            Color::WHITE,
            border_col,
            shadow_col,
            ink_tc,
        );
        self.draw_tile(
            &mut pixmap,
            532.0,
            136.0,
            78.0,
            50.0,
            "Power",
            self.hover_hit == HubHit::OpenPowerMenu,
            false,
            Color::from_rgba8(253, 216, 230, 255),
            Color::WHITE,
            border_col,
            shadow_col,
            ink_tc,
        );

        // Power Modes row (y: 232..298)
        let modes = [("performance", "Perf"), ("balanced", "Balanced"), ("battery", "Battery")];
        for (i, (id, lbl)) in modes.iter().enumerate() {
            let x = 34.0 + (i as f32) * 199.0;
            let active = laptop.mode == *id;
            let hov = matches!(&self.hover_hit, HubHit::PowerMode(m) if m == id);
            self.draw_tile(&mut pixmap, x, 232.0, 188.0, 66.0, lbl, active, hov, mint_col, Color::WHITE, border_col, shadow_col, ink_tc);
        }

        // Fan Modes row (y: 314..374)
        let fans = [("quiet", "Quiet"), ("balanced", "Balanced"), ("silent", "Silent"), ("max", "Max")];
        for (i, (id, lbl)) in fans.iter().enumerate() {
            let x = 34.0 + (i as f32) * 149.0;
            let active = laptop.fan_mode == *id;
            let hov = matches!(&self.hover_hit, HubHit::FanMode(f) if f == id);
            self.draw_tile(&mut pixmap, x, 314.0, 139.0, 60.0, lbl, active, hov, blue_col, surf_var, border_col, shadow_col, ink_tc);
        }

        // Backlight Interactive Slider Pill (y: 392..462)
        fill_rounded_rect(&mut pixmap, 38.0, 396.0, 586.0, 70.0, 24.0, shadow_col);
        fill_rounded_rect(&mut pixmap, 34.0, 392.0, 586.0, 70.0, 24.0, Color::WHITE);
        stroke_rounded_rect(&mut pixmap, 34.0, 392.0, 586.0, 70.0, 24.0, 2.8, border_col);

        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pixmap,
            &format!("BRI {}%", laptop.backlight.percent),
            50.0,
            414.0,
            102.0,
            28.0,
            16.5,
            22.0,
            true,
            Align::Left,
            ink_tc,
        );
        fill_rounded_rect(&mut pixmap, 158.0, 415.0, 440.0, 24.0, 12.0, surf_var);
        stroke_rounded_rect(&mut pixmap, 158.0, 415.0, 440.0, 24.0, 12.0, 2.0, border_col);
        let pct_frac = ((laptop.backlight.percent as f32) - 10.0) / 90.0;
        let fill_w = (pct_frac.clamp(0.04, 1.0) * 440.0).max(24.0);
        fill_rounded_rect(&mut pixmap, 158.0, 415.0, fill_w, 24.0, 12.0, mint_col);
        stroke_rounded_rect(&mut pixmap, 158.0, 415.0, fill_w, 24.0, 12.0, 2.0, border_col);
        let knob_x = 158.0 + fill_w - 16.0;
        fill_rounded_rect(&mut pixmap, knob_x, 411.0, 32.0, 32.0, 16.0, Color::WHITE);
        stroke_rounded_rect(&mut pixmap, knob_x, 411.0, 32.0, 32.0, 16.0, 2.6, border_col);

        // Keyboard RGB + FnLock Row (y: 482..544)
        let match_lit = laptop.keyboard.brightness > 0 && laptop.keyboard.red == pr as i64;
        let cyan_lit = laptop.keyboard.brightness > 0 && laptop.keyboard.green > 190 && laptop.keyboard.blue > 190;
        let violet_lit = laptop.keyboard.brightness > 0 && laptop.keyboard.blue > 200 && laptop.keyboard.red > 110;
        let kbd_items = [
            ("Match", match_lit, matches!(self.hover_hit, HubHit::KbdRgb(b, r, _, _) if b > 0 && r == pr)),
            ("Cyan", cyan_lit, matches!(self.hover_hit, HubHit::KbdRgb(_, 60, _, _))),
            ("Violet", violet_lit, matches!(self.hover_hit, HubHit::KbdRgb(_, 145, _, _))),
            ("Off", laptop.keyboard.brightness == 0, matches!(self.hover_hit, HubHit::KbdRgb(0, _, _, _))),
            (if laptop.keyboard.fn_lock { "Fn ON" } else { "FnLock" }, laptop.keyboard.fn_lock, self.hover_hit == HubHit::ToggleFnLock),
        ];
        for (i, (lbl, active, hov)) in kbd_items.iter().enumerate() {
            let x = 34.0 + (i as f32) * 119.0;
            self.draw_tile(&mut pixmap, x, 482.0, 110.0, 62.0, lbl, *active, *hov, mint_col, Color::WHITE, border_col, shadow_col, ink_tc);
        }

        // Charge threshold row (y: 564..622)
        let charges: [(u8, u8, &str); 3] = [(40, 80, "40-80%"), (60, 90, "60-90%"), (50, 100, "50-100%")];
        for (i, (s, e, lbl)) in charges.iter().enumerate() {
            let x = 34.0 + (i as f32) * 199.0;
            let active =
                laptop.battery.charge_start == i64::from(*s) && laptop.battery.charge_end == i64::from(*e);
            let hov = self.hover_hit == HubHit::SetCharge(*s, *e);
            self.draw_tile(&mut pixmap, x, 564.0, 188.0, 58.0, lbl, active, hov, blue_col, Color::WHITE, border_col, shadow_col, ink_tc);
        }

        // Niri Workspaces & Windows Card (y: 642..1142)
        fill_rounded_rect(&mut pixmap, 38.0, 646.0, 586.0, 496.0, 26.0, shadow_col);
        fill_rounded_rect(&mut pixmap, 34.0, 642.0, 586.0, 496.0, 26.0, Color::WHITE);
        stroke_rounded_rect(&mut pixmap, 34.0, 642.0, 586.0, 496.0, 26.0, 2.8, border_col);

        let out_name = niri.focused_output.as_deref().unwrap_or("eDP-1");
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, &format!("NIRI · {out_name}"), 52.0, 654.0, 320.0, 24.0, 14.5, 18.0, true, Align::Left, muted_tc);

        let mut wx = 50.0;
        for ws in niri.workspaces.iter().take(9) {
            let active = ws.is_focused || ws.is_active;
            let occupied = niri.windows.iter().any(|w| w.workspace_id == Some(ws.id));
            let hov = self.hover_hit == HubHit::FocusWorkspace(ws.id);
            let bg = if active {
                Color::from_rgba8(253, 216, 230, 255)
            } else if occupied || hov {
                mint_col
            } else {
                surf_var
            };
            fill_rounded_rect(&mut pixmap, wx, 684.0, 46.0, 46.0, 23.0, bg);
            stroke_rounded_rect(&mut pixmap, wx, 684.0, 46.0, 46.0, 23.0, if active { 3.0 } else { 2.0 }, if active { rose_col } else { border_col });
            let lbl = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
            draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, &lbl, wx, 695.0, 46.0, 26.0, 17.5, 22.0, true, Align::Center, ink_tc);
            wx += 54.0;
        }

        for (i, w) in niri.windows.iter().take(5).enumerate() {
            let wy = 750.0 + (i as f32) * 74.0;
            let hov = self.hover_hit == HubHit::FocusWindow(w.id);
            let bg = if w.is_focused { mint_col } else if hov { surf_var } else { surf_col };
            fill_rounded_rect(&mut pixmap, 50.0, wy, 554.0, 62.0, 18.0, bg);
            stroke_rounded_rect(&mut pixmap, 50.0, wy, 554.0, 62.0, 18.0, if w.is_focused { 2.8 } else { 1.8 }, border_col);

            let app = w.app_id.as_deref().unwrap_or("window");
            let title = w.title.as_deref().unwrap_or("");
            let line = format!("{app} · {title}");
            let trimmed: String = if line.chars().count() > 46 {
                let mut s: String = line.chars().take(45).collect();
                s.push('…');
                s
            } else {
                line
            };
            draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pixmap, &trimmed, 66.0, wy + 19.0, 522.0, 28.0, 16.5, 22.0, w.is_focused, Align::Left, ink_tc);
        }

        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pixmap,
            "Alt+←→↑↓ tilt 3D · 0 reset · Esc tutup",
            34.0,
            1156.0,
            586.0,
            26.0,
            14.5,
            20.0,
            false,
            Align::Center,
            muted_tc,
        );

        let _ = (pg, pb);
        self.frame_pixels = Arc::new(pixmap.take());
        self.tex_gen = self.tex_gen.wrapping_add(1);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tile(
        &mut self,
        pixmap: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        hovered: bool,
        active_col: Color,
        idle_col: Color,
        border_col: Color,
        shadow_col: Color,
        ink_tc: TextColor,
    ) {
        if active || hovered {
            fill_rounded_rect(pixmap, x + 3.0, y + 4.0, w, h, 20.0, shadow_col);
        } else if let Some(soft) = Color::from_rgba(shadow_col.red(), shadow_col.green(), shadow_col.blue(), 0.45) {
            fill_rounded_rect(pixmap, x + 2.0, y + 3.0, w, h, 20.0, soft);
        }
        let bg = if active {
            active_col
        } else if hovered {
            Color::from_rgba(active_col.red(), active_col.green(), active_col.blue(), 0.42)
                .unwrap_or(idle_col)
        } else {
            idle_col
        };
        fill_rounded_rect(pixmap, x, y, w, h, 20.0, bg);
        stroke_rounded_rect(pixmap, x, y, w, h, 20.0, if active { 3.0 } else { 2.0 }, border_col);
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            pixmap,
            label,
            x + 4.0,
            y + (h - 22.0) * 0.5,
            w - 8.0,
            26.0,
            17.5,
            22.0,
            true,
            Align::Center,
            ink_tc,
        );
    }

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        cache: &'a canvas::Cache,
    ) -> Element<'a, PhoneUiEvent> {
        let chassis = Canvas::new(PhoneChassisCanvas {
            pose: self.render_pose,
            y_lift: self.y_lift,
            moving: self.has_active_animation(),
            palette,
            cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let screen = Shader::new(PhoneScreenShader {
            pose: self.render_pose,
            y_lift: self.y_lift,
            tex_gen: self.tex_gen,
            pixels: Arc::clone(&self.frame_pixels),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        stack![chassis, screen].into()
    }
}
