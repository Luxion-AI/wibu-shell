use super::*;
use iced::widget::column;

pub(super) fn popup_calendar<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let cal = local_calendar_info_offset(args.cal_month_offset);

            // Left tilted -5° dark double-outlined Date Stamp ("SUN / 20")
            let stamp = sekai_tilted_stamp(
                cal.weekday_short.clone(),
                format!("{}", cal.today_num),
                -5.0,
                c.chip_fill,
                c.ring_white,
                c.accent_alt,
                84.0,
                92.0,
                c,
            );

            let year_pill = container(sekai_pill_btn(
                text(format!("{}", cal.year))
                    .font(BOLD_FONT)
                    .size(11.5)
                    .color(c.ring_white)
                    .into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 6],
                c,
                map_msg(ViewAction::CalMonthReset),
            ))
            .width(60);

            let sub_meta = if cal.is_current_month {
                format!("{} · Week {}", cal.weekday_full, cal.week_num)
            } else {
                format!("{} {}", cal.month_name, cal.year)
            };
            let days_left_txt = if cal.is_current_month {
                format!("{} days left in {}", cal.days_left, cal.month_name)
            } else {
                format!("{} days · click year for today", cal.days_in_month)
            };

            let plate_inner = row![
                stamp,
                column![
                    row![
                        sticker_text(
                            cal.month_name.clone(),
                            24.0,
                            132.0,
                            36.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Left,
                        ),
                        Space::new().width(Length::Fill),
                        year_pill,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(sub_meta).font(BOLD_FONT).size(12.5).color(c.on_accent),
                    text(days_left_txt)
                        .font(MED_FONT)
                        .size(11.0)
                        .color(c.on_accent),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(8)
            .padding([6, 10])
            .align_y(Alignment::Center);

            let plate = sekai_hero_plate(
                plate_inner.into(),
                108.0,
                mix_col(c.accent_alt, c.ring_white, 0.14),
                c.accent_mint,
                18.0,
                c,
            );

            // Dark Weekday Capsule Header Bar (Mo Tu We Th Fr Sa Su)
            let mut hdr_row = row![].spacing(4).align_y(Alignment::Center);
            for (i, d) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().enumerate() {
                let is_today_wd = cal.is_current_month && i as u32 == cal.today_mon0;
                let is_weekend = i >= 5;
                let txt_col = if is_today_wd {
                    c.accent_mint
                } else if is_weekend {
                    c.pink
                } else {
                    c.ink
                };
                let wd_inner = column![
                    text(*d).font(BOLD_FONT).size(11.5).color(txt_col),
                    container(Space::new().width(14.0).height(2.2)).style(move |_| {
                        container::Style {
                            background: is_today_wd.then_some(Background::Color(c.accent_mint)),
                            border: Border {
                                radius: 2.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    }),
                ]
                .spacing(1)
                .align_x(Alignment::Center);
                hdr_row = hdr_row.push(
                    container(wd_inner)
                        .width(40)
                        .height(24)
                        .center_x(40)
                        .center_y(24),
                );
            }
            let weekday_bar = container(hdr_row)
                .width(Length::Fill)
                .padding([4, 6])
                .align_x(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            // 5/6-row Dark Calendar Grid (skip redundant all-next-month 6th row)
            let today_slot = cal.first_weekday_mon0 + cal.today_num.saturating_sub(1);
            let today_week_row = if cal.is_current_month {
                Some(today_slot / 7)
            } else {
                None
            };
            let week_rows = if cal.first_weekday_mon0 + cal.days_in_month <= 35 {
                5u32
            } else {
                6u32
            };
            let mut grid = column![].spacing(4);
            for week_idx in 0..week_rows {
                let is_cur_week = today_week_row == Some(week_idx);
                let mut wk = row![].spacing(4).align_y(Alignment::Center);
                for col_idx in 0..7u32 {
                    let slot = week_idx * 7 + col_idx;
                    let is_weekend = col_idx >= 5;
                    let (num, in_month) = if slot < cal.first_weekday_mon0 {
                        (cal.prev_month_days - (cal.first_weekday_mon0 - 1 - slot), false)
                    } else {
                        let d = slot - cal.first_weekday_mon0 + 1;
                        if d <= cal.days_in_month {
                            (d, true)
                        } else {
                            (d - cal.days_in_month, false)
                        }
                    };
                    let is_today = cal.is_current_month && in_month && num == cal.today_num;
                    let num_col = if is_today {
                        c.on_accent
                    } else if !in_month {
                        Color { a: 0.34, ..c.ink }
                    } else if is_weekend {
                        c.pink
                    } else {
                        c.ink
                    };

                    let cell_bg = if is_today {
                        Some(Background::Color(c.accent_mint))
                    } else if is_weekend && !is_cur_week {
                        Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.04)))
                    } else {
                        None
                    };

                    wk = wk.push(
                        container(
                            text(format!("{num}"))
                                .font(BOLD_FONT)
                                .size(13.0)
                                .color(num_col)
                                .line_height(1.0),
                        )
                        .width(40)
                        .height(34)
                        .center_x(40)
                        .center_y(34)
                        .style(move |_| container::Style {
                            background: cell_bg,
                            border: Border {
                                color: if is_today { c.line } else { Color::TRANSPARENT },
                                width: if is_today { 2.2 } else { 0.0 },
                                radius: 11.0.into(),
                            },
                            shadow: if is_today {
                                Shadow {
                                    color: c.line_shadow,
                                    offset: Vector::new(0.0, 2.5),
                                    blur_radius: 0.0,
                                }
                            } else {
                                Shadow::default()
                            },
                            ..Default::default()
                        }),
                    );
                }

                grid = grid.push(
                    container(wk)
                        .width(Length::Fill)
                        .padding([2, 6])
                        .align_x(Alignment::Center)
                        .style(move |_| {
                            if is_cur_week {
                                container::Style {
                                    background: Some(Background::Color(Color::from_rgba(
                                        c.accent_mint.r,
                                        c.accent_mint.g,
                                        c.accent_mint.b,
                                        0.14,
                                    ))),
                                    border: Border {
                                        radius: 14.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }
                            } else {
                                container::Style::default()
                            }
                        }),
                );
            }

            // Bottom Navigation Row: < circular pill + 12-Month Diamond Strip + > circular pill
            let prev_m = container(sekai_pill_btn(
                ms_icon_box("\u{E5CB}", 18.0, c.ring_white, 18.0, 18.0),
                Background::Color(c.chip_fill),
                12.0,
                [4, 4],
                c,
                map_msg(ViewAction::CalMonthDelta(-1)),
            ))
            .width(36);
            let next_m = container(sekai_pill_btn(
                ms_icon_box("\u{E5CC}", 18.0, c.ring_white, 18.0, 18.0),
                Background::Color(c.chip_fill),
                12.0,
                [4, 4],
                c,
                map_msg(ViewAction::CalMonthDelta(1)),
            ))
            .width(36);

            let month_track = container(sekai_month_diamonds(cal.month1, c))
                .width(Length::Fill)
                .padding([2, 6])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            let nav_row = row![prev_m, month_track, next_m]
                .spacing(8)
                .align_y(Alignment::Center);

            let card = mouse_area(sekai_card(
                column![plate, weekday_bar, grid, nav_row].spacing(10).into(),
                350.0,
                14,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .into(),
            )
}

pub(super) fn popup_weather<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let ex = args.extras;
            let top_tabs = sekai_segment_switch(
                vec![
                    ("Weather", args.weather_tab == 0, map_msg(ViewAction::WeatherSetTab(0))),
                    ("Air quality", args.weather_tab == 1, map_msg(ViewAction::WeatherSetTab(1))),
                ],
                c,
            );

            let body: Element<'a, M> = if args.weather_tab == 1 {
                // Air Quality Tab
                let (aqi_lbl, aqi_top, aqi_bot) = if ex.aqi <= 50 {
                    ("GOOD", mix_col(c.green, c.ring_white, 0.25), c.green)
                } else if ex.aqi <= 100 {
                    ("MODERATE", mix_col(c.yellow, c.ring_white, 0.20), c.yellow)
                } else {
                    ("UNHEALTHY", mix_col(c.coral, c.ring_white, 0.18), c.coral)
                };

                let aqi_plate = sekai_hero_plate(
                    row![
                        column![
                            text("US AIR QUALITY INDEX")
                                .font(BOLD_FONT)
                                .size(10.5)
                                .color(c.on_accent),
                            sticker_text(
                                format!("{}", ex.aqi),
                                46.0,
                                130.0,
                                56.0,
                                c.number_fill,
                                c.ring_white,
                                c.line,
                                iced::alignment::Horizontal::Left,
                            ),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        sekai_tilted_stamp("", aqi_lbl, -5.0, c.chip_fill, c.ring_white, aqi_top, 108.0, 52.0, c),
                    ]
                    .padding([10, 14])
                    .align_y(Alignment::Center)
                    .into(),
                    108.0,
                    aqi_top,
                    aqi_bot,
                    18.0,
                    c,
                );

                let aqi_tile = |lbl: &'static str, val: String, unit: &'static str| -> Element<'a, M> {
                    sekai_glossy_tile(
                        column![
                            text(lbl).font(BOLD_FONT).size(9.5).color(c.ink_sub),
                            text(val).font(BOLD_FONT).size(20.0).color(c.ink),
                            text(unit).size(10.0).color(c.ink_sub),
                        ]
                        .spacing(2)
                        .into(),
                        [10, 10],
                        c,
                    )
                };

                let tiles = row![
                    aqi_tile("PM2.5", format!("{:.1}", ex.pm25), "µg/m³"),
                    aqi_tile("PM10", format!("{:.1}", ex.pm10), "µg/m³"),
                    aqi_tile("OZONE", format!("{:.0}", ex.ozone), "µg/m³"),
                ]
                .spacing(8);

                let loc = container(
                    row![
                        ms_icon_box("\u{E0C8}", 14.0, c.accent_mint, 16.0, 16.0),
                        text("Owabong, Purbalingga")
                            .font(BOLD_FONT)
                            .size(12.0)
                            .color(c.ink),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });

                column![aqi_plate, loc, tiles].spacing(10).into()
            } else {
                // Main Weather Tab matching Images 2 & 3!
                let icon_cp = weather_icon_cp(&ex.weather_kind);
                let icon_medallion = container(
                    container(ms_icon_box(icon_cp, 34.0, c.accent_alt, 58.0, 58.0))
                        .width(58)
                        .height(58)
                        .center_x(58)
                        .center_y(58)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            border: Border {
                                color: c.ring_white,
                                width: 2.2,
                                radius: 999.0.into(),
                            },
                            ..Default::default()
                        }),
                )
                .padding(2.0)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.line)),
                    border: Border {
                        color: c.line,
                        width: 1.5,
                        radius: 999.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 3.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });

                let plate_inner = row![
                    column![
                        text(ex.weather_label.to_ascii_uppercase())
                            .font(BOLD_FONT)
                            .size(11.0)
                            .color(c.on_accent),
                        row![
                            sticker_text(
                                ex.weather_temp.clone(),
                                42.0,
                                126.0,
                                56.0,
                                c.number_fill,
                                c.ring_white,
                                c.line,
                                iced::alignment::Horizontal::Left,
                            ),
                            column![
                                text(format!("↑ {}", ex.weather_high))
                                    .font(BOLD_FONT)
                                    .size(12.5)
                                    .color(c.on_accent),
                                text(format!("↓ {}", ex.weather_low))
                                    .font(BOLD_FONT)
                                    .size(12.5)
                                    .color(Color { a: 0.78, ..c.on_accent }),
                            ]
                            .spacing(3),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    icon_medallion,
                ]
                .padding([10, 14])
                .align_y(Alignment::Center);

                let plate = sekai_hero_plate(
                    plate_inner.into(),
                    104.0,
                    mix_col(c.accent_alt, c.ring_white, 0.16),
                    c.accent_mint,
                    18.0,
                    c,
                );

                // Location dark pill + circular double-outlined Refresh button
                let loc_pill = container(
                    row![
                        ms_icon_box("\u{E0C8}", 14.5, c.accent_mint, 16.0, 16.0),
                        text("Owabong, Purbalingga")
                            .font(BOLD_FONT)
                            .size(12.5)
                            .color(c.ink),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 13])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: c.line,
                        width: 1.6,
                        radius: 12.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });

                let refresh_btn = container(sekai_pill_btn(
                    ms_icon_box("\u{E5D5}", 16.0, c.ring_white, 16.0, 16.0),
                    Background::Color(c.chip_fill),
                    12.0,
                    [4, 4],
                    c,
                    map_msg(ViewAction::WeatherRefresh),
                ))
                .width(34);

                let loc_row = row![loc_pill, Space::new().width(Length::Fill), refresh_btn]
                    .align_y(Alignment::Center);

                // 3 Glossy Metric Tiles (HUMIDITY | WIND · dir + compass | UV INDEX + 5 diamonds)
                let hum_tile = sekai_glossy_tile(
                    column![
                        text("HUMIDITY").font(BOLD_FONT).size(9.5).color(c.ink_sub),
                        text(format!("{}%", ex.weather_humidity))
                            .font(BOLD_FONT)
                            .size(21.0)
                            .color(c.ink),
                    ]
                    .spacing(4)
                    .into(),
                    [8, 10],
                    c,
                );

                let wind_num = ex
                    .weather_wind
                    .split_whitespace()
                    .next()
                    .unwrap_or("0")
                    .to_string();
                let wind_tile = sekai_glossy_tile(
                    row![
                        column![
                            text(format!("WIND · {}", ex.weather_wind_dir))
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.ink_sub),
                            row![
                                text(wind_num).font(BOLD_FONT).size(21.0).color(c.ink),
                                text("km/h").size(10.0).color(c.ink_sub),
                            ]
                            .spacing(3)
                            .align_y(Alignment::End),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                        sekai_compass(ex.weather_wind_dir_deg, c),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                    [8, 10],
                    c,
                );

                let uv_tile = sekai_glossy_tile(
                    column![
                        text("UV INDEX").font(BOLD_FONT).size(9.5).color(c.ink_sub),
                        text(format!("{:.0}", ex.weather_uv))
                            .font(BOLD_FONT)
                            .size(21.0)
                            .color(c.ink),
                        sekai_uv_dots(ex.weather_uv, c),
                    ]
                    .spacing(3)
                    .into(),
                    [8, 10],
                    c,
                );

                let metrics_row = row![
                    container(hum_tile).width(Length::FillPortion(26)),
                    container(wind_tile).width(Length::FillPortion(46)),
                    container(uv_tile).width(Length::FillPortion(28)),
                ]
                .spacing(7);

                // Secondary Telemetry Strip (FEELS LIKE | PRESSURE | VISIBILITY)
                let mini_stat = |ic: &'static str, lbl: &'static str, val: String| -> Element<'a, M> {
                    row![
                        ms_icon_box(ic, 14.0, c.accent_mint, 16.0, 16.0),
                        column![
                            text(lbl).font(BOLD_FONT).size(8.5).color(c.ink_sub),
                            text(val).font(BOLD_FONT).size(11.5).color(c.ink),
                        ]
                        .spacing(1),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .width(Length::Fill)
                    .into()
                };

                let sec_strip = container(
                    row![
                        mini_stat("\u{F076}", "FEELS LIKE", ex.weather_feels.clone()),
                        mini_stat("\u{E9E4}", "PRESSURE", format!("{} hPa", ex.weather_pressure_hpa)),
                        mini_stat("\u{E8F4}", "VISIBILITY", format!("{:.1} km", ex.weather_visibility_km)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: Color { a: 0.25, ..c.surface_divider },
                        width: 1.0,
                        radius: 13.0.into(),
                    },
                    ..Default::default()
                });

                // Forecast Header + Hourly / Days switch
                let fc_hdr = row![
                    container(
                        row![
                            sekai_diamond(7.0, c.accent_mint, Color::TRANSPARENT),
                            text("FORECAST").font(BOLD_FONT).size(10.5).color(c.ink),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([5, 11])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_hover)),
                        border: Border {
                            radius: 10.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                    Space::new().width(Length::Fill),
                    container(sekai_segment_switch(
                        vec![
                            ("Hourly", args.weather_hourly, map_msg(ViewAction::WeatherSetHourly(true))),
                            ("Days", !args.weather_hourly, map_msg(ViewAction::WeatherSetHourly(false))),
                        ],
                        c,
                    ))
                    .width(136),
                ]
                .align_y(Alignment::Center);

                // Dark Forecast Capsule Rows (with temperature range pill bar + raindrop %!)
                let mut fc_col = column![].spacing(6);
                if args.weather_hourly && !ex.hourly.is_empty() {
                    for (idx, h) in ex.hourly.iter().take(3).enumerate() {
                        let first = idx == 0;
                        let badge = container(
                            text(h.hour.clone())
                                .font(BOLD_FONT)
                                .size(11.5)
                                .color(if first { c.on_accent } else { c.ink }),
                        )
                        .width(62)
                        .padding([4, 8])
                        .center_x(62)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(if first {
                                c.accent_mint
                            } else {
                                c.chip_fill
                            })),
                            border: Border {
                                radius: 8.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });
                        fc_col = fc_col.push(
                            container(
                                row![
                                    badge,
                                    ms_icon_box(weather_icon_cp(&h.kind), 18.0, c.accent_alt, 22.0, 20.0),
                                    text(format!("{}°C", h.temp)).font(BOLD_FONT).size(13.0).color(c.ink),
                                    Space::new().width(Length::Fill),
                                    ms_icon_box("\u{E798}", 13.0, c.accent_mint, 14.0, 14.0),
                                    text(format!("{}%", h.precip_pct)).font(BOLD_FONT).size(11.5).color(c.ink),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.surface_hover)),
                                border: Border {
                                    color: Color { a: 0.25, ..c.surface_divider },
                                    width: 1.0,
                                    radius: 13.0.into(),
                                },
                                ..Default::default()
                            }),
                        );
                    }
                } else {
                    let min_lo = ex.forecast.iter().map(|d| d.low).min().unwrap_or(20);
                    let max_hi = ex.forecast.iter().map(|d| d.high).max().unwrap_or(35).max(min_lo + 1);
                    for (idx, d) in ex.forecast.iter().take(3).enumerate() {
                        let first = idx == 0;
                        let badge = container(
                            text(d.day.clone())
                                .font(BOLD_FONT)
                                .size(11.5)
                                .color(if first { c.on_accent } else { c.ink }),
                        )
                        .width(62)
                        .padding([4, 8])
                        .center_x(62)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(if first {
                                c.accent_mint
                            } else {
                                c.chip_fill
                            })),
                            border: Border {
                                radius: 8.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });

                        // True offset pill: low..high spans the week's [min_lo, max_hi] range
                        let span = (max_hi - min_lo).max(1) as f32;
                        let left_p = (((d.low - min_lo) as f32 / span).clamp(0.0, 0.85) * 100.0)
                            .round() as u16;
                        let right_p = (((max_hi - d.high) as f32 / span).clamp(0.0, 0.85) * 100.0)
                            .round() as u16;
                        let mid_p = 100u16.saturating_sub(left_p).saturating_sub(right_p).max(12);
                        let mut range_row = row![].spacing(0).width(Length::Fill);
                        if left_p > 0 {
                            range_row = range_row.push(Space::new().width(Length::FillPortion(left_p)));
                        }
                        range_row = range_row.push(
                            container(Space::new().height(5.0))
                                .width(Length::FillPortion(mid_p))
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(c.accent_mint)),
                                    border: Border {
                                        radius: 3.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                        );
                        if right_p > 0 {
                            range_row = range_row.push(Space::new().width(Length::FillPortion(right_p)));
                        }
                        let range_bar = container(range_row)
                        .width(58)
                        .height(6)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            border: Border {
                                radius: 3.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        });

                        fc_col = fc_col.push(
                            container(
                                row![
                                    badge,
                                    ms_icon_box(weather_icon_cp(&d.kind), 18.0, c.accent_alt, 22.0, 20.0),
                                    text(format!("{}°", d.high)).font(BOLD_FONT).size(13.5).color(c.ink),
                                    text(format!("{}°", d.low)).size(11.5).color(c.ink_sub),
                                    Space::new().width(Length::Fill),
                                    range_bar,
                                    ms_icon_box("\u{E798}", 12.5, c.accent_mint, 14.0, 14.0),
                                    text(format!("{}%", d.precip_pct))
                                        .font(BOLD_FONT)
                                        .size(11.5)
                                        .color(c.ink)
                                        .width(34),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.surface_hover)),
                                border: Border {
                                    color: Color { a: 0.25, ..c.surface_divider },
                                    width: 1.0,
                                    radius: 13.0.into(),
                                },
                                ..Default::default()
                            }),
                        );
                    }
                }

                let updated_lbl = if ex.weather_updated.is_empty() {
                    "Owabong Purbalingga".to_string()
                } else {
                    format!("Updated {}", ex.weather_updated)
                };
                let footer = container(text(updated_lbl).size(10.5).color(c.ink_sub))
                    .width(Length::Fill)
                    .center_x(Length::Fill);

                column![plate, loc_row, metrics_row, sec_strip, fc_hdr, fc_col, footer]
                    .spacing(8)
                    .into()
            };

            let card = mouse_area(sekai_card(column![top_tabs, body].spacing(10).into(), 356.0, 13, c))
                .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .into(),
            )
}

pub(super) fn popup_notifications<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    _c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let card = mouse_area(crate::notify::view_notify_history(
                args.palette,
                args.notifications,
                map_msg(ViewAction::NotifyToggleDnd),
                map_msg(ViewAction::NotifyClear),
                move |id| map_msg(ViewAction::NotifyDismiss(id)),
            ))
            .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::End)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 88.0,
                        bottom: 0.0,
                        left: 0.0,
                    })
                    .into(),
            )
}

pub(super) fn popup_workspaces<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let header = sekai_hero_plate(
                row![
                    column![
                        row![
                            sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                            text("WORKSPACE OVERVIEW")
                                .font(BOLD_FONT)
                                .size(10.0)
                                .color(c.on_accent),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                        sticker_text(
                            format!("{} windows", args.niri.windows.len()),
                            21.0,
                            170.0,
                            30.0,
                            c.number_fill,
                            c.ring_white,
                            c.line,
                            iced::alignment::Horizontal::Left,
                        ),
                    ]
                    .spacing(1),
                    Space::new().width(Length::Fill),
                    sekai_pill_btn(
                        text("\u{e5cd}").font(MS_FONT).size(15.0).color(c.ring_white).into(),
                        Background::Color(c.chip_fill),
                        10.0,
                        [4, 8],
                        c,
                        map_msg(ViewAction::CloseBarPopup),
                    ),
                ]
                .spacing(8)
                .padding([8, 12])
                .align_y(Alignment::Center)
                .into(),
                66.0,
                c.accent_mint,
                c.accent_cyan,
                16.0,
                c,
            );

            let mut ws_col = column![].spacing(8);
            for ws in &args.niri.workspaces {
                let ws_wins: Vec<_> = args
                    .niri
                    .windows
                    .iter()
                    .filter(|w| w.workspace_id == Some(ws.id))
                    .collect();
                let ws_active = ws.is_focused || ws.is_active;
                let ws_lbl = ws
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("Workspace {}", ws.idx));
                let ws_urgent = ws_wins.iter().any(|w| w.is_urgent);
                let win_count = ws_wins.len();
                let coin_fill = if ws_active {
                    c.accent_mint
                } else if ws_urgent {
                    c.coral
                } else if win_count > 0 {
                    c.accent_cyan
                } else {
                    c.surface
                };
                // Left color rail: mint when active, quiet divider otherwise
                let rail_col = if ws_active {
                    c.accent_mint
                } else {
                    c.surface_divider
                };
                let ws_hdr = button(
                    row![
                        container(Space::new().width(3.0).height(24.0)).style(move |_| {
                            container::Style {
                                background: Some(Background::Color(rail_col)),
                                border: Border {
                                    radius: 2.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }
                        }),
                        sekai_ws_token(WsTokenArgs {
                            label: ws.idx.to_string(),
                            active: ws_active,
                            occupied: win_count > 0,
                            urgent: ws_urgent,
                            other_display: false,
                            window_count: win_count,
                            fill: coin_fill,
                            size: 28.0,
                            c,
                        }),
                        text(ws_lbl)
                            .font(BOLD_FONT)
                            .size(11.5)
                            .color(if ws_active { c.accent_mint } else { c.ink }),
                        Space::new().width(Length::Fill),
                        sekai_chip_pill(
                            text(format!("{} win", win_count))
                                .font(BOLD_FONT)
                                .size(9.0)
                                .color(c.ink_sub)
                                .into(),
                            Background::Color(c.chip_fill),
                            10.0,
                            [3, 7],
                            c,
                        ),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([4, 8])
                .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: if ws_active { c.accent_mint } else { c.surface_divider },
                        width: 1.0,
                        radius: 9.0.into(),
                    },
                    ..Default::default()
                });

                let mut group = column![ws_hdr].spacing(4);
                if ws_wins.is_empty() {
                    let empty_slot = row![
                        sekai_diamond(5.0, c.surface_divider, Color::TRANSPARENT),
                        text("Empty workspace")
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.ink_sub),
                        Space::new().width(Length::Fill),
                        text("0 wins")
                            .font(BOLD_FONT)
                            .size(9.0)
                            .color(c.ink_sub),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center);
                    group = group.push(
                        container(empty_slot)
                            .width(Length::Fill)
                            .padding([6, 10])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(Color {
                                    a: 0.45,
                                    ..c.surface_divider
                                })),
                                border: Border {
                                    color: c.surface_divider,
                                    width: 1.0,
                                    radius: 9.0.into(),
                                },
                                ..Default::default()
                            }),
                    );
                } else {
                    for win in ws_wins {
                        let app_raw = win.app_id.as_deref().unwrap_or("App");
                        let title = win.title.as_deref().unwrap_or("");
                        // Browser-PWA app IDs (chrome-<hash>, brave-*, vivaldi-*, chromium-*)
                        // collapse to a clean "Web App" label — the window title carries identity.
                        let app = window_app_label(app_raw, title);
                        let is_foc = win.is_focused;
                        let is_urg = win.is_urgent;
                        let is_fs = win.is_fullscreen;
                        let wid = win.id;

                        let state_tag = if is_foc {
                            ("LIVE", c.accent_mint)
                        } else if is_urg {
                            ("URG", c.coral)
                        } else if is_fs {
                            ("FS", c.yellow)
                        } else {
                            ("", c.ink_sub)
                        };
                        let has_stamp = !state_tag.0.is_empty();

                        let mut tag_row = row![
                            text(truncate_chars(&app, 18))
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(if is_urg { c.coral } else { c.accent_mint }),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center);
                        if is_fs {
                            tag_row = tag_row.push(
                                text("FULLSCREEN")
                                    .font(BOLD_FONT)
                                    .size(8.5)
                                    .color(c.yellow),
                            );
                        }

                        let focus_btn = button(
                            row![
                                column![
                                    tag_row,
                                    text(truncate_chars(title, 38))
                                        .size(11.5)
                                        .color(c.ink),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                Space::new().width(Length::Fill),
                                if has_stamp {
                                    // Double-bordered arcade status stamp (outer ring + inner face)
                                    Element::from(
                                        container(
                                            text(state_tag.0)
                                                .font(BOLD_FONT)
                                                .size(8.5)
                                                .color(c.on_accent),
                                        )
                                        .width(38.0)
                                        .height(22.0)
                                        .center_x(38.0)
                                        .center_y(22.0)
                                        .style(move |_| container::Style {
                                            background: Some(Background::Color(state_tag.1)),
                                            border: Border {
                                                color: c.ring_white,
                                                width: 1.6,
                                                radius: 7.0.into(),
                                            },
                                            ..Default::default()
                                        }),
                                    )
                                } else {
                                    Element::from(Space::new().width(0).height(0))
                                },
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([6, 9])
                        .on_press(map_msg(ViewAction::FocusWindow(wid)))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if is_foc || hov {
                                    mix_col(c.surface_hover, c.accent_cyan, 0.24)
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if is_urg {
                                        c.coral
                                    } else if is_foc {
                                        c.accent_mint
                                    } else {
                                        c.surface_divider
                                    },
                                    width: if is_foc || is_urg { 1.4 } else { 1.0 },
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            }
                        });

                        let close_w = button(
                            container(
                                text("\u{e5cd}")
                                    .font(MS_FONT)
                                    .size(14.0)
                                    .color(c.coral),
                            )
                            .width(26.0)
                            .height(28.0)
                            .center_x(26.0)
                            .center_y(28.0),
                        )
                        .padding(0)
                        .on_press(map_msg(ViewAction::CloseWindow(wid)))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    Color { a: 0.25, ..c.coral }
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

                        // Crisp left accent rail: mint when focused, coral when urgent
                        let rail_col = if is_foc {
                            c.accent_mint
                        } else if is_urg {
                            c.coral
                        } else {
                            c.surface_divider
                        };
                        group = group.push(
                            row![
                                container(Space::new().width(3.0)).style(move |_| {
                                    container::Style {
                                        background: Some(Background::Color(rail_col)),
                                        border: Border {
                                            radius: 2.0.into(),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    }
                                })
                                .height(Length::Fill),
                                focus_btn,
                                close_w,
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        );
                    }
                }
                ws_col = ws_col.push(group);
            }

            let list = scrollable(ws_col)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(Length::Fixed(310.0))
                .width(Length::Fill);

            let card = mouse_area(sekai_card(
                column![header, list].spacing(9).into(),
                404.0,
                12,
                c,
            ))
            .on_press(map_msg(ViewAction::Noop));

            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::Center)
                    .into(),
            )
}
