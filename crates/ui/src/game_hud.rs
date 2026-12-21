//! Click-Through Mini Telemetry HUD Pill (`Layer::Overlay`, `empty_region()`).
//! Shown automatically during Game Mode or toggled manually via `wibu-ctl mode hud on|off` / Settings.

use crate::desktop_info::DesktopExtras;
use crate::sekai::{BOLD_FONT, SekaiPalette, sekai_diamond};
use iced::widget::{container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Vector};
use wibu_proto::{LaptopStatus, SmartModeSnapshot, ThemePalette};

pub const HUD_SZ: (u32, u32) = (440, 44);

pub fn view_game_hud<'a, M: 'a>(
    palette: &ThemePalette,
    laptop: &LaptopStatus,
    extras: &DesktopExtras,
    modes: &SmartModeSnapshot,
) -> Element<'a, M> {
    let c = SekaiPalette::from_theme(palette);
    let badge_lbl = if modes.game_active { "GAME" } else { "HUD" };
    let badge_col = if modes.game_active { c.coral } else { c.accent_mint };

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

    items = items.push(sep()).push(
        text(format!("RAM {}%", extras.ram_pct))
            .font(BOLD_FONT)
            .size(11.0)
            .color(c.ink),
    );

    let inner = container(items)
        .padding([6, 14])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.90,
                ..c.chip_fill
            })),
            border: Border {
                color: Color {
                    a: 0.88,
                    ..c.ring_white
                },
                width: 1.6,
                radius: 16.0.into(),
            },
            ..Default::default()
        });

    let pill = container(inner)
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
        });

    container(pill)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Top)
        .into()
}
