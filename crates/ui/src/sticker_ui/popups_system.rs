use super::*;
use iced::widget::column;

pub(super) fn popup_resources<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let ex = args.extras;
            let tel = &args.laptop.telemetry;
            let (cpu_word, cpu_col, _) = load_tier(ex.cpu_pct, c);
            let (mem_word, mem_col, _) = load_tier(ex.ram_pct, c);

            let cpu_plate = sekai_hero_plate(
                column![
                    row![
                        ms_icon_box("\u{E9E4}", 16.0, c.on_accent, 18.0, 18.0),
                        text("CPU LOAD").font(BOLD_FONT).size(10.5).color(c.on_accent),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    sticker_text(
                        format!("{}%", ex.cpu_pct),
                        32.0,
                        116.0,
                        42.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                    sekai_chip_pill(
                        text(cpu_word).font(BOLD_FONT).size(9.5).color(c.ring_white).into(),
                        Background::Color(c.chip_fill),
                        9.0,
                        [2, 8],
                        c,
                    ),
                ]
                .spacing(3)
                .padding([8, 12])
                .into(),
                116.0,
                mix_col(cpu_col, c.ring_white, 0.22),
                cpu_col,
                16.0,
                c,
            );

            let mem_plate = sekai_hero_plate(
                column![
                    row![
                        ms_icon_box("\u{E322}", 16.0, c.on_accent, 18.0, 18.0),
                        text("RAM LOAD").font(BOLD_FONT).size(10.5).color(c.on_accent),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    sticker_text(
                        format!("{}%", ex.ram_pct),
                        32.0,
                        116.0,
                        42.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                    sekai_chip_pill(
                        text(mem_word).font(BOLD_FONT).size(9.5).color(c.ring_white).into(),
                        Background::Color(c.chip_fill),
                        9.0,
                        [2, 8],
                        c,
                    ),
                ]
                .spacing(3)
                .padding([8, 12])
                .into(),
                116.0,
                mix_col(mem_col, c.ring_white, 0.22),
                mem_col,
                16.0,
                c,
            );

            let gauge_block = |lbl: &'static str, pct: u8, col: Color| -> Element<'a, M> {
                column![
                    row![
                        sekai_diamond(7.0, col, Color::TRANSPARENT),
                        text(lbl).font(BOLD_FONT).size(10.5).color(c.ink_sub),
                        Space::new().width(Length::Fill),
                        text(format!("{pct}%")).font(BOLD_FONT).size(11.5).color(c.ink),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sekai_slanted_gauge(
                        pct as f32,
                        mix_col(col, c.ring_white, 0.25),
                        col,
                        c.surface_hover,
                        c.line,
                        16.0,
                    ),
                ]
                .spacing(4)
                .into()
            };

            let meta_row = row![
                sekai_glossy_tile(
                    column![
                        text("MEMORY").font(BOLD_FONT).size(9.0).color(c.ink_sub),
                        text(format!("{:.1} / {:.1} GB", ex.mem_used_gb, ex.mem_total_gb))
                            .font(BOLD_FONT)
                            .size(12.5)
                            .color(c.ink),
                    ]
                    .spacing(2)
                    .into(),
                    [7, 10],
                    c,
                ),
                sekai_glossy_tile(
                    column![
                        text("THERMALS").font(BOLD_FONT).size(9.0).color(c.ink_sub),
                        text(format!("CPU {}°C · GPU {}°C", tel.cpu_temp, tel.gpu_temp))
                            .font(BOLD_FONT)
                            .size(12.5)
                            .color(c.ink),
                    ]
                    .spacing(2)
                    .into(),
                    [7, 10],
                    c,
                ),
            ]
            .spacing(8);

            let btop_btn = sekai_pill_btn(
                row![
                    ms_icon_box("\u{E868}", 16.0, c.on_accent, 18.0, 18.0),
                    text("Open System Monitor")
                        .font(BOLD_FONT)
                        .size(12.5)
                        .color(c.on_accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                v_grad(c.accent_mint, c.accent_cyan),
                14.0,
                [8, 12],
                c,
                map_msg(ViewAction::RunCommand("monitor")),
            );

            let card = mouse_area(sekai_card(
                column![
                    row![cpu_plate, mem_plate].spacing(10),
                    gauge_block("CPU UTILIZATION", ex.cpu_pct, cpu_col),
                    gauge_block("RAM UTILIZATION", ex.ram_pct, mem_col),
                    meta_row,
                    btop_btn,
                ]
                .spacing(10)
                .into(),
                352.0,
                14,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 18.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .into(),
            )
}

pub(super) fn popup_battery<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let cap = args.laptop.power_supply.battery_capacity.clamp(0, 100) as u8;
            let ac = args.laptop.power_supply.ac_online;
            let (word, tier_col) = bat_tier(cap, ac, c);

            // SekaiPlate Hero Header (BatteryPopup.qml life-gauge look!)
            let beat_diamonds = row![
                sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                sekai_diamond(7.0, Color { a: 0.65, ..c.on_accent }, Color::TRANSPARENT),
                sekai_diamond(7.0, Color { a: 0.35, ..c.on_accent }, Color::TRANSPARENT),
            ]
            .spacing(4);

            let plate_inner = row![
                column![
                    sticker_text(
                        format!("{cap}%"),
                        44.0,
                        136.0,
                        54.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                    row![
                        ms_icon_box(battery_icon_cp(cap, ac), 16.0, c.on_accent, 18.0, 16.0),
                        text(if ac { "Charging · AC" } else { "On Battery" })
                            .font(BOLD_FONT)
                            .size(12.0)
                            .color(c.on_accent),
                        Space::new().width(4),
                        beat_diamonds,
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                ]
                .spacing(2)
                .width(Length::Fill),
                sekai_tilted_stamp(
                    "",
                    word,
                    -6.0,
                    c.chip_fill,
                    c.ring_white,
                    tier_col,
                    110.0,
                    50.0,
                    c,
                ),
            ]
            .padding([10, 14])
            .align_y(Alignment::Center);

            let plate = sekai_hero_plate(
                plate_inner.into(),
                108.0,
                mix_col(tier_col, c.ring_white, 0.24),
                tier_col,
                18.0,
                c,
            );

            // 10-Segment Slanted Life Gauge inside recessed track
            let gauge_box = container(
                column![
                    row![
                        sekai_diamond(7.0, tier_col, Color::TRANSPARENT),
                        text("LIFE GAUGE").font(BOLD_FONT).size(10.0).color(c.ink_sub),
                        Space::new().width(Length::Fill),
                        text(format!("{cap} / 100")).font(BOLD_FONT).size(10.5).color(c.ink),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sekai_slanted_gauge(
                        cap as f32,
                        mix_col(tier_col, c.ring_white, 0.25),
                        tier_col,
                        c.chip_fill,
                        c.line,
                        18.0,
                    ),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding([9, 11])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color { a: 0.25, ..c.surface_divider },
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

            // 3 Double-Outlined Power Profile Keycaps (Saver / Balanced / Perf)
            let cur_mode = args.laptop.mode.as_str();
            let mode_key = |id: &'static str, lbl: &'static str| -> Element<'a, M> {
                let on = cur_mode == id;
                sekai_pill_btn(
                    text(lbl)
                        .font(BOLD_FONT)
                        .size(12.0)
                        .color(if on { c.on_accent } else { c.ink })
                        .into(),
                    if on {
                        v_grad(c.accent_mint, c.accent_cyan)
                    } else {
                        Background::Color(c.chip_fill)
                    },
                    13.0,
                    [7, 6],
                    c,
                    map_msg(ViewAction::SetPowerMode(id.into())),
                )
            };

            let guard = row![
                sekai_glossy_tile(
                    column![
                        text("CHARGE GUARD").font(BOLD_FONT).size(9.0).color(c.ink_sub),
                        text(format!(
                            "{}–{}%",
                            args.laptop.battery.charge_start, args.laptop.battery.charge_end
                        ))
                        .font(BOLD_FONT)
                        .size(13.5)
                        .color(c.ink),
                    ]
                    .spacing(2)
                    .into(),
                    [7, 10],
                    c,
                ),
                sekai_glossy_tile(
                    column![
                        text(if args.laptop.tccd_available {
                            format!("TCCD · {}", args.laptop.fan_mode.to_ascii_uppercase())
                        } else {
                            "FAN PROFILE".to_string()
                        })
                        .font(BOLD_FONT)
                        .size(9.0)
                        .wrapping(text::Wrapping::None)
                        .color(c.ink_sub),
                        text(if args.laptop.tccd_available && !args.laptop.active_profile_name.is_empty() {
                            let name = args.laptop.active_profile_name.as_str();
                            if name.chars().count() > 14 {
                                let short: String = name.chars().take(13).collect();
                                format!("{short}…")
                            } else {
                                name.to_string()
                            }
                        } else {
                            args.laptop.fan_mode.to_ascii_uppercase()
                        })
                        .font(BOLD_FONT)
                        .size(12.5)
                        .wrapping(text::Wrapping::None)
                        .color(c.accent_mint),
                    ]
                    .spacing(2)
                    .into(),
                    [7, 10],
                    c,
                ),
            ]
            .spacing(8);

            let hub_btn = sekai_pill_btn(
                row![
                    ms_icon_box("\u{E429}", 17.0, c.on_accent, 18.0, 18.0),
                    text("Open Control Hub")
                        .font(BOLD_FONT)
                        .size(13.0)
                        .color(c.on_accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                v_grad(c.accent_mint, c.accent_cyan),
                14.0,
                [8, 12],
                c,
                map_msg(ViewAction::OpenHub),
            );

            let card = mouse_area(sekai_card(
                column![
                    plate,
                    gauge_box,
                    row![
                        mode_key("battery", "Saver"),
                        mode_key("balanced", "Balanced"),
                        mode_key("performance", "Perf"),
                    ]
                    .spacing(7),
                    guard,
                    hub_btn,
                ]
                .spacing(10)
                .into(),
                350.0,
                14,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 18.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .into(),
            )
}

pub(super) fn popup_tray<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let mut body_col = column![].spacing(6);
            if let Some((svc, mpath, title)) = args.tray_menu_target {
                let back_btn = sekai_pill_btn(
                    row![
                        ms_icon_box("\u{e5c4}", 15.0, c.ring_white, 16.0, 16.0),
                        text("Back").font(BOLD_FONT).size(11.0).color(c.ring_white),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                    Background::Color(c.chip_fill),
                    11.0,
                    [4, 10],
                    c,
                    map_msg(ViewAction::TrayMenuBack),
                );
                let header = sekai_hero_plate(
                    row![
                        back_btn,
                        column![
                            text("TRAY MENU")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.on_accent),
                            text(truncate_chars(title, 24))
                                .font(BOLD_FONT)
                                .size(15.5)
                                .color(c.on_accent),
                        ]
                        .spacing(1),
                    ]
                    .spacing(10)
                    .padding([8, 12])
                    .align_y(Alignment::Center)
                    .into(),
                    60.0,
                    c.accent_mint,
                    c.accent_cyan,
                    15.0,
                    c,
                );
                body_col = body_col.push(header);

                fn push_menu_entries<'b, M: Clone + 'b>(
                    mut col: iced::widget::Column<'b, M>,
                    entries: &'b [TrayMenuEntry],
                    svc: &str,
                    mpath: &str,
                    depth: u16,
                    c: SekaiPalette,
                    map_msg: fn(ViewAction) -> M,
                ) -> iced::widget::Column<'b, M> {
                    for ent in entries {
                        if ent.is_separator {
                            col = col.push(
                                container(Space::new().width(Length::Fill).height(1.0))
                                    .padding([2, 8])
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(Color {
                                            a: 0.35,
                                            ..c.surface_divider
                                        })),
                                        ..Default::default()
                                    }),
                            );
                            continue;
                        }
                        if ent.label.trim().is_empty() && ent.children.is_empty() {
                            continue;
                        }
                        let toggle_glyph = match (ent.toggle_type.as_str(), ent.toggle_state) {
                            ("checkmark", 1) => Some("\u{e834}"),
                            ("checkmark", _) => Some("\u{e835}"),
                            ("radio", 1) => Some("\u{e837}"),
                            ("radio", _) => Some("\u{e836}"),
                            _ => None,
                        };
                        let mut label_row = row![].spacing(6).align_y(Alignment::Center);
                        if depth > 0 {
                            label_row = label_row.push(Space::new().width((depth * 12) as f32));
                            label_row = label_row.push(sekai_diamond(
                                5.0,
                                c.accent_cyan,
                                Color::TRANSPARENT,
                            ));
                        }
                        if let Some(tg) = toggle_glyph {
                            label_row = label_row.push(ms_icon_box(
                                tg,
                                15.0,
                                if ent.toggle_state == 1 {
                                    c.accent_mint
                                } else {
                                    c.ink_sub
                                },
                                16.0,
                                16.0,
                            ));
                        }
                        label_row = label_row.push(
                            text(truncate_chars(&ent.label, 34))
                                .size(12.0)
                                .font(BOLD_FONT)
                                .color(if ent.enabled { c.ink } else { c.ink_sub }),
                        );
                        let row_btn = button(label_row)
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(move |_, st| {
                                let hov = ent.enabled && matches!(st, button::Status::Hovered);
                                button::Style {
                                    background: Some(Background::Color(if hov {
                                        mix_col(c.surface_hover, c.accent_cyan, 0.28)
                                    } else {
                                        c.surface_hover
                                    })),
                                    border: Border {
                                        color: if hov {
                                            c.accent_mint
                                        } else {
                                            Color {
                                                a: 0.25,
                                                ..c.surface_divider
                                            }
                                        },
                                        width: 1.0,
                                        radius: 9.0.into(),
                                    },
                                    ..Default::default()
                                }
                            });
                        let row_el: Element<'b, M> = if ent.enabled && ent.children.is_empty() {
                            row_btn
                                .on_press(map_msg(ViewAction::TrayMenuClick {
                                    service: svc.to_string(),
                                    menu_path: mpath.to_string(),
                                    id: ent.id,
                                }))
                                .into()
                        } else {
                            row_btn.into()
                        };
                        col = col.push(row_el);
                        if !ent.children.is_empty() {
                            col = push_menu_entries(
                                col,
                                &ent.children,
                                svc,
                                mpath,
                                depth + 1,
                                c,
                                map_msg,
                            );
                        }
                    }
                    col
                }

                let menu_col = if args.tray_menu_entries.is_empty() {
                    column![
                        container(
                            text("Memuat menu atau tidak ada item...")
                                .size(12.0)
                                .color(c.ink_sub),
                        )
                        .width(Length::Fill)
                        .padding([20, 8])
                        .align_x(Alignment::Center)
                    ]
                } else {
                    push_menu_entries(
                        column![].spacing(4),
                        args.tray_menu_entries,
                        svc,
                        mpath,
                        0,
                        c,
                        map_msg,
                    )
                };
                body_col = body_col.push(
                    scrollable(menu_col)
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::hidden(),
                        ))
                        .height(Length::Fixed(270.0))
                        .width(Length::Fill),
                );
            } else {
                let header = sekai_hero_plate(
                    row![
                        column![
                            row![
                                sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                                text("SYSTEM TRAY")
                                    .font(BOLD_FONT)
                                    .size(9.5)
                                    .color(c.on_accent),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                            sticker_text(
                                format!("{} apps", args.tray.items.len()),
                                20.0,
                                150.0,
                                28.0,
                                c.number_fill,
                                c.ring_white,
                                c.line,
                                iced::alignment::Horizontal::Left,
                            ),
                        ]
                        .spacing(0),
                        Space::new().width(Length::Fill),
                        sekai_chip_pill(
                            text("SNI · DBusMenu")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.ring_white)
                                .into(),
                            Background::Color(c.chip_fill),
                            10.0,
                            [3, 8],
                            c,
                        ),
                    ]
                    .spacing(8)
                    .padding([8, 12])
                    .align_y(Alignment::Center)
                    .into(),
                    62.0,
                    c.accent_mint,
                    c.accent_cyan,
                    15.0,
                    c,
                );
                body_col = body_col.push(header);

                let mut items_col = column![].spacing(5);
                if args.tray.items.is_empty() {
                    items_col = items_col.push(
                        container(
                            text("No active tray apps yet (Vesktop, Steam, OBS, etc.)")
                                .size(12.0)
                                .color(c.ink_sub),
                        )
                        .width(Length::Fill)
                        .padding([22, 8])
                        .align_x(Alignment::Center),
                    );
                } else {
                    for it in &args.tray.items {
                        let icon_el: Element<'a, M> = match it
                            .icon_path
                            .as_deref()
                            .and_then(|p| args.tray_icons.get(p))
                        {
                            Some(ActiveAppIcon::Png(h)) => iced::widget::image(h.clone())
                                .width(22)
                                .height(22)
                                .content_fit(ContentFit::Contain)
                                .into(),
                            Some(ActiveAppIcon::Svg(h)) => iced::widget::svg(h.clone())
                                .width(22)
                                .height(22)
                                .content_fit(ContentFit::Contain)
                                .into(),
                            _ => container(
                                text(
                                    it.title
                                        .chars()
                                        .next()
                                        .unwrap_or('T')
                                        .to_ascii_uppercase()
                                        .to_string(),
                                )
                                .font(BOLD_FONT)
                                .size(12.0)
                                .color(c.on_accent),
                            )
                            .width(22)
                            .height(22)
                            .center_x(22)
                            .center_y(22)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.accent_mint)),
                                border: Border {
                                    radius: 6.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .into(),
                        };
                        let attn = it.status.eq_ignore_ascii_case("NeedsAttention");
                        let click_msg = if it.item_is_menu
                            && let Some(mp) = &it.menu_path
                        {
                            ViewAction::TrayOpenMenu {
                                service: it.service.clone(),
                                menu_path: mp.clone(),
                                title: it.title.clone(),
                            }
                        } else {
                            ViewAction::TrayActivate {
                                service: it.service.clone(),
                                path: it.path.clone(),
                                secondary: false,
                            }
                        };
                        let main_btn = button(
                            row![
                                icon_el,
                                column![
                                    text(truncate_chars(&it.title, 24))
                                        .font(BOLD_FONT)
                                        .size(12.0)
                                        .color(c.ink),
                                    text(if attn {
                                        "Perlu perhatian"
                                    } else if it.pinned {
                                        "Disematkan di Top Bar"
                                    } else {
                                        "Tray aktif"
                                    })
                                    .size(9.5)
                                    .color(if attn { c.coral } else { c.ink_sub }),
                                ]
                                .spacing(1)
                                .width(Length::Fill),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([6, 9])
                        .on_press(map_msg(click_msg))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    mix_col(c.surface_hover, c.accent_cyan, 0.24)
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if attn {
                                        c.coral
                                    } else if hov {
                                        c.accent_mint
                                    } else {
                                        c.surface_divider
                                    },
                                    width: 1.1,
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            }
                        });

                        let pin_btn = button(ms_icon_box(
                            if it.pinned { "\u{f10d}" } else { "\u{f026}" },
                            15.0,
                            if it.pinned { c.accent_mint } else { c.ink_sub },
                            26.0,
                            28.0,
                        ))
                        .padding(0)
                        .on_press(map_msg(ViewAction::TrayTogglePin(it.id.clone())))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    c.surface_hover
                                } else {
                                    c.chip_fill
                                })),
                                border: Border {
                                    color: c.surface_divider,
                                    width: 1.0,
                                    radius: 8.0.into(),
                                },
                                ..Default::default()
                            }
                        });

                        let mut r = row![main_btn, pin_btn]
                            .spacing(5)
                            .align_y(Alignment::Center);
                        if let Some(mp) = &it.menu_path {
                            let menu_btn = button(ms_icon_box(
                                "\u{e5cc}",
                                16.0,
                                c.ring_white,
                                26.0,
                                28.0,
                            ))
                            .padding(0)
                            .on_press(map_msg(ViewAction::TrayOpenMenu {
                                service: it.service.clone(),
                                menu_path: mp.clone(),
                                title: it.title.clone(),
                            }))
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered);
                                button::Style {
                                    background: Some(Background::Color(if hov {
                                        mix_col(c.chip_fill, c.accent_cyan, 0.30)
                                    } else {
                                        c.chip_fill
                                    })),
                                    border: Border {
                                        color: c.surface_divider,
                                        width: 1.0,
                                        radius: 8.0.into(),
                                    },
                                    ..Default::default()
                                }
                            });
                            r = r.push(menu_btn);
                        }
                        items_col = items_col.push(r);
                    }
                }
                if args.tray.items.is_empty() {
                    body_col = body_col.push(
                        container(
                            text("No active tray apps yet (Vesktop, Steam, OBS, etc.)")
                                .size(11.5)
                                .color(c.ink_sub),
                        )
                        .width(Length::Fill)
                        .padding([16, 8])
                        .align_x(Alignment::Center),
                    );
                } else {
                    body_col = body_col.push(
                        scrollable(items_col)
                            .direction(scrollable::Direction::Vertical(
                                scrollable::Scrollbar::hidden(),
                            ))
                            .height(Length::Fixed(240.0))
                            .width(Length::Fill),
                    );
                }
            }

            let card = mouse_area(sekai_card(body_col.into(), 348.0, 12, c))
                .on_press(map_msg(ViewAction::Noop));

            Some(
                container(card)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 112.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .align_x(Alignment::End)
                    .into(),
            )
}

pub(super) fn popup_privacy<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let p = args.privacy;
            let count = p.mic_apps.len() + p.audio_apps.len() + p.screen_apps.len();
            let header = sekai_hero_plate(
                row![
                    column![
                        row![
                            sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                            text("PRIVACY GUARD")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.on_accent),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                        sticker_text(
                            if count == 0 {
                                "Aman".into()
                            } else {
                                format!("{count} aktif")
                            },
                            20.0,
                            116.0,
                            28.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Left,
                        ),
                    ]
                    .spacing(0),
                    Space::new().width(Length::Fill),
                    container(sekai_pill_btn(
                        row![
                            ms_icon_box(
                                if p.mic_muted { "\u{e02b}" } else { "\u{e029}" },
                                15.0,
                                c.ring_white,
                                16.0,
                                16.0,
                            ),
                            text(if p.mic_muted { "Unmute" } else { "Mute Mic" })
                                .font(BOLD_FONT)
                                .size(10.5)
                                .color(c.ring_white)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center)
                        .into(),
                        Background::Color(c.chip_fill),
                        11.0,
                        [5, 10],
                        c,
                        map_msg(ViewAction::ToggleMic),
                    ))
                    .width(108.0),
                ]
                .spacing(8)
                .padding([8, 12])
                .align_y(Alignment::Center)
                .into(),
                64.0,
                if p.any_live() {
                    mix_col(c.coral, c.ring_white, 0.20)
                } else {
                    c.accent_mint
                },
                if p.any_live() { c.coral } else { c.accent_cyan },
                15.0,
                c,
            );

            let section = |cp: &'static str, title: &'static str, apps: &[String], col: Color| -> Element<'a, M> {
                let has_apps = !apps.is_empty();
                let body = if !has_apps {
                    "No active apps".to_string()
                } else {
                    apps.join(" · ")
                };
                container(
                    row![
                        ms_icon_box(cp, 18.0, if !has_apps { c.ink_sub } else { col }, 24.0, 24.0),
                        column![
                            text(title).font(BOLD_FONT).size(11.5).color(c.ink),
                            text(body)
                                .size(10.5)
                                .color(if !has_apps { c.ink_sub } else { col }),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: if !has_apps { c.surface_divider } else { col },
                        width: 1.1,
                        radius: 11.0.into(),
                    },
                    ..Default::default()
                })
                .into()
            };

            let card = mouse_area(sekai_card(
                column![
                    header,
                    section("\u{e029}", "Mikrofon", &p.mic_apps, c.coral),
                    section("\u{e1b8}", "Audio Sistem (Capture)", &p.audio_apps, c.yellow),
                    section("\u{e0e2}", "Screen Share / Portal", &p.screen_apps, c.pink),
                ]
                .spacing(7)
                .into(),
                344.0,
                12,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));

            Some(
                container(card)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 0.0,
                        left: 16.0,
                    })
                    .align_x(Alignment::Start)
                    .into(),
            )
}

fn is_core_package(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("linux")
        || n.starts_with("nvidia")
        || n.starts_with("mesa")
        || n.starts_with("systemd")
        || n.starts_with("wayland")
        || n.starts_with("wlroots")
        || matches!(
            n.as_str(),
            "niri" | "sddm" | "plymouth" | "glibc" | "limine" | "mkinitcpio" | "pipewire"
        )
}

fn format_checked_ago(checked_at: u64) -> String {
    if checked_at == 0 {
        return String::new();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let secs = now.saturating_sub(checked_at);
    if secs < 60 {
        "Just now".into()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else {
        format!("{}h ago", secs / 3600)
    }
}

pub(super) fn popup_updates<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let u = args.updates;
            let checked_ago = format_checked_ago(u.checked_at);
            let subtitle = match u.check_state.as_str() {
                "checking" => "Scanning...".to_string(),
                "nocmd" => "pacman-contrib missing".to_string(),
                "error" => "Check failed".to_string(),
                _ if u.total == 0 && !checked_ago.is_empty() => format!("Clean · {checked_ago}"),
                _ if u.total == 0 => "Up to date".to_string(),
                _ if u.aur_count > 0 => format!("{} repo · {} AUR", u.repo_count, u.aur_count),
                _ => format!("{} repo", u.repo_count),
            };
            let nudging = u.total >= 25 || u.wibu_behind > 0;
            let header = sekai_hero_plate(
                row![
                    column![
                        row![
                            sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                            text("SYSTEM UPDATES")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.on_accent),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                        sticker_text(
                            if u.total > 0 {
                                format!("{} pkg{}", u.total, if u.total == 1 { "" } else { "s" })
                            } else if u.check_state == "checking" {
                                "Checking".into()
                            } else if u.check_state == "nocmd" {
                                "Setup Tool".into()
                            } else if u.check_state == "error" {
                                "Retry".into()
                            } else {
                                "Up to Date".into()
                            },
                            20.0,
                            156.0,
                            28.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Left,
                        ),
                    ]
                    .spacing(0),
                    Space::new().width(Length::Fill),
                    sekai_chip_pill(
                        text(subtitle)
                            .font(BOLD_FONT)
                            .size(9.6)
                            .color(c.ring_white)
                            .wrapping(text::Wrapping::None)
                            .into(),
                        Background::Color(c.chip_fill),
                        10.0,
                        [3, 9],
                        c,
                    ),
                ]
                .spacing(8)
                .padding([8, 12])
                .align_y(Alignment::Center)
                .into(),
                64.0,
                if nudging {
                    mix_col(c.yellow, c.ring_white, 0.22)
                } else {
                    c.accent_mint
                },
                if nudging { c.yellow } else { c.accent_cyan },
                15.0,
                c,
            );

            let wibu_strip: Element<'a, M> = {
                let behind = u.wibu_behind;
                let status_str = if behind > 0 {
                    if !u.wibu_local_sha.is_empty() && !u.wibu_latest_sha.is_empty() {
                        format!(
                            "{behind} new commit{} ({} → {})",
                            if behind == 1 { "" } else { "s" },
                            u.wibu_local_sha,
                            u.wibu_latest_sha
                        )
                    } else {
                        format!(
                            "{behind} new commit{} on origin/main",
                            if behind == 1 { "" } else { "s" }
                        )
                    }
                } else if !u.wibu_local_sha.is_empty() {
                    format!("Wibu-Shell up to date · {}", u.wibu_local_sha)
                } else {
                    "Wibu-Shell · Luxion-AI/wibu-shell".into()
                };
                let mut strip_col = column![
                    row![
                        ms_icon_box(
                            if behind > 0 { "\u{e923}" } else { "\u{e86c}" },
                            15.5,
                            if behind > 0 { c.yellow } else { c.green },
                            18.0,
                            18.0,
                        ),
                        text(status_str)
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.ink)
                            .wrapping(text::Wrapping::None)
                            .width(Length::Fill),
                        if u.wibu_dirty {
                            Element::from(
                                container(
                                    text("DIRTY")
                                        .font(BOLD_FONT)
                                        .size(8.2)
                                        .color(c.on_accent),
                                )
                                .padding([1, 5])
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(c.coral)),
                                    border: Border {
                                        radius: 5.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                            )
                        } else {
                            Space::new().width(0.0).into()
                        },
                        button(
                            text(if behind > 0 { "Update Wibu" } else { "Check" })
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(if behind > 0 { c.on_accent } else { c.ink })
                                .wrapping(text::Wrapping::None),
                        )
                        .padding([4, 9])
                        .on_press(map_msg(ViewAction::UpdatesSelfUpdate))
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(if behind > 0 {
                                c.accent_mint
                            } else {
                                c.surface_tile
                            })),
                            border: Border {
                                color: if behind > 0 {
                                    c.line
                                } else {
                                    c.surface_divider
                                },
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                ]
                .spacing(4);

                if behind > 0 && !u.wibu_commits.is_empty() {
                    let mut commits_col = column![].spacing(2);
                    for line in u.wibu_commits.iter().take(3) {
                        commits_col = commits_col.push(
                            text(format!("• {}", truncate_chars(line, 44)))
                                .size(9.2)
                                .color(c.ink_sub)
                                .wrapping(text::Wrapping::None),
                        );
                    }
                    strip_col = strip_col.push(
                        container(commits_col)
                            .width(Length::Fill)
                            .padding([4, 6])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.surface_tile)),
                                border: Border {
                                    color: Color {
                                        a: 0.35,
                                        ..c.surface_divider
                                    },
                                    width: 1.0,
                                    radius: 7.0.into(),
                                },
                                ..Default::default()
                            }),
                    );
                }

                container(strip_col)
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_hover)),
                        border: Border {
                            color: if behind > 0 {
                                c.yellow
                            } else {
                                c.surface_divider
                            },
                            width: 1.1,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    })
                    .into()
            };

            let pkg_body: Element<'a, M> = if u.packages.is_empty() {
                let empty_msg = match u.check_state.as_str() {
                    "checking" => "Scanning Arch & AUR repositories...",
                    "nocmd" => "Install pacman-contrib to enable checkupdates.",
                    "error" => "Could not check updates. Click Refresh to retry.",
                    _ => "All system packages are up to date.",
                };
                container(text(empty_msg).size(11.5).color(c.ink_sub))
                    .width(Length::Fill)
                    .padding([16, 8])
                    .align_x(Alignment::Center)
                    .into()
            } else {
                let mut list_col = column![].spacing(4);
                for pkg in &u.packages {
                    let is_core = is_core_package(&pkg.name);
                    let mut top_line = row![
                        text(truncate_chars(&pkg.name, 22))
                            .font(BOLD_FONT)
                            .size(11.5)
                            .color(c.ink)
                            .wrapping(text::Wrapping::None),
                        Space::new().width(Length::Fill),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);
                    if is_core {
                        top_line = top_line.push(
                            container(text("CORE").font(BOLD_FONT).size(8.2).color(c.ring_white))
                                .padding([1, 5])
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(c.coral)),
                                    border: Border {
                                        radius: 6.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                        );
                    }
                    if pkg.is_aur {
                        top_line = top_line.push(
                            container(text("AUR").font(BOLD_FONT).size(8.2).color(c.on_accent))
                                .padding([1, 5])
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(c.yellow)),
                                    border: Border {
                                        radius: 6.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                        );
                    }
                    list_col = list_col.push(
                        container(
                            column![
                                top_line,
                                text(format!(
                                    "{} → {}",
                                    truncate_chars(&pkg.old_ver, 16),
                                    truncate_chars(&pkg.new_ver, 16)
                                ))
                                .size(9.8)
                                .color(c.accent_mint)
                                .wrapping(text::Wrapping::None),
                            ]
                            .spacing(1),
                        )
                        .width(Length::Fill)
                        .padding([5, 9])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.surface_hover)),
                            border: Border {
                                color: Color {
                                    a: if is_core { 0.55 } else { 0.30 },
                                    ..if is_core { c.coral } else { c.surface_divider }
                                },
                                width: 1.0,
                                radius: 9.0.into(),
                            },
                            ..Default::default()
                        }),
                    );
                }
                let hidden = u.total.saturating_sub(u.packages.len() as u32);
                if hidden > 0 {
                    list_col = list_col.push(
                        container(
                            text(format!("+{hidden} more package(s) in terminal view"))
                                .size(9.5)
                                .color(c.ink_sub),
                        )
                        .width(Length::Fill)
                        .padding([4, 6])
                        .align_x(Alignment::Center),
                    );
                }
                scrollable(list_col)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .height(Length::Fixed(220.0))
                    .width(Length::Fill)
                    .into()
            };

            let actions = row![
                container(sekai_pill_btn(
                    row![
                        ms_icon_box("\u{e8d7}", 15.0, c.on_accent, 16.0, 16.0),
                        text("Upgrade System")
                            .font(BOLD_FONT)
                            .size(11.5)
                            .color(c.on_accent)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .into(),
                    v_grad(c.accent_mint, c.accent_cyan),
                    12.0,
                    [6, 12],
                    c,
                    map_msg(ViewAction::UpdatesUpgrade),
                ))
                .width(Length::FillPortion(3)),
                container(sekai_pill_btn(
                    row![
                        ms_icon_box("\u{e5d5}", 15.0, c.ring_white, 16.0, 16.0),
                        text("Refresh")
                            .font(BOLD_FONT)
                            .size(11.0)
                            .color(c.ring_white)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                    Background::Color(c.chip_fill),
                    12.0,
                    [6, 10],
                    c,
                    map_msg(ViewAction::UpdatesRefresh),
                ))
                .width(Length::FillPortion(2)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let card = mouse_area(sekai_card(
                column![header, wibu_strip, pkg_body, actions].spacing(9).into(),
                372.0,
                12,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));

            Some(
                container(card)
                    .width(Length::Fill)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 92.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .align_x(Alignment::End)
                    .into(),
            )
}
