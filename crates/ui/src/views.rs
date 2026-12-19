use crate::config::local_clock_string;
use crate::theme::{Bezel25D, chip_btn, hex_color, hex_rgb};
use iced::widget::canvas::Canvas;
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length};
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

pub fn view_osd<'a, M>(
    palette: &ThemePalette,
    title: &'a str,
    value: Option<u8>,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let bg = hex_color(&palette.surface_mid);
    let border = hex_color(&palette.primary);
    let track = hex_color(&palette.surface_high);
    let fg = hex_color(&palette.fg);
    let sub = hex_color(&palette.muted_hi);

    let val_text = value.map(|v| format!("{v}%")).unwrap_or_else(|| "OK".into());
    let pct = value.unwrap_or(100).clamp(1, 100);

    let bar = container(
        container(text(""))
            .width(Length::FillPortion(pct as u16))
            .height(8)
            .style(move |_| container::Style {
                background: Some(Background::Color(border)),
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(8)
    .style(move |_| container::Style {
        background: Some(Background::Color(track)),
        border: Border {
            radius: 4.0.into(),
            ..Default::default()
        },
        ..Default::default()
    });

    container(
        column![
            row![
                text(title).size(15).color(fg),
                container(text(val_text).size(14).color(border))
                    .align_x(Alignment::End)
                    .width(Length::Fill),
            ]
            .align_y(Alignment::Center),
            bar,
            text("Wibu-Shell Iced OSD").size(11).color(sub),
        ]
        .spacing(6),
    )
    .padding([12, 18])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 2.0,
            radius: 18.0.into(),
        },
        ..Default::default()
    })
    .into()
}

pub fn view_powermenu<'a, M>(
    palette: &ThemePalette,
    map_msg: fn(ViewAction) -> M,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let bg = hex_color(&palette.bg);
    let surf = hex_color(&palette.surface_mid);
    let pri = hex_color(&palette.primary);
    let red = hex_color(&palette.red);
    let yel = hex_color(&palette.yellow);
    let ter = hex_color(&palette.tertiary);
    let fg = hex_color(&palette.fg);
    let sub = hex_color(&palette.muted_hi);

    let tile = |key: &str, label: &str, accent: Color, act: PowerAction| -> Element<'a, M> {
        let lbl = format!("[{key}] {label}");
        button(
            container(text(lbl).size(14).color(fg))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .width(Length::Fill),
        )
        .padding([12, 14])
        .width(Length::Fill)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered { accent } else { surf })),
                text_color: fg,
                border: Border {
                    color: accent,
                    width: if hovered { 2.0 } else { 1.2 },
                    radius: 14.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(map_msg(ViewAction::Power(act)))
        .into()
    };

    container(
        column![
            row![
                text("WIBU POWER MENU").size(16).color(pri),
                container(chip_btn("Esc", false, pri, bg, surf, fg, map_msg(ViewAction::Close)))
                    .align_x(Alignment::End)
                    .width(Length::Fill),
            ]
            .align_y(Alignment::Center),
            row![
                tile("1", "Lock", pri, PowerAction::Lock),
                tile("2", "Sleep", ter, PowerAction::Sleep),
            ]
            .spacing(10),
            row![
                tile("3", "Hibernate", ter, PowerAction::Hibernate),
                tile("4", "Logout", yel, PowerAction::Logout),
            ]
            .spacing(10),
            row![
                tile("5", "Reboot", yel, PowerAction::Reboot),
                tile("6", "UEFI BIOS", pri, PowerAction::Firmware),
            ]
            .spacing(10),
            tile("7", "Shutdown", red, PowerAction::Shutdown),
            text("Tekan angka 1-7 atau klik tombol • Esc untuk batal")
                .size(11)
                .color(sub),
        ]
        .spacing(10),
    )
    .padding(20)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: pri,
            width: 2.0,
            radius: 22.0.into(),
        },
        ..Default::default()
    })
    .into()
}

pub fn view_bar<'a, M>(
    palette: &ThemePalette,
    laptop: &LaptopStatus,
    niri: &NiriSnapshot,
    map_msg: fn(ViewAction) -> M,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let bg = hex_color(&palette.surface);
    let surf = hex_color(&palette.surface_high);
    let pri = hex_color(&palette.primary);
    let on_pri = hex_color(&palette.on_primary);
    let fg = hex_color(&palette.fg);
    let sub = hex_color(&palette.muted_hi);
    let border = hex_color(&palette.border);

    let mut ws_row = row![].spacing(5).align_y(Alignment::Center);
    for ws in &niri.workspaces {
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        ws_row = ws_row.push(chip_btn(
            &label,
            ws.is_focused || ws.is_active,
            pri,
            on_pri,
            surf,
            fg,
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
        text(format!(
            "{}C • BAT {}% • {}%",
            laptop.telemetry.cpu_temp,
            laptop.power_supply.battery_capacity,
            laptop.backlight.percent
        ))
        .size(12)
        .color(sub),
        chip_btn("Hub", false, pri, on_pri, surf, fg, map_msg(ViewAction::OpenHub)),
        chip_btn("Power", false, pri, on_pri, surf, fg, map_msg(ViewAction::OpenPowerMenu)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(
        row![
            row![ws_row, text(focused_title).size(12).color(fg)]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::FillPortion(3)),
            container(text(local_clock_string()).size(13).color(pri))
                .align_x(Alignment::Center)
                .width(Length::FillPortion(2)),
            container(right)
                .align_x(Alignment::End)
                .width(Length::FillPortion(3)),
        ]
        .align_y(Alignment::Center),
    )
    .padding([4, 14])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.5,
            radius: 14.0.into(),
        },
        ..Default::default()
    })
    .into()
}

pub struct HubViewState<'a> {
    pub palette: &'a ThemePalette,
    pub laptop: &'a LaptopStatus,
    pub niri: &'a NiriSnapshot,
    pub depth_tilt: f32,
    pub depth_mode: &'a str,
    pub status_msg: &'a str,
    pub cache: &'a iced::widget::canvas::Cache,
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
    let fg = hex_color(&palette.fg);
    let sub = hex_color(&palette.muted_hi);
    let pri = hex_color(&palette.primary);
    let on_pri = hex_color(&palette.on_primary);
    let card_bg = hex_color(&palette.surface_mid);
    let surf_hi = hex_color(&palette.surface_high);
    let border_col = hex_color(&palette.border);
    let (pr, pg, pb) = hex_rgb(&palette.primary);

    let mut hdr_actions = row![].spacing(6);
    if depth_mode != "flat" {
        hdr_actions = hdr_actions
            .push(chip_btn("<", false, pri, on_pri, surf_hi, fg, map_msg(ViewAction::Tilt(depth_tilt - 0.35))))
            .push(chip_btn(">", false, pri, on_pri, surf_hi, fg, map_msg(ViewAction::Tilt(depth_tilt + 0.35))));
    }
    hdr_actions = hdr_actions
        .push(chip_btn("Power", false, pri, on_pri, surf_hi, fg, map_msg(ViewAction::OpenPowerMenu)))
        .push(chip_btn("X", false, pri, on_pri, surf_hi, fg, map_msg(ViewAction::Close)));

    let header = row![
        column![
            text("WIBU CONTROL HUB").size(16).color(pri),
            text(format!(
                "CPU {}C {}W  •  GPU {}C {}W",
                laptop.telemetry.cpu_temp,
                laptop.telemetry.cpu_power_w,
                laptop.telemetry.gpu_temp,
                laptop.telemetry.gpu_power_w
            ))
            .size(12)
            .color(sub),
        ]
        .spacing(2)
        .width(Length::Fill),
        hdr_actions,
    ]
    .align_y(Alignment::Center)
    .spacing(8);

    let modes_row = row![
        chip_btn("Perf", laptop.mode == "performance", pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetPowerMode("performance".into()))),
        chip_btn("Balanced", laptop.mode == "balanced", pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetPowerMode("balanced".into()))),
        chip_btn("Battery", laptop.mode == "battery", pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetPowerMode("battery".into()))),
    ]
    .spacing(8);

    let fans_row = row![
        chip_btn("Balanced", laptop.fan_mode == "balanced", pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetFanMode("balanced".into()))),
        chip_btn("Quiet", laptop.fan_mode == "quiet", pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetFanMode("quiet".into()))),
        chip_btn("Silent", laptop.fan_mode == "silent", pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetFanMode("silent".into()))),
        chip_btn("Max", laptop.fan_mode == "max", pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetFanMode("max".into()))),
    ]
    .spacing(8);

    let kbd_row = row![
        chip_btn("Match", laptop.keyboard.brightness > 0 && laptop.keyboard.red == pr as i64, pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetKbdRgb(255, pr, pg, pb))),
        chip_btn("Cyan", false, pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetKbdRgb(255, 60, 220, 210))),
        chip_btn("Violet", false, pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetKbdRgb(255, 145, 70, 240))),
        chip_btn("Off", laptop.keyboard.brightness == 0, pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetKbdRgb(0, pr, pg, pb))),
        chip_btn(if laptop.keyboard.fn_lock { "FnLock ON" } else { "FnLock" }, laptop.keyboard.fn_lock, pri, on_pri, surf_hi, fg, map_msg(ViewAction::ToggleFnLock)),
    ]
    .spacing(6);

    let charge_row = row![
        chip_btn("40-80%", laptop.battery.charge_start == 40 && laptop.battery.charge_end == 80, pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetCharge(40, 80))),
        chip_btn("60-90%", laptop.battery.charge_start == 60 && laptop.battery.charge_end == 90, pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetCharge(60, 90))),
        chip_btn("50-100%", laptop.battery.charge_end == 100, pri, on_pri, surf_hi, fg, map_msg(ViewAction::SetCharge(50, 100))),
    ]
    .spacing(8);

    let hw_card = container(
        column![
            text(format!(
                "Battery: {}% ({})  •  Fan: {}/{} RPM",
                laptop.power_supply.battery_capacity,
                laptop.power_supply.battery_status,
                laptop.telemetry.cpu_fan,
                laptop.telemetry.gpu_fan
            ))
            .size(13)
            .color(fg),
            row![
                text(format!("Screen: {}%", laptop.backlight.percent)).size(13).color(sub),
                chip_btn("-10%", false, pri, on_pri, surf_hi, fg, map_msg(ViewAction::StepBrightness(-10))),
                chip_btn("+10%", false, pri, on_pri, surf_hi, fg, map_msg(ViewAction::StepBrightness(10))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(12)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(card_bg)),
        border: Border {
            color: border_col,
            width: 1.5,
            radius: 14.0.into(),
        },
        ..Default::default()
    });

    let mut ws_row = row![].spacing(6);
    for ws in &niri.workspaces {
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        ws_row = ws_row.push(chip_btn(
            &label,
            ws.is_focused || ws.is_active,
            pri,
            on_pri,
            surf_hi,
            fg,
            map_msg(ViewAction::FocusWorkspace(ws.id)),
        ));
    }

    let windows_col = niri.windows.iter().take(6).fold(column![].spacing(4), |col, w| {
        let app = w.app_id.as_deref().unwrap_or("window");
        let title = w.title.as_deref().unwrap_or("");
        let line = format!("• {app}: {title}");
        let wid = w.id;
        col.push(
            button(text(line).size(12).color(if w.is_focused { pri } else { sub }))
                .padding([3, 6])
                .style(|_, _| button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(map_msg(ViewAction::FocusWindow(wid))),
        )
    });

    let inner = scrollable(
        column![
            header,
            text("Power Profile").size(12).color(sub),
            modes_row,
            text("Fan Curve").size(12).color(sub),
            fans_row,
            text("Keyboard RGB & Fn-Lock").size(12).color(sub),
            kbd_row,
            text("Battery Charge Limit").size(12).color(sub),
            charge_row,
            hw_card,
            text(format!("Niri Workspaces ({})", niri.focused_output.as_deref().unwrap_or("Niri")))
                .size(12)
                .color(sub),
            ws_row,
            text("Open Windows (klik untuk fokus)").size(12).color(sub),
            windows_col,
            text(if status_msg.is_empty() {
                "Esc: close • Arrows: 2.5D bezel tilt • Tiny-Skia"
            } else {
                status_msg
            })
            .size(11)
            .color(sub),
        ]
        .spacing(10)
        .padding([26, 28]),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    let bezel = Canvas::new(Bezel25D {
        tilt: if depth_mode == "flat" { 0.0 } else { depth_tilt },
        bg: hex_color(&palette.bg),
        surface: hex_color(&palette.surface),
        border: pri,
        accent: hex_color(&palette.tertiary),
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    iced::widget::stack![bezel, inner]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
