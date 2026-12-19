//! Spinning Landscape 2.5D ROG Phone 9 Power & Session Deck.

use crate::config::local_hm_and_date;
use crate::phone_math::{PhoneOrientation, PhonePose};
use crate::phone_renderer::{PhoneChassisCanvas, PhoneScreenShader, PhoneUiEvent};
use crate::phone_screen::{
    color_from_hex, draw_text_into, fill_rounded_rect, init_font_system, stroke_rounded_rect,
    text_color_from_hex,
};
use crate::sticker_ui::PowerAction;
use cosmic_text::{Align, FontSystem, SwashCache};
use iced::widget::canvas::{self, Canvas};
use iced::widget::{Shader, stack};
use iced::{Element, Length};
use std::sync::Arc;
use std::time::Instant;
use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
use wibu_proto::{LaptopStatus, ThemePalette};

const LAND_W: u32 = 1214;
const LAND_H: u32 = 654;
const PWR_YAW: f32 = 14.0;
const PWR_PITCH: f32 = 10.0;
const OPEN_SECS: f32 = 0.62;
const CLOSE_SECS: f32 = 0.38;

#[derive(Clone, Copy)]
struct PowerDef {
    key: &'static str,
    title: &'static str,
    sub: &'static str,
    action: PowerAction,
    confirm: bool,
    rgb: (u8, u8, u8),
}

const POWER_DEFS: [PowerDef; 8] = [
    PowerDef { key: "1", title: "Shut down", sub: "Matikan laptop", action: PowerAction::Shutdown, confirm: true, rgb: (255, 111, 145) },
    PowerDef { key: "2", title: "Reboot", sub: "Mulai ulang sistem", action: PowerAction::Reboot, confirm: true, rgb: (255, 186, 82) },
    PowerDef { key: "3", title: "Sleep", sub: "Suspend + Kunci", action: PowerAction::Sleep, confirm: false, rgb: (128, 213, 211) },
    PowerDef { key: "4", title: "Hibernate", sub: "Simpan RAM ke disk", action: PowerAction::Hibernate, confirm: false, rgb: (178, 200, 232) },
    PowerDef { key: "5", title: "UEFI / BIOS", sub: "Setup firmware", action: PowerAction::Firmware, confirm: true, rgb: (110, 230, 227) },
    PowerDef { key: "6", title: "Lock Screen", sub: "Kunci layar", action: PowerAction::Lock, confirm: false, rgb: (94, 234, 212) },
    PowerDef { key: "7", title: "Log out", sub: "Keluar sesi Niri", action: PowerAction::Logout, confirm: true, rgb: (255, 143, 179) },
    PowerDef { key: "8", title: "Sys Monitor", sub: "Buka btop terminal", action: PowerAction::Monitor, confirm: false, rgb: (151, 244, 240) },
];

pub struct PowerPhoneState {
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
    pub selected_idx: usize,
    pub hover_idx: Option<usize>,
    pub armed_idx: Option<usize>,
    pub frame_pixels: Arc<Vec<u8>>,
    pub tex_gen: u64,
}

impl PowerPhoneState {
    pub fn new(palette: &ThemePalette, laptop: &LaptopStatus, flat: bool) -> Self {
        let base_pose = if flat {
            PhonePose { yaw: 0.0, pitch: 0.0, roll: 0.0 }
        } else {
            PhonePose { yaw: PWR_YAW, pitch: PWR_PITCH, roll: 0.0 }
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
            selected_idx: 0,
            hover_idx: None,
            armed_idx: None,
            frame_pixels: Arc::new(Vec::new()),
            tex_gen: 0,
        };
        st.redraw(palette, laptop);
        st
    }

    pub fn start_open_animation(&mut self, palette: &ThemePalette, laptop: &LaptopStatus, surface_ready: bool) {
        self.selected_idx = 0;
        self.hover_idx = None;
        self.armed_idx = None;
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
        self.y_lift = 640.0;
        self.render_pose = PhonePose {
            yaw: self.base_pose.yaw - 42.0,
            pitch: self.base_pose.pitch + 26.0,
            roll: -96.0,
        };
        self.redraw(palette, laptop);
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
        self.armed_idx = None;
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

        let prev_y = self.y_lift;
        let prev_pose = self.render_pose;
        let was_moving = self.open_started.is_some() || self.close_started.is_some();

        let pose_alpha = 1.0 - (-dt * 14.0).exp();
        self.base_pose.yaw += (self.target_pose.yaw - self.base_pose.yaw) * pose_alpha;
        self.base_pose.pitch += (self.target_pose.pitch - self.base_pose.pitch) * pose_alpha;

        let mut finished_close = false;
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            let spin_k = 1.0 + 2.4 * inv.powi(3) + 1.4 * inv.powi(2);
            let lift_k = 1.0 - (1.0 - t).powi(4);
            self.y_lift = (1.0 - lift_k) * 640.0;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw - (1.0 - lift_k) * 42.0,
                pitch: self.base_pose.pitch + (1.0 - lift_k) * 26.0,
                roll: (1.0 - spin_k) * -96.0,
            };
            if t >= 1.0 {
                self.open_started = None;
                self.y_lift = 0.0;
                self.render_pose = self.base_pose;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.45 + 0.55 * t);
            let tilt_k = 1.0 - (1.0 - t).powi(3);
            self.y_lift = k * 840.0;
            self.render_pose = PhonePose {
                yaw: self.base_pose.yaw + tilt_k * 32.0,
                pitch: self.base_pose.pitch + tilt_k * 18.0,
                roll: tilt_k * 80.0,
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
        let changed = (self.y_lift - prev_y).abs() > 0.05
            || (self.render_pose.yaw - prev_pose.yaw).abs() > 0.02
            || (self.render_pose.pitch - prev_pose.pitch).abs() > 0.02
            || (self.render_pose.roll - prev_pose.roll).abs() > 0.02
            || (was_moving && !still_moving);

        (changed, finished_close)
    }

    pub fn tile_at(fx: f32, fy: f32) -> Option<usize> {
        if !(64.0..=1162.0).contains(&fx) || !(124.0..=552.0).contains(&fy) {
            return None;
        }
        let col = ((fx - 64.0) / 278.0) as usize;
        let row = ((fy - 124.0) / 220.0) as usize;
        if col < 4 && row < 2 {
            Some(row * 4 + col)
        } else {
            None
        }
    }

    pub fn trigger_index(&mut self, idx: usize, palette: &ThemePalette, laptop: &LaptopStatus) -> Option<PowerAction> {
        let def = POWER_DEFS.get(idx)?;
        self.selected_idx = idx;
        if def.confirm && self.armed_idx != Some(idx) {
            self.armed_idx = Some(idx);
            self.redraw(palette, laptop);
            return None;
        }
        self.armed_idx = None;
        Some(def.action)
    }

    pub fn move_selection(&mut self, dx: isize, dy: isize, palette: &ThemePalette, laptop: &LaptopStatus) {
        let n = POWER_DEFS.len() as isize;
        let mut next = self.selected_idx as isize + dx + dy * 4;
        next = ((next % n) + n) % n;
        self.selected_idx = next as usize;
        self.armed_idx = None;
        self.redraw(palette, laptop);
    }

    pub fn handle_hover(&mut self, face: Option<(f32, f32)>, palette: &ThemePalette, laptop: &LaptopStatus) {
        let next = face.and_then(|(fx, fy)| Self::tile_at(fx, fy));
        if next != self.hover_idx {
            self.hover_idx = next;
            if let Some(i) = next {
                self.selected_idx = i;
            }
            self.redraw(palette, laptop);
        }
    }

    pub fn redraw(&mut self, palette: &ThemePalette, laptop: &LaptopStatus) {
        let mut pm = Pixmap::new(LAND_W, LAND_H).expect("1214x654 pixmap");
        let surf = color_from_hex(&palette.light_surface, (245, 250, 248), 255);
        let surf_var = color_from_hex(&palette.light_surface_var, (226, 240, 237), 255);
        let border = color_from_hex(&palette.sticker_border, (0, 80, 79), 255);
        let shadow = color_from_hex(&palette.sticker_shadow, (0, 62, 61), 255);
        let mint = color_from_hex(&palette.primary, (128, 213, 211), 255);
        let ink = text_color_from_hex(&palette.sticker_border, (0, 80, 79), 255);
        let muted = text_color_from_hex(&palette.sticker_border, (0, 80, 79), 170);

        pm.fill(surf);

        // Top header bar (clears left selfie punch-hole camera)
        let (hm, date) = local_hm_and_date();
        fill_rounded_rect(&mut pm, 67.0, 35.0, 340.0, 56.0, 28.0, shadow);
        fill_rounded_rect(&mut pm, 64.0, 32.0, 340.0, 56.0, 28.0, mint);
        stroke_rounded_rect(&mut pm, 64.0, 32.0, 340.0, 56.0, 28.0, 3.0, border);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "POWER & SESSION DECK", 86.0, 47.0, 300.0, 28.0, 19.5, 24.0, true, Align::Left, ink);

        let info = format!(
            "{hm} · {date}   •   BAT {}% ({})",
            laptop.power_supply.battery_capacity,
            if laptop.power_supply.ac_online { "AC" } else { "BAT" }
        );
        fill_rounded_rect(&mut pm, 424.0, 32.0, 738.0, 56.0, 28.0, Color::WHITE);
        stroke_rounded_rect(&mut pm, 424.0, 32.0, 738.0, 56.0, 28.0, 2.5, border);
        draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, &info, 444.0, 47.0, 698.0, 28.0, 18.0, 24.0, true, Align::Right, ink);

        // 4 x 2 grid of rich Power Cards
        for (i, def) in POWER_DEFS.iter().enumerate() {
            let col = i % 4;
            let row = i / 4;
            let x = 64.0 + (col as f32) * 278.0;
            let y = 124.0 + (row as f32) * 220.0;
            let w = 262.0;
            let h = 200.0;

            let armed = self.armed_idx == Some(i);
            let lit = self.hover_idx == Some(i) || self.selected_idx == i;
            let accent = Color::from_rgba8(def.rgb.0, def.rgb.1, def.rgb.2, 255);

            // Hard offset sticker shadow (grows when lit/armed)
            let sdx = if armed { 7.0 } else if lit { 6.0 } else { 3.0 };
            let sdy = if armed { 9.0 } else if lit { 7.0 } else { 4.0 };
            let lift_y = if armed { -4.0 } else if lit { -2.0 } else { 0.0 };
            fill_rounded_rect(&mut pm, x + sdx, y + lift_y + sdy, w, h, 28.0, shadow);

            let card_bg = if armed || lit { accent } else { Color::WHITE };
            fill_rounded_rect(&mut pm, x, y + lift_y, w, h, 28.0, card_bg);
            stroke_rounded_rect(&mut pm, x, y + lift_y, w, h, 28.0, if armed { 4.0 } else if lit { 3.4 } else { 2.4 }, border);

            // Icon plate
            let ix = x + 22.0;
            let iy = y + lift_y + 22.0;
            fill_rounded_rect(&mut pm, ix + 2.0, iy + 3.0, 68.0, 68.0, 20.0, shadow);
            fill_rounded_rect(&mut pm, ix, iy, 68.0, 68.0, 20.0, if lit || armed { Color::WHITE } else { accent });
            stroke_rounded_rect(&mut pm, ix, iy, 68.0, 68.0, 20.0, 2.5, border);
            draw_power_icon(&mut pm, def.action, ix + 34.0, iy + 34.0, 20.0, border);

            // Keycap badge top-right
            fill_rounded_rect(&mut pm, x + w - 54.0, y + lift_y + 22.0, 34.0, 34.0, 17.0, if lit { Color::WHITE } else { surf_var });
            stroke_rounded_rect(&mut pm, x + w - 54.0, y + lift_y + 22.0, 34.0, 34.0, 17.0, 2.0, border);
            draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, def.key, x + w - 54.0, y + lift_y + 29.0, 34.0, 22.0, 16.0, 20.0, true, Align::Center, ink);

            // Title & subtitle
            draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, def.title, x + 22.0, y + lift_y + 114.0, w - 44.0, 32.0, 24.0, 28.0, true, Align::Left, ink);
            let sub = if armed {
                "KLIK LAGI / ENTER!"
            } else {
                def.sub
            };
            draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, sub, x + 22.0, y + lift_y + 152.0, w - 44.0, 26.0, 15.5, 20.0, armed, Align::Left, if armed { ink } else { muted });
            if armed {
                fill_rounded_rect(&mut pm, x + w - 122.0, y + lift_y + 24.0, 62.0, 30.0, 15.0, border);
                draw_text_into(&mut self.font_system, &mut self.swash_cache, &mut pm, "Yakin?", x + w - 122.0, y + lift_y + 30.0, 62.0, 20.0, 13.0, 16.0, true, Align::Center, text_color_from_hex("#ffffff", (255, 255, 255), 255));
            }
        }

        // Bottom hint pill
        fill_rounded_rect(&mut pm, 282.0, 580.0, 650.0, 40.0, 20.0, surf_var);
        stroke_rounded_rect(&mut pm, 282.0, 580.0, 650.0, 40.0, 20.0, 2.0, border);
        draw_text_into(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pm,
            "1–8 pilih  •  ←→↑↓ navigasi  •  Enter eksekusi  •  Alt+Arrows tilt  •  Esc batal",
            290.0,
            591.0,
            634.0,
            22.0,
            14.5,
            18.0,
            true,
            Align::Center,
            ink,
        );

        self.frame_pixels = Arc::new(pm.take());
        self.tex_gen = self.tex_gen.wrapping_add(1);
    }

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        cache: &'a canvas::Cache,
    ) -> Element<'a, PhoneUiEvent> {
        let chassis = Canvas::new(PhoneChassisCanvas {
            orientation: PhoneOrientation::Landscape,
            pose: self.render_pose,
            x_shift: 0.0,
            y_lift: self.y_lift,
            peek_fraction: 1.0,
            center_vertical: true,
            moving: self.has_active_animation(),
            palette,
            cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let screen = Shader::new(PhoneScreenShader {
            orientation: PhoneOrientation::Landscape,
            pose: self.render_pose,
            x_shift: 0.0,
            y_lift: self.y_lift,
            peek_fraction: 1.0,
            center_vertical: true,
            tex_gen: self.tex_gen,
            pixels: Arc::clone(&self.frame_pixels),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        stack![chassis, screen].into()
    }
}

fn draw_power_icon(pm: &mut Pixmap, action: PowerAction, cx: f32, cy: f32, r: f32, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: 3.4,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    let mut pb = PathBuilder::new();
    match action {
        PowerAction::Shutdown => {
            pb.move_to(cx - r * 0.48, cy - r * 0.42);
            pb.quad_to(cx - r * 0.95, cy + r * 0.35, cx, cy + r * 0.8);
            pb.quad_to(cx + r * 0.95, cy + r * 0.35, cx + r * 0.48, cy - r * 0.42);
            pb.move_to(cx, cy - r * 0.85);
            pb.line_to(cx, cy - r * 0.05);
            if let Some(p) = pb.finish() { pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None); }
        }
        PowerAction::Reboot => {
            pb.move_to(cx - r * 0.65, cy - r * 0.28);
            pb.quad_to(cx, cy - r * 1.05, cx + r * 0.66, cy - r * 0.22);
            pb.quad_to(cx + r * 0.72, cy + r * 0.72, cx - r * 0.12, cy + r * 0.78);
            pb.move_to(cx + r * 0.3, cy - r * 0.56);
            pb.line_to(cx + r * 0.68, cy - r * 0.2);
            pb.line_to(cx + r * 0.74, cy - r * 0.62);
            if let Some(p) = pb.finish() { pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None); }
        }
        PowerAction::Sleep => {
            pb.move_to(cx + r * 0.42, cy - r * 0.72);
            pb.quad_to(cx - r * 0.88, cy - r * 0.12, cx + r * 0.44, cy + r * 0.72);
            pb.quad_to(cx - r * 0.08, cy, cx + r * 0.42, cy - r * 0.72);
            if let Some(p) = pb.finish() { pm.fill_path(&p, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None); }
        }
        PowerAction::Hibernate => {
            pb.push_circle(cx, cy, r * 0.75);
            if let Some(p) = pb.finish() { pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None); }
            let mut inner = PathBuilder::new();
            inner.push_circle(cx, cy, r * 0.28);
            if let Some(p) = inner.finish() { pm.fill_path(&p, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None); }
        }
        PowerAction::Firmware => {
            fill_rounded_rect(pm, cx - r * 0.52, cy - r * 0.52, r * 1.04, r * 1.04, 5.0, color);
            let mut inner = PathBuilder::new();
            inner.push_circle(cx, cy, r * 0.24);
            let mut wp = Paint::default();
            wp.set_color(Color::WHITE);
            wp.anti_alias = true;
            if let Some(p) = inner.finish() { pm.fill_path(&p, &wp, tiny_skia::FillRule::Winding, Transform::identity(), None); }
        }
        PowerAction::Lock => {
            fill_rounded_rect(pm, cx - r * 0.56, cy - r * 0.08, r * 1.12, r * 0.88, 5.0, color);
            pb.move_to(cx - r * 0.34, cy - r * 0.05);
            pb.line_to(cx - r * 0.34, cy - r * 0.42);
            pb.quad_to(cx, cy - r * 0.96, cx + r * 0.34, cy - r * 0.42);
            pb.line_to(cx + r * 0.34, cy - r * 0.05);
            if let Some(p) = pb.finish() { pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None); }
        }
        PowerAction::Logout => {
            pb.move_to(cx + r * 0.1, cy - r * 0.72);
            pb.line_to(cx - r * 0.68, cy - r * 0.72);
            pb.line_to(cx - r * 0.68, cy + r * 0.72);
            pb.line_to(cx + r * 0.1, cy + r * 0.72);
            pb.move_to(cx - r * 0.15, cy);
            pb.line_to(cx + r * 0.78, cy);
            pb.move_to(cx + r * 0.45, cy - r * 0.34);
            pb.line_to(cx + r * 0.78, cy);
            pb.line_to(cx + r * 0.45, cy + r * 0.34);
            if let Some(p) = pb.finish() { pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None); }
        }
        PowerAction::Monitor => {
            pb.move_to(cx - r * 0.86, cy + r * 0.05);
            pb.line_to(cx - r * 0.42, cy + r * 0.05);
            pb.line_to(cx - r * 0.2, cy - r * 0.58);
            pb.line_to(cx + r * 0.14, cy + r * 0.62);
            pb.line_to(cx + r * 0.42, cy - r * 0.15);
            pb.line_to(cx + r * 0.86, cy - r * 0.15);
            if let Some(p) = pb.finish() { pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destructive_power_actions_require_confirmation() {
        for idx in [0usize, 1, 4, 6] {
            assert!(POWER_DEFS[idx].confirm, "idx {idx} must confirm");
        }
        assert!(PowerPhoneState::tile_at(120.0, 200.0) == Some(0));
        assert!(PowerPhoneState::tile_at(1000.0, 450.0) == Some(7));
        assert!(PowerPhoneState::tile_at(20.0, 20.0).is_none());
    }
}
