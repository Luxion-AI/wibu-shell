//! Click-Through Mini Telemetry HUD Pill (`Layer::Overlay`, `empty_region()`).
//! Shown automatically during Game Mode or toggled manually via `wibu-ctl ui hud on|off|move`
//! or Settings Studio → Modes. Supports 6 snap presets (`tl|tc|tr|bl|bc|br`) and free drag mode.

use crate::desktop_info::DesktopExtras;
use crate::sekai::{BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, sekai_diamond, sekai_pill_btn};
use iced::widget::{Space, container, float, mouse_area, row, stack, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Shadow, Vector};
use wibu_proto::{LaptopStatus, SmartModeSnapshot, ThemePalette};

pub const HUD_SZ: (u32, u32) = (516, 44);
pub const HUD_SCREEN_W: i32 = 1920;
pub const HUD_SCREEN_H: i32 = 1080;
/// Default bottom-right placement avoids overlapping the Top Bar and app toolbars (e.g. Heroic Filters).
pub const HUD_DEFAULT_X: i32 = HUD_SCREEN_W - HUD_SZ.0 as i32 - 16;
pub const HUD_DEFAULT_Y: i32 = HUD_SCREEN_H - HUD_SZ.1 as i32 - 16;

#[derive(Debug, Clone)]
pub enum HudMsg {
    DragStart,
    FinishMove,
    ResetPos,
    HideNow,
}

#[derive(Debug, Clone)]
pub struct HudMoveState {
    pub edit_mode: bool,
    pub x: i32,
    pub y: i32,
    pub dragging: bool,
    drag_origin: Option<Point>,
    start_x: i32,
    start_y: i32,
}

impl Default for HudMoveState {
    fn default() -> Self {
        Self {
            edit_mode: false,
            x: HUD_DEFAULT_X,
            y: HUD_DEFAULT_Y,
            dragging: false,
            drag_origin: None,
            start_x: HUD_DEFAULT_X,
            start_y: HUD_DEFAULT_Y,
        }
    }
}

impl HudMoveState {
    pub fn sync_from_config(&mut self, cfg_x: i32, cfg_y: i32) {
        if !self.dragging && !self.edit_mode {
            let (rx, ry) = resolve_hud_pos(cfg_x, cfg_y);
            self.x = rx;
            self.y = ry;
        }
    }

    pub fn begin_drag(&mut self) {
        self.dragging = true;
        self.drag_origin = None;
        self.start_x = self.x;
        self.start_y = self.y;
    }

    pub fn move_drag(&mut self, pos: Point) {
        if !self.dragging {
            return;
        }
        let origin = *self.drag_origin.get_or_insert(pos);
        let nx = self.start_x + (pos.x - origin.x).round() as i32;
        let ny = self.start_y + (pos.y - origin.y).round() as i32;
        let (cx, cy) = clamp_hud_pos(nx, ny);
        self.x = cx;
        self.y = cy;
    }

    pub fn end_drag(&mut self) {
        self.dragging = false;
        self.drag_origin = None;
    }

    pub fn reset(&mut self) {
        self.end_drag();
        self.x = HUD_DEFAULT_X;
        self.y = HUD_DEFAULT_Y;
    }
}

pub fn clamp_hud_pos(x: i32, y: i32) -> (i32, i32) {
    let max_x = (HUD_SCREEN_W - HUD_SZ.0 as i32 - 8).max(8);
    let max_y = (HUD_SCREEN_H - HUD_SZ.1 as i32 - 8).max(8);
    (x.clamp(8, max_x), y.clamp(8, max_y))
}

pub fn resolve_hud_pos(x: i32, y: i32) -> (i32, i32) {
    if x < 0 || y < 0 {
        (HUD_DEFAULT_X, HUD_DEFAULT_Y)
    } else {
        clamp_hud_pos(x, y)
    }
}

pub fn hud_preset_pos(preset: &str) -> Option<(i32, i32)> {
    let mid_x = (HUD_SCREEN_W - HUD_SZ.0 as i32) / 2;
    let right_x = HUD_SCREEN_W - HUD_SZ.0 as i32 - 16;
    let top_y = 66;
    let bot_y = HUD_SCREEN_H - HUD_SZ.1 as i32 - 16;
    match preset.to_ascii_lowercase().as_str() {
        "tl" | "top-left" => Some((16, top_y)),
        "tc" | "top-center" => Some((mid_x, top_y)),
        "tr" | "top-right" => Some((right_x, top_y)),
        "bl" | "bottom-left" => Some((16, bot_y)),
        "bc" | "bottom-center" => Some((mid_x, bot_y)),
        "br" | "bottom-right" => Some((right_x, bot_y)),
        _ => None,
    }
}

pub fn hud_align_for_x(x: i32) -> iced::alignment::Horizontal {
    let center = x + (HUD_SZ.0 as i32) / 2;
    if center < HUD_SCREEN_W / 3 {
        iced::alignment::Horizontal::Left
    } else if center > (HUD_SCREEN_W * 2) / 3 {
        iced::alignment::Horizontal::Right
    } else {
        iced::alignment::Horizontal::Center
    }
}

fn build_hud_pill<'a, M: 'a>(
    c: SekaiPalette,
    laptop: &LaptopStatus,
    extras: &DesktopExtras,
    modes: &SmartModeSnapshot,
    highlight_edit: bool,
) -> Element<'a, M> {
    let badge_lbl = if modes.game_active { "GAME" } else { "HUD" };
    let badge_col = if modes.game_active {
        c.coral
    } else {
        c.accent_mint
    };

    let mut items = row![
        sekai_diamond(8.0, badge_col, c.line),
        text(badge_lbl).font(BOLD_FONT).size(11.0).color(badge_col),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let sep = || -> Element<'a, M> {
        text("·")
            .font(BOLD_FONT)
            .size(12.0)
            .color(c.ink_sub)
            .into()
    };

    if laptop.telemetry.cpu_temp > 0 {
        let t = laptop.telemetry.cpu_temp;
        let col = if t >= 88 {
            c.coral
        } else if t >= 75 {
            c.yellow
        } else {
            c.accent_mint
        };
        items = items
            .push(sep())
            .push(text(format!("CPU {t}°C")).font(BOLD_FONT).size(11.0).color(col));
    } else {
        items = items.push(sep()).push(
            text(format!("CPU {}%", extras.cpu_pct))
                .font(BOLD_FONT)
                .size(11.0)
                .color(c.accent_mint),
        );
    }

    if laptop.telemetry.gpu_temp > 0 {
        let gt = laptop.telemetry.gpu_temp;
        let col = if gt >= 82 { c.coral } else { c.accent_cyan };
        items = items
            .push(sep())
            .push(text(format!("GPU {gt}°C")).font(BOLD_FONT).size(11.0).color(col));
    }

    let total_w = laptop.telemetry.cpu_power_w.max(0.0) + laptop.telemetry.gpu_power_w.max(0.0);
    if total_w >= 0.5 {
        items = items.push(sep()).push(
            text(format!("{total_w:.0}W"))
                .font(BOLD_FONT)
                .size(11.0)
                .color(c.yellow),
        );
    }

    if laptop.rapl.available && laptop.rapl.pl1_w > 0 && laptop.rapl.pl2_w > 0 {
        items = items.push(sep()).push(
            text(format!("CAP {}/{}W", laptop.rapl.pl1_w, laptop.rapl.pl2_w))
                .font(BOLD_FONT)
                .size(10.5)
                .color(c.accent_cyan),
        );
    }

    items = items.push(sep()).push(
        text(format!("RAM {}%", extras.ram_pct))
            .font(BOLD_FONT)
            .size(11.0)
            .color(c.ring_white),
    );

    if highlight_edit {
        items = items.push(sep()).push(
            text("\u{e945}")
                .font(MS_FONT)
                .size(14.0)
                .color(c.accent_mint),
        );
    }

    let inner = container(items)
        .padding([6, 14])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: if highlight_edit { 0.96 } else { 0.90 },
                ..c.chip_fill
            })),
            border: Border {
                color: if highlight_edit {
                    c.accent_mint
                } else {
                    Color {
                        a: 0.88,
                        ..c.ring_white
                    }
                },
                width: if highlight_edit { 2.2 } else { 1.6 },
                radius: 16.0.into(),
            },
            ..Default::default()
        });

    container(inner)
        .padding(1.6)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.line)),
            border: Border {
                color: c.line,
                width: 1.4,
                radius: 17.5.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 3.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
}

pub fn view_game_hud<'a, M: 'a>(
    palette: &ThemePalette,
    laptop: &LaptopStatus,
    extras: &DesktopExtras,
    modes: &SmartModeSnapshot,
    hud_x: i32,
) -> Element<'a, M> {
    let c = SekaiPalette::from_theme(palette);
    let pill = build_hud_pill(c, laptop, extras, modes, false);
    container(pill)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(hud_align_for_x(hud_x))
        .align_y(iced::alignment::Vertical::Top)
        .into()
}

/// Interactive full-screen drag overlay used only while repositioning the Game HUD pill.
pub fn view_game_hud_move<'a>(
    palette: &ThemePalette,
    laptop: &LaptopStatus,
    extras: &DesktopExtras,
    modes: &SmartModeSnapshot,
    state: &HudMoveState,
) -> Element<'a, HudMsg> {
    let c = SekaiPalette::from_theme(palette);
    let (px, py) = (state.x, state.y);
    let align_x = hud_align_for_x(px);

    let dismiss_bg = mouse_area(
        container(Space::new().width(Length::Fill).height(Length::Fill)).style(|_| {
            container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.22))),
                ..Default::default()
            }
        }),
    )
    .on_press(HudMsg::FinishMove)
    .on_right_press(HudMsg::FinishMove);

    let pill_box = container(build_hud_pill::<HudMsg>(c, laptop, extras, modes, true))
        .width(Length::Fixed(HUD_SZ.0 as f32))
        .height(Length::Fixed(HUD_SZ.1 as f32))
        .align_x(align_x)
        .align_y(iced::alignment::Vertical::Top);

    let draggable = mouse_area(pill_box)
        .on_press(HudMsg::DragStart)
        .on_right_press(HudMsg::FinishMove)
        .interaction(if state.dragging {
            iced::mouse::Interaction::Grabbing
        } else {
            iced::mouse::Interaction::Grab
        });

    let pill_layer = float(draggable).translate(move |_, _| Vector::new(px as f32, py as f32));

    let tip = container(
        row![
            sekai_diamond(7.0, c.accent_mint, c.line),
            text(format!("Move Game HUD ({px}, {py}) · Drag anywhere · Esc/Right-Click save"))
                .font(MED_FONT)
                .size(12.0)
                .color(c.ring_white),
            container(sekai_pill_btn(
                text("Reset").font(BOLD_FONT).size(11.0).color(c.ring_white).into(),
                Background::Color(c.surface_hover),
                10.0,
                [4, 10],
                c,
                HudMsg::ResetPos,
            ))
            .width(Length::Fixed(72.0)),
            container(sekai_pill_btn(
                text("Hide").font(BOLD_FONT).size(11.0).color(c.on_accent).into(),
                Background::Color(c.coral),
                10.0,
                [4, 10],
                c,
                HudMsg::HideNow,
            ))
            .width(Length::Fixed(66.0)),
            container(sekai_pill_btn(
                text("Done").font(BOLD_FONT).size(11.0).color(c.on_accent).into(),
                Background::Color(c.accent_mint),
                10.0,
                [4, 12],
                c,
                HudMsg::FinishMove,
            ))
            .width(Length::Fixed(68.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .style(move |_| container::Style {
        background: Some(Background::Color(Color {
            a: 0.94,
            ..c.chip_fill
        })),
        border: Border {
            color: c.ring_white,
            width: 1.8,
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: c.line_shadow,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 0.0,
        },
        ..Default::default()
    });

    let tip_layer = container(tip)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([72, 0])
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(if py < 260 {
            iced::alignment::Vertical::Bottom
        } else {
            iced::alignment::Vertical::Top
        });

    stack![dismiss_bg, tip_layer, pill_layer]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_pos_resolves_clamps_and_presets() {
        assert_eq!(resolve_hud_pos(-1, -1), (HUD_DEFAULT_X, HUD_DEFAULT_Y));
        assert_eq!(clamp_hud_pos(-50, 9999), (8, HUD_SCREEN_H - HUD_SZ.1 as i32 - 8));
        assert_eq!(hud_preset_pos("tl"), Some((16, 66)));
        assert_eq!(hud_preset_pos("br"), Some((HUD_DEFAULT_X, HUD_DEFAULT_Y)));
        assert_eq!(hud_preset_pos("unknown"), None);
        assert_eq!(hud_align_for_x(16), iced::alignment::Horizontal::Left);
        assert_eq!(hud_align_for_x(HUD_DEFAULT_X), iced::alignment::Horizontal::Right);

        let mut st = HudMoveState {
            x: 100,
            y: 200,
            ..Default::default()
        };
        st.begin_drag();
        st.move_drag(Point::new(150.0, 220.0));
        st.move_drag(Point::new(250.0, 270.0));
        assert_eq!((st.x, st.y), (200, 250));
        st.end_drag();
        assert!(!st.dragging);
    }
}
