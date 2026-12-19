use crate::config::local_clock_string;
use crate::theme::{Bezel25D, PillColors, StickerCard, hex_color, hex_rgb, pill_btn};
use iced::widget::canvas::{self, Canvas};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use wibu_proto::{LaptopStatus, NiriSnapshot, ThemePalette};

#[derive(Debug, Clone)]
pub enum PowerAction {
    Lock,
    Sleep,
    Hibernate,
    Reboot,
    Shutdown,
    Firmware,
    Logout,
}

#[derive(Debug, Clone)]
pub enum ViewAction {
    SetPowerMode(String),
    SetFanMode(String),
    SetKbdRgb(u8, u8, u8, u8),
    ToggleFnLock,
    SetCharge(u8, u8),
    StepBrightness(i8),
    FocusWorkspace(u64),
    FocusWindow(u64),
    Power(PowerAction),
    Tilt(f32),
    OpenHub,
    OpenPowerMenu,
    Close,
}

fn sticker_badge<'a, M: 'a>(label: String, fill: Color, ink: Color, border_col: Color) -> Element<'a, M> {
    container(text(label).size(13).color(ink))
        .padding([6, 14])
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: border_col,
                width: 2.5,
                radius: 999.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub fn view_osd<'a, M>(
    palette: &ThemePalette,
    title: &'a str,
    value: Option<u8>,
    cache: &'a canvas::Cache,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let border_col = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let surf = hex_color(&palette.light_surface);
    let mint = hex_color(&palette.primary);
    let track = hex_color(&palette.light_surface_var);
    let ink = border_col;

    let val_text = value.map(|v| format!("{v}%")).unwrap_or_else(|| "OK".into());
    let pct = value.unwrap_or(100).clamp(1, 100);

    let bar = container(
        container(text(""))
            .width(Length::FillPortion(pct as u16))
            .height(10)
            .style(move |_| container::Style {
                background: Some(Background::Color(mint)),
                border: Border {
                    color: border_col,
                    width: 1.5,
                    radius: 999.0.into(),
                },
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(12)
    .padding(1)
    .style(move |_| container::Style {
        background: Some(Background::Color(track)),
        border: Border {
            color: border_col,
            width: 1.5,
            radius: 999.0.into(),
        },
        ..Default::default()
    });

    let card_bg = Canvas::new(StickerCard {
        radius: 34.0,
        fill: surf,
        ring_col: surf,
        border_col,
        shadow_col,
        border_w: 3.0,
        ring_w: 2.0,
        shadow_dx: 0.0,
        shadow_dy: 4.0,
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let content = container(
        column![
            row![
                text(title).size(15).color(ink),
                container(sticker_badge(val_text, mint, ink, border_col))
                    .align_x(Alignment::End)
                    .width(Length::Fill),
            ]
            .align_y(Alignment::Center),
            bar,
        ]
        .spacing(8),
    )
    .padding([14, 22])
    .width(Length::Fill)
    .height(Length::Fill);

    iced::widget::stack![card_bg, content]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view_powermenu<'a, M>(
    palette: &ThemePalette,
    cache: &'a canvas::Cache,
    map_msg: fn(ViewAction) -> M,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let border_col = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let surf = hex_color(&palette.light_surface);
    let hover = hex_color(&palette.light_accent);
    let mint = hex_color(&palette.primary);
    let blue = hex_color(&palette.tertiary);
    let warn = Color::from_rgb8(0xfc, 0xd3, 0x4d);
    let danger = Color::from_rgb8(0xfb, 0x71, 0x85);
    let ink = border_col;

    let close_style = PillColors {
        active_bg: mint,
        idle_bg: surf,
        hover_bg: hover,
        ink,
        border: border_col,
    };

    let card_bg = Canvas::new(StickerCard {
        radius: 30.0,
        fill: surf,
        ring_col: mint,
        border_col,
        shadow_col,
        border_w: 3.0,
        ring_w: 4.0,
        shadow_dx: 4.0,
        shadow_dy: 6.0,
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let tile = |key: &str, label: &str, tint: Color, act: PowerAction| -> Element<'a, M> {
        let lbl = format!("{key}  {label}");
        button(
            container(text(lbl).size(14).color(ink))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .width(Length::Fill),
        )
        .padding([12, 16])
        .width(Length::Fill)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered { tint } else { surf })),
                text_color: ink,
                border: Border {
                    color: border_col,
                    width: if hovered { 3.0 } else { 2.5 },
                    radius: 999.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(map_msg(ViewAction::Power(act)))
        .into()
    };

    let content = container(
        column![
            row![
                sticker_badge("WIBU POWER".into(), mint, ink, border_col),
                container(pill_btn("X", false, close_style, map_msg(ViewAction::Close)))
                    .align_x(Alignment::End)
                    .width(Length::Fill),
            ]
            .align_y(Alignment::Center),
            row![
                tile("1", "Lock", mint, PowerAction::Lock),
                tile("2", "Sleep", blue, PowerAction::Sleep),
            ]
            .spacing(10),
            row![
                tile("3", "Hibernate", blue, PowerAction::Hibernate),
                tile("4", "Logout", warn, PowerAction::Logout),
            ]
            .spacing(10),
            row![
                tile("5", "Reboot", warn, PowerAction::Reboot),
                tile("6", "UEFI BIOS", mint, PowerAction::Firmware),
            ]
            .spacing(10),
            tile("7", "Shutdown", danger, PowerAction::Shutdown),
            container(
                text("Tekan angka 1-7 atau klik tombol  •  Esc batal")
                    .size(11)
                    .color(border_col),
            )
            .align_x(Alignment::Center)
            .width(Length::Fill),
        ]
        .spacing(11),
    )
    .padding([22, 24])
    .width(Length::Fill)
    .height(Length::Fill);

    iced::widget::stack![card_bg, content]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view_bar<'a, M>(
    palette: &ThemePalette,
    laptop: &LaptopStatus,
    niri: &NiriSnapshot,
    cache: &'a canvas::Cache,
    map_msg: fn(ViewAction) -> M,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let border_col = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let bar_fill = if palette.is_dark {
        hex_color(&palette.deep)
    } else {
        hex_color(&palette.light_surface)
    };
    let ring_col = if palette.is_dark {
        hex_color(&palette.light_surface_var)
    } else {
        hex_color(&palette.light_surface)
    };
    let chip_idle = hex_color(&palette.light_surface);
    let mint = hex_color(&palette.primary);
    let blue = hex_color(&palette.tertiary);
    let hover = hex_color(&palette.light_accent);
    let ink_dark = border_col;
    let bar_fg = if palette.is_dark {
        hex_color(&palette.light_surface)
    } else {
        border_col
    };

    let ws_style = PillColors {
        active_bg: mint,
        idle_bg: chip_idle,
        hover_bg: hover,
        ink: ink_dark,
        border: border_col,
    };
    let hub_style = PillColors {
        active_bg: mint,
        idle_bg: blue,
        hover_bg: hover,
        ink: ink_dark,
        border: border_col,
    };
    let pwr_style = PillColors {
        active_bg: blue,
        idle_bg: mint,
        hover_bg: hover,
        ink: ink_dark,
        border: border_col,
    };

    let bg = Canvas::new(StickerCard {
        radius: 22.0,
        fill: bar_fill,
        ring_col,
        border_col,
        shadow_col,
        border_w: 2.5,
        ring_w: 2.0,
        shadow_dx: 0.0,
        shadow_dy: 3.0,
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let mut ws_row = row![].spacing(6).align_y(Alignment::Center);
    for ws in &niri.workspaces {
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        ws_row = ws_row.push(pill_btn(
            &label,
            ws.is_focused || ws.is_active,
            ws_style,
            map_msg(ViewAction::FocusWorkspace(ws.id)),
        ));
    }

    let focused_title = niri
        .windows
        .iter()
        .find(|w| w.is_focused)
        .and_then(|w| w.app_id.as_deref().or(w.title.as_deref()))
        .unwrap_or("Wibu-Shell")
        .to_string();

    let right = row![
        sticker_badge(
            format!(
                "{}C  •  BAT {}%  •  {}%",
                laptop.telemetry.cpu_temp,
                laptop.power_supply.battery_capacity,
                laptop.backlight.percent
            ),
            chip_idle,
            ink_dark,
            border_col,
        ),
        pill_btn("Hub", false, hub_style, map_msg(ViewAction::OpenHub)),
        pill_btn("Power", false, pwr_style, map_msg(ViewAction::OpenPowerMenu)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let content = container(
        row![
            row![ws_row, text(focused_title).size(13).color(bar_fg)]
                .spacing(12)
                .align_y(Alignment::Center)
                .width(Length::FillPortion(3)),
            container(sticker_badge(local_clock_string(), chip_idle, ink_dark, border_col))
                .align_x(Alignment::Center)
                .width(Length::FillPortion(2)),
            container(right)
                .align_x(Alignment::End)
                .width(Length::FillPortion(3)),
        ]
        .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .width(Length::Fill)
    .height(Length::Fill);

    iced::widget::stack![bg, content]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub struct HubViewState<'a> {
    pub palette: &'a ThemePalette,
    pub laptop: &'a LaptopStatus,
    pub niri: &'a NiriSnapshot,
    pub depth_tilt: f32,
    pub depth_mode: &'a str,
    pub status_msg: &'a str,
    pub cache: &'a canvas::Cache,
}

fn section_box<'a, M: 'a>(
    title: &str,
    body: Element<'a, M>,
    surface: Color,
    border_col: Color,
    ink: Color,
) -> Element<'a, M> {
    container(column![text(title.to_string()).size(12).color(ink), body].spacing(8))
        .padding([11, 13])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(surface)),
            border: Border {
                color: border_col,
                width: 2.0,
                radius: 20.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub fn view_hub<'a, M>(state: HubViewState<'a>, map_msg: fn(ViewAction) -> M) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let palette = state.palette;
    let laptop = state.laptop;
    let niri = state.niri;
    let depth_tilt = state.depth_tilt;
    let depth_mode = state.depth_mode;
    let status_msg = state.status_msg;
    let cache = state.cache;

    let border_col = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let screen_col = hex_color(&palette.light_surface);
    let sub_card = Color::from_rgb8(0xf4, 0xfb, 0xfa);
    let hover = hex_color(&palette.light_accent);
    let mint = hex_color(&palette.primary);
    let blue = hex_color(&palette.tertiary);
    let body_col = hex_color(&palette.deep);
    let ink = border_col;
    let (pr, pg, pb) = hex_rgb(&palette.primary);

    let mint_pill = PillColors {
        active_bg: mint,
        idle_bg: screen_col,
        hover_bg: hover,
        ink,
        border: border_col,
    };
    let blue_pill = PillColors {
        active_bg: blue,
        idle_bg: screen_col,
        hover_bg: hover,
        ink,
        border: border_col,
    };
    let pwr_pill = PillColors {
        active_bg: mint,
        idle_bg: blue,
        hover_bg: hover,
        ink,
        border: border_col,
    };

    let mut hdr_actions = row![].spacing(6);
    if depth_mode != "flat" {
        hdr_actions = hdr_actions
            .push(pill_btn("<", false, mint_pill, map_msg(ViewAction::Tilt(depth_tilt - 0.35))))
            .push(pill_btn(">", false, mint_pill, map_msg(ViewAction::Tilt(depth_tilt + 0.35))));
    }
    hdr_actions = hdr_actions
        .push(pill_btn("Power", false, pwr_pill, map_msg(ViewAction::OpenPowerMenu)))
        .push(pill_btn("X", false, mint_pill, map_msg(ViewAction::Close)));

    let header = row![
        sticker_badge("WIBU HUB".into(), mint, ink, border_col),
        container(hdr_actions).align_x(Alignment::End).width(Length::Fill),
    ]
    .align_y(Alignment::Center)
    .spacing(8);

    let fmt_opt_w = |w: f64| -> String {
        if w >= 0.0 { format!(" ({w}W)") } else { String::new() }
    };
    let fmt_fan = |rpm: i64| -> String {
        if rpm >= 0 { format!("{rpm}") } else { "--".into() }
    };

    let telemetry_strip = sticker_badge(
        format!(
            "CPU {}C{}  •  GPU {}C{}  •  BAT {}%",
            laptop.telemetry.cpu_temp,
            fmt_opt_w(laptop.telemetry.cpu_power_w),
            laptop.telemetry.gpu_temp,
            fmt_opt_w(laptop.telemetry.gpu_power_w),
            laptop.power_supply.battery_capacity
        ),
        sub_card,
        ink,
        border_col,
    );

    let modes_row = row![
        pill_btn("Perf", laptop.mode == "performance", mint_pill, map_msg(ViewAction::SetPowerMode("performance".into()))),
        pill_btn("Balanced", laptop.mode == "balanced", mint_pill, map_msg(ViewAction::SetPowerMode("balanced".into()))),
        pill_btn("Battery", laptop.mode == "battery", mint_pill, map_msg(ViewAction::SetPowerMode("battery".into()))),
    ]
    .spacing(8);

    let fans_row = row![
        pill_btn("Balanced", laptop.fan_mode == "balanced", blue_pill, map_msg(ViewAction::SetFanMode("balanced".into()))),
        pill_btn("Quiet", laptop.fan_mode == "quiet", blue_pill, map_msg(ViewAction::SetFanMode("quiet".into()))),
        pill_btn("Silent", laptop.fan_mode == "silent", blue_pill, map_msg(ViewAction::SetFanMode("silent".into()))),
        pill_btn("Max", laptop.fan_mode == "max", mint_pill, map_msg(ViewAction::SetFanMode("max".into()))),
    ]
    .spacing(6);

    let kbd_row = row![
        pill_btn("Match", laptop.keyboard.brightness > 0 && laptop.keyboard.red == pr as i64, mint_pill, map_msg(ViewAction::SetKbdRgb(255, pr, pg, pb))),
        pill_btn("Cyan", false, mint_pill, map_msg(ViewAction::SetKbdRgb(255, 60, 220, 210))),
        pill_btn("Violet", false, mint_pill, map_msg(ViewAction::SetKbdRgb(255, 145, 70, 240))),
        pill_btn("Off", laptop.keyboard.brightness == 0, blue_pill, map_msg(ViewAction::SetKbdRgb(0, pr, pg, pb))),
        pill_btn(if laptop.keyboard.fn_lock { "FnLock" } else { "Fn" }, laptop.keyboard.fn_lock, mint_pill, map_msg(ViewAction::ToggleFnLock)),
    ]
    .spacing(6);

    let charge_row = row![
        pill_btn("40-80%", laptop.battery.charge_start == 40 && laptop.battery.charge_end == 80, mint_pill, map_msg(ViewAction::SetCharge(40, 80))),
        pill_btn("60-90%", laptop.battery.charge_start == 60 && laptop.battery.charge_end == 90, mint_pill, map_msg(ViewAction::SetCharge(60, 90))),
        pill_btn("50-100%", laptop.battery.charge_end == 100, mint_pill, map_msg(ViewAction::SetCharge(50, 100))),
    ]
    .spacing(8);

    let fans_text = if laptop.telemetry.cpu_fan < 0 && laptop.telemetry.gpu_fan < 0 {
        format!("Screen {}%  •  Fans Auto", laptop.backlight.percent)
    } else {
        format!(
            "Screen {}%  •  Fans {}/{} RPM",
            laptop.backlight.percent,
            fmt_fan(laptop.telemetry.cpu_fan),
            fmt_fan(laptop.telemetry.gpu_fan)
        )
    };
    let display_row = row![
        text(fans_text)
            .size(13)
            .color(ink)
            .width(Length::Fill),
        pill_btn("-10%", false, mint_pill, map_msg(ViewAction::StepBrightness(-10))),
        pill_btn("+10%", false, mint_pill, map_msg(ViewAction::StepBrightness(10))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut ws_row = row![].spacing(6);
    for ws in &niri.workspaces {
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        ws_row = ws_row.push(pill_btn(
            &label,
            ws.is_focused || ws.is_active,
            mint_pill,
            map_msg(ViewAction::FocusWorkspace(ws.id)),
        ));
    }

    let windows_col = niri.windows.iter().take(5).fold(column![].spacing(5), |col, w| {
        let app = w.app_id.as_deref().unwrap_or("window");
        let title = w.title.as_deref().unwrap_or("");
        let short = if title.chars().count() > 34 {
            let cut: String = title.chars().take(34).collect();
            format!("{app} — {cut}...")
        } else {
            format!("{app} — {title}")
        };
        let wid = w.id;
        col.push(pill_btn(
            &short,
            w.is_focused,
            blue_pill,
            map_msg(ViewAction::FocusWindow(wid)),
        ))
    });

    let left_pad = if depth_mode != "flat" && depth_tilt > 0.0 {
        26.0 + (depth_tilt * 10.0)
    } else {
        26.0
    };
    let right_pad = if depth_mode != "flat" && depth_tilt < 0.0 {
        28.0 + (depth_tilt.abs() * 10.0)
    } else {
        28.0
    };

    let inner = scrollable(
        column![
            header,
            telemetry_strip,
            section_box("POWER & FAN", column![modes_row, fans_row].spacing(8).into(), sub_card, border_col, ink),
            section_box("KEYBOARD RGB & BATTERY", column![kbd_row, charge_row].spacing(8).into(), sub_card, border_col, ink),
            section_box("DISPLAY & SENSORS", display_row.into(), sub_card, border_col, ink),
            section_box(
                &format!("NIRI ({})", niri.focused_output.as_deref().unwrap_or("eDP-1")),
                column![ws_row, windows_col].spacing(8).into(),
                sub_card,
                border_col,
                ink,
            ),
            container(
                text(if status_msg.is_empty() {
                    "Esc: tutup  •  Panah Kiri/Kanan: tilt 2.5D  •  Wibu-Shell"
                } else {
                    status_msg
                })
                .size(11)
                .color(ink),
            )
            .align_x(Alignment::Center)
            .width(Length::Fill),
        ]
        .spacing(10)
        .padding(Padding {
            top: 30.0,
            right: right_pad,
            bottom: 26.0,
            left: left_pad,
        }),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    let bezel = Canvas::new(Bezel25D {
        tilt: if depth_mode == "flat" { 0.0 } else { depth_tilt },
        body_col,
        screen_col,
        border_col,
        shadow_col,
        accent_col: mint,
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    iced::widget::stack![bezel, inner]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
