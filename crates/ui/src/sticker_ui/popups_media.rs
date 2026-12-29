use super::*;
use iced::widget::column;

pub(super) fn popup_media<'a, M: Clone + 'a>(
    args: &BarViewArgs<'a>,
    c: SekaiPalette,
    map_msg: fn(ViewAction) -> M,
) -> Option<Element<'a, M>> {
            let ex = args.extras;
            let ee = &args.audio.easyeffects;
            let player_lbl = if ex.media_player.is_empty() {
                "MEDIA".to_string()
            } else {
                ex.media_player.to_ascii_uppercase()
            };

            // Dynamic album-art dominant color plate (falls back to Spotify peach / theme mint-cyan, honors mono)
            let is_spotify = player_lbl.contains("SPOTIFY");
            let is_mono = args.palette.theme_preset.eq_ignore_ascii_case("mono");
            let (plate_top, plate_bot, hero_accent) =
                media_plate_colors(args.album_accent, is_mono, is_spotify, c);

            // Top player source strip: clickable source badge + multi-player dots + PipeWire Hi-Fi spec badge
            let source_badge = button(
                container(
                    row![
                        sekai_diamond(10.0, c.surface, c.on_accent),
                        text(player_lbl).font(BOLD_FONT).size(11.5).color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([4, 12])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.yellow)),
                    border: Border {
                        color: c.line,
                        width: 1.8,
                        radius: 10.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(map_msg(ViewAction::MediaCyclePlayer));

            let mut players_dots = row![].spacing(5).align_y(Alignment::Center);
            if ex.media_players.len() > 1 {
                for pl in ex.media_players.iter().take(4) {
                    let is_cur = pl.eq_ignore_ascii_case(&ex.media_player)
                        || pl.starts_with(&ex.media_player);
                    let pl_name = pl.clone();
                    players_dots = players_dots.push(
                        button(
                            container(sekai_diamond(
                                if is_cur { 9.0 } else { 7.0 },
                                if is_cur { c.accent_mint } else { c.ink_sub },
                                Color::TRANSPARENT,
                            ))
                            .width(26)
                            .height(24)
                            .center_x(26)
                            .center_y(24)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(if is_cur {
                                    c.chip_fill
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if is_cur {
                                        c.accent_mint
                                    } else {
                                        Color { a: 0.45, ..c.surface_divider }
                                    },
                                    width: 1.4,
                                    radius: 9.0.into(),
                                },
                                ..Default::default()
                            }),
                        )
                        .padding(0)
                        .style(|_, _| button::Style::default())
                        .on_press(map_msg(ViewAction::MediaSelectPlayer(pl_name))),
                    );
                }
            } else {
                players_dots = players_dots.push(
                    container(sekai_diamond(8.0, c.accent_mint, Color::TRANSPARENT))
                        .width(28)
                        .height(24)
                        .center_x(28)
                        .center_y(24)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.surface_hover)),
                            border: Border {
                                color: Color { a: 0.45, ..c.surface_divider },
                                width: 1.4,
                                radius: 10.0.into(),
                            },
                            ..Default::default()
                        }),
                );
            }

            let khz = (ee.sample_rate.max(44100) as f32) / 1000.0;
            let khz_str = if (khz - khz.round()).abs() < 0.05 {
                format!("{}kHz", khz.round() as u32)
            } else {
                format!("{khz:.1}kHz")
            };
            let fmt_str = match ee.sample_format.as_str() {
                "" | "32f" | "F32LE" => "32-bit",
                "16" | "S16LE" => "16-bit",
                "24" | "S24LE" => "24-bit",
                other => other,
            };
            let hifi_badge = container(
                row![
                    ms_icon_box("\u{E023}", 12.5, c.accent_mint, 13.0, 13.0),
                    text(format!("{khz_str} · {fmt_str}"))
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.ink),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([4, 9])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color { a: 0.45, ..c.surface_divider },
                    width: 1.2,
                    radius: 9.0.into(),
                },
                ..Default::default()
            });

            let shazam_busy = args.shazam_busy;
            let shazam_btn = button(
                container(
                    row![
                        ms_icon_box(
                            "\u{E428}",
                            13.0,
                            if shazam_busy { c.on_accent } else { c.accent_mint },
                            13.0,
                            13.0,
                        ),
                        text(if shazam_busy { "Listen..." } else { "Shazam" })
                            .font(BOLD_FONT)
                            .size(9.8)
                            .color(if shazam_busy { c.on_accent } else { c.ink })
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([4, 8])
                .style(move |_| container::Style {
                    background: Some(Background::Color(if shazam_busy {
                        c.accent_mint
                    } else {
                        c.surface_hover
                    })),
                    border: Border {
                        color: if shazam_busy {
                            c.ring_white
                        } else {
                            Color { a: 0.45, ..c.surface_divider }
                        },
                        width: 1.2,
                        radius: 9.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(map_msg(ViewAction::MediaRecognizeSong));

            let top_strip = row![
                source_badge,
                players_dots,
                Space::new().width(Length::Fill),
                shazam_btn,
                hifi_badge,
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            // Framed album art (double white+dark rim + shadow)
            let art_img: Element<'a, M> = if let Some(h) = args.album_art {
                iced::widget::image((*h).clone())
                    .width(74)
                    .height(74)
                    .content_fit(ContentFit::Cover)
                    .into()
            } else {
                container(ms_icon_box("\u{E6EE}", 36.0, c.ring_white, 74.0, 74.0))
                    .width(74)
                    .height(74)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        ..Default::default()
                    })
                    .into()
            };

            let art_frame = container(
                container(art_img)
                    .width(74)
                    .height(74)
                    .clip(true)
                    .style(|_| container::Style {
                        border: Border {
                            radius: 11.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            )
            .padding(3)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.ring_white)),
                border: Border {
                    color: c.line,
                    width: 2.2,
                    radius: 14.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 3.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

            let title = if ex.media_title.is_empty() {
                "Nothing Playing".into()
            } else {
                truncate_chars(&ex.media_title, 24)
            };
            let artist = if ex.media_artist.is_empty() {
                if ex.media_player.is_empty() {
                    "No active player".into()
                } else {
                    ex.media_player.clone()
                }
            } else {
                truncate_chars(&ex.media_artist, 26)
            };

            let status_badge = sekai_chip_pill(
                row![
                    sekai_diamond(
                        7.0,
                        if ex.media_playing { c.green } else { c.accent_mint },
                        Color::TRANSPARENT,
                    ),
                    text(if ex.media_playing { "PLAYING" } else { "PAUSED" })
                        .font(BOLD_FONT)
                        .size(11.0)
                        .color(c.ring_white),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 11],
                c,
            );

            let plate_inner = row![
                art_frame,
                column![
                    row![Space::new().width(Length::Fill), status_badge],
                    Space::new().height(4),
                    text(truncate_chars(&title, 22))
                        .font(BOLD_FONT)
                        .size(16.5)
                        .color(c.on_accent)
                        .line_height(1.1)
                        .wrapping(text::Wrapping::None),
                    text(artist)
                        .size(11.8)
                        .color(Color { a: 0.88, ..c.on_accent })
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(13)
            .padding([10, 14])
            .align_y(Alignment::Center);

            let plate = sekai_hero_plate(plate_inner.into(), 114.0, plate_top, plate_bot, 18.0, c);

            // Interactive seekable diamond progress row
            let frac = if ex.media_len_secs > 0 {
                (ex.media_pos_secs as f32 / ex.media_len_secs as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let pos_pill = sekai_chip_pill(
                text(fmt_mmss(ex.media_pos_secs))
                    .font(BOLD_FONT)
                    .size(11.5)
                    .color(c.ring_white)
                    .into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 11],
                c,
            );
            let len_pill = sekai_chip_pill(
                text(if ex.media_len_secs > 0 {
                    fmt_mmss(ex.media_len_secs)
                } else {
                    "--:--".into()
                })
                .font(BOLD_FONT)
                .size(11.5)
                .color(c.ring_white)
                .into(),
                Background::Color(c.chip_fill),
                12.0,
                [4, 11],
                c,
            );
            let prog_row = row![
                pos_pill,
                interactive_seek_slider(frac, hero_accent, c.surface_hover, c.line, move |f| {
                    map_msg(ViewAction::MediaSeek(f))
                }),
                len_pill,
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            // 5 tactile double-outlined Pill controls — left button toggles Audiophile EQ Studio!
            let eq_btn = mouse_area(
                container(sekai_pill_btn(
                    ms_icon_box(
                        "\u{E429}",
                        17.5,
                        if args.media_eq_open { c.on_accent } else { c.ring_white },
                        18.0,
                        18.0,
                    ),
                    if args.media_eq_open {
                        v_grad(c.accent_mint, c.accent_cyan)
                    } else {
                        Background::Color(c.chip_fill)
                    },
                    12.0,
                    [7, 6],
                    c,
                    map_msg(ViewAction::MediaToggleEq),
                ))
                .width(40),
            )
            .on_right_press(map_msg(ViewAction::OpenEqPad));
            let prev_btn = container(sekai_pill_btn(
                ms_icon_box("\u{E045}", 22.0, c.ring_white, 24.0, 22.0),
                Background::Color(c.chip_fill),
                14.0,
                [8, 8],
                c,
                map_msg(ViewAction::MediaPrev),
            ))
            .width(56);
            let play_btn = container(sekai_pill_btn(
                row![
                    ms_icon_box(
                        if ex.media_playing { "\u{E034}" } else { "\u{E037}" },
                        22.0,
                        c.on_accent,
                        22.0,
                        22.0,
                    ),
                    text(if ex.media_playing { "Pause" } else { "Play" })
                        .font(BOLD_FONT)
                        .size(15.0)
                        .color(c.on_accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
                v_grad(plate_top, plate_bot),
                15.0,
                [8, 12],
                c,
                map_msg(ViewAction::MediaToggle),
            ))
            .width(Length::Fill);
            let next_btn = container(sekai_pill_btn(
                ms_icon_box("\u{E044}", 22.0, c.ring_white, 24.0, 22.0),
                Background::Color(c.chip_fill),
                14.0,
                [8, 8],
                c,
                map_msg(ViewAction::MediaNext),
            ))
            .width(56);
            let ee_gui_btn = container(sekai_pill_btn(
                ms_icon_box("\u{E89E}", 17.0, c.ring_white, 18.0, 18.0),
                Background::Color(c.chip_fill),
                12.0,
                [7, 6],
                c,
                map_msg(ViewAction::MediaOpenEasyEffects),
            ))
            .width(40);

            let controls = row![eq_btn, prev_btn, play_btn, next_btn, ee_gui_btn]
                .spacing(7)
                .align_y(Alignment::Center);

            // Always-visible compact EasyEffects DSP Status Strip
            let dsp_active = ee.running && !ee.bypassed;
            let bypass_pill = container(sekai_pill_btn(
                row![
                    sekai_diamond(
                        6.5,
                        if dsp_active { c.on_accent } else { c.coral },
                        Color::TRANSPARENT,
                    ),
                    text(if dsp_active { "DSP ON" } else { "BYPASS" })
                        .font(BOLD_FONT)
                        .size(10.5)
                        .color(if dsp_active { c.on_accent } else { c.ring_white }),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
                .into(),
                if dsp_active {
                    v_grad(c.accent_mint, c.accent_cyan)
                } else {
                    Background::Color(c.chip_fill)
                },
                11.0,
                [5, 8],
                c,
                map_msg(ViewAction::MediaToggleBypass),
            ))
            .width(92);

            let active_preset_lbl = if ee.active_preset.is_empty() {
                "EasyEffects Preset".to_string()
            } else {
                truncate_chars(&ee.active_preset, 22)
            };
            let preset_chip = button(
                container(
                    row![
                        ms_icon_box("\u{E01D}", 14.0, c.accent_mint, 15.0, 15.0),
                        text(active_preset_lbl)
                            .font(BOLD_FONT)
                            .size(11.0)
                            .color(c.ink),
                        Space::new().width(Length::Fill),
                        text(if args.media_eq_open { "▴" } else { "▾" })
                            .font(BOLD_FONT)
                            .size(11.0)
                            .color(c.accent_mint),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: Color { a: 0.45, ..c.surface_divider },
                        width: 1.3,
                        radius: 11.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .width(Length::Fill)
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(map_msg(ViewAction::MediaToggleEq));

            let lyrics_open = args.media_lyrics_open;
            let lyrics_btn = container(sekai_pill_btn(
                row![
                    ms_icon_box(
                        "\u{E05F}",
                        14.0,
                        if lyrics_open { c.on_accent } else { c.ring_white },
                        15.0,
                        15.0,
                    ),
                    text("Lirik")
                        .font(BOLD_FONT)
                        .size(10.5)
                        .color(if lyrics_open { c.on_accent } else { c.ring_white })
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                if lyrics_open {
                    v_grad(c.accent_mint, c.accent_cyan)
                } else {
                    Background::Color(c.chip_fill)
                },
                11.0,
                [5, 8],
                c,
                map_msg(ViewAction::MediaToggleLyrics),
            ))
            .width(74);

            let dsp_strip = row![bypass_pill, preset_chip, lyrics_btn]
                .spacing(7)
                .align_y(Alignment::Center);

            let mut main_col = column![top_strip, plate, prog_row, controls, dsp_strip].spacing(10);

            // Expandable Audiophile EQ & EasyEffects Preset Studio
            if args.media_eq_open {
                let preset_count_lbl = if ee.presets.is_empty() {
                    "no presets"
                } else {
                    "saved"
                };
                // Count rides in its own subtle chip pill; tabs keep static-str labels
                let eq_tabs = row![
                    sekai_segment_switch(
                        vec![
                            ("10-Band EQ", args.media_eq_tab == 0, map_msg(ViewAction::MediaSetEqTab(0))),
                            ("EasyEffects Presets", args.media_eq_tab == 1, map_msg(ViewAction::MediaSetEqTab(1))),
                        ],
                        c,
                    ),
                    Space::new().width(Length::Fill),
                    sekai_chip_pill(
                        text(format!(
                            "{} · {}",
                            ee.presets.len(),
                            preset_count_lbl
                        ))
                        .font(BOLD_FONT)
                        .size(9.5)
                        .color(c.ink_sub)
                        .into(),
                        Background::Color(c.chip_fill),
                        11.0,
                        [4, 8],
                        c,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                let studio_body: Element<'a, M> = if args.media_eq_tab == 0 {
                    let bands = if ee.bands.len() >= 10 {
                        ee.bands.clone()
                    } else {
                        [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]
                            .into_iter()
                            .map(|freq| wibu_proto::EqBand { freq, gain: 0.0, q: 1.414 })
                            .collect()
                    };
                    let graph = eq_graph_widget(
                        bands,
                        !dsp_active,
                        *args.spectrum_bars,
                        *args.spectrum_peaks,
                        c,
                        move |idx, gain, commit| map_msg(ViewAction::MediaSetBand(idx, gain, commit)),
                    );

                    let preamp_row = container(
                        row![
                            text("PREAMP")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.ink_sub)
                                .width(52),
                            preamp_slider(ee.input_gain, c, move |db, commit| {
                                map_msg(ViewAction::MediaSetPreamp(db, commit))
                            }),
                            text(format!("{:+.1} dB", ee.input_gain))
                                .font(BOLD_FONT)
                                .size(10.5)
                                .color(c.ink)
                                .width(54)
                                .align_x(iced::alignment::Horizontal::Right),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([5, 10])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_hover)),
                        border: Border {
                            color: Color { a: 0.30, ..c.surface_divider },
                            width: 1.0,
                            radius: 11.0.into(),
                        },
                        ..Default::default()
                    });

                    let mut curve_row = row![].spacing(5).align_y(Alignment::Center);
                    for curve in EqCurvePreset::ALL {
                        let is_act = curve.matches_bands(&ee.bands, ee.input_gain);
                        curve_row = curve_row.push(
                            button(
                                container(
                                    text(curve.label())
                                        .font(BOLD_FONT)
                                        .size(10.0)
                                        .color(if is_act { c.on_accent } else { c.ink }),
                                )
                                .width(Length::Fill)
                                .center_x(Length::Fill)
                                .padding([5, 4]),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                                button::Style {
                                    background: Some(if is_act {
                                        v_grad(c.accent_mint, c.accent_cyan)
                                    } else if hov {
                                        Background::Color(mix_col(c.surface_hover, c.accent_mint, 0.25))
                                    } else {
                                        Background::Color(c.chip_fill)
                                    }),
                                    border: Border {
                                        color: if is_act {
                                            c.ring_white
                                        } else if hov {
                                            c.accent_mint
                                        } else {
                                            Color { a: 0.45, ..c.surface_divider }
                                        },
                                        width: if is_act { 1.3 } else { 1.2 },
                                        radius: 9.0.into(),
                                    },
                                    text_color: if is_act { c.on_accent } else { c.ink },
                                    ..Default::default()
                                }
                            })
                            .on_press(map_msg(ViewAction::MediaApplyCurve(curve))),
                        );
                    }

                    // Auto-EQ per Audio Output Device strip (Headphones/IEM, Speakers, BT TWS, USB DAC)
                    let aeq = &args.audio.auto_eq;
                    let dev_label = if aeq.active_device_label.is_empty() {
                        "Output".to_string()
                    } else {
                        aeq.active_device_label.clone()
                    };
                    let bound_preset = aeq
                        .rules
                        .iter()
                        .find(|r| r.match_key == aeq.active_device_key && !r.preset.trim().is_empty())
                        .map(|r| r.preset.as_str())
                        .unwrap_or("Not linked");
                    let aeq_on = aeq.enabled;
                    let auto_eq_row = container(
                        row![
                            ms_icon_box(
                                if aeq.active_device_key == "headphones" {
                                    "\u{f01f}"
                                } else if aeq.active_device_key == "bluetooth" {
                                    "\u{e1a7}"
                                } else {
                                    "\u{e32d}"
                                },
                                16.0,
                                if aeq_on { c.accent_mint } else { c.ink_sub },
                                20.0,
                                22.0,
                            ),
                            column![
                                text(format!("AUTO-EQ · {dev_label}"))
                                    .font(BOLD_FONT)
                                    .size(9.0)
                                    .color(c.ink_sub),
                                text(truncate_chars(bound_preset, 22))
                                    .font(BOLD_FONT)
                                    .size(10.0)
                                    .color(c.ink),
                            ]
                            .spacing(1)
                            .width(Length::Fill),
                            button(
                                text("Bind Here")
                                    .font(BOLD_FONT)
                                    .size(9.5)
                                    .color(c.ink),
                            )
                            .padding([4, 8])
                            .on_press(map_msg(ViewAction::MediaBindAutoEqCurrent))
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered);
                                button::Style {
                                    background: Some(Background::Color(if hov {
                                        mix_col(c.chip_fill, c.accent_cyan, 0.28)
                                    } else {
                                        c.chip_fill
                                    })),
                                    border: Border {
                                        color: if hov { c.accent_mint } else { c.surface_divider },
                                        width: 1.0,
                                        radius: 8.0.into(),
                                    },
                                    ..Default::default()
                                }
                            }),
                            button(
                                text(if aeq_on { "AUTO ON" } else { "AUTO OFF" })
                                    .font(BOLD_FONT)
                                    .size(9.5)
                                    .color(if aeq_on { c.on_accent } else { c.ink_sub }),
                            )
                            .padding([4, 8])
                            .on_press(map_msg(ViewAction::MediaToggleAutoEq))
                            .style(move |_, _| button::Style {
                                background: Some(Background::Color(if aeq_on {
                                    c.green
                                } else {
                                    c.chip_fill
                                })),
                                border: Border {
                                    color: if aeq_on { c.ring_white } else { c.surface_divider },
                                    width: 1.1,
                                    radius: 8.0.into(),
                                },
                                ..Default::default()
                            }),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([5, 9])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_hover)),
                        border: Border {
                            color: Color { a: 0.32, ..c.surface_divider },
                            width: 1.0,
                            radius: 11.0.into(),
                        },
                        ..Default::default()
                    });

                    let chain_hint = if ee.active_plugins.is_empty() {
                        "Drag/scroll band · Right-click reset · Live FFT".to_string()
                    } else {
                        let chain = ee
                            .active_plugins
                            .iter()
                            .map(|p| p.split('#').next().unwrap_or(p))
                            .collect::<Vec<_>>()
                            .join(" → ");
                        format!("Chain: {chain}")
                    };
                    let footer = text(truncate_chars(&chain_hint, 52))
                        .size(9.5)
                        .color(c.ink_sub);

                    column![graph, preamp_row, curve_row, auto_eq_row, footer]
                        .spacing(7)
                        .into()
                } else {
                    // Presets Browser Tab: Most-Used Quick Grid + Search + Category Chips + Scrollable List
                    let mut pcol = column![].spacing(7);

                    if !ee.most_used.is_empty() {
                        let mut fav_r1 = row![].spacing(6);
                        let mut fav_r2 = row![].spacing(6);
                        for (i, fav) in ee.most_used.iter().take(4).enumerate() {
                            let is_act = ee.active_preset == *fav;
                            let fav_clone = fav.clone();
                            let chip = button(
                                container(
                                    row![
                                        sekai_diamond(
                                            6.0,
                                            if is_act { c.on_accent } else { c.accent_mint },
                                            Color::TRANSPARENT,
                                        ),
                                        text(truncate_chars(fav, 19))
                                            .font(BOLD_FONT)
                                            .size(10.2)
                                            .color(if is_act { c.on_accent } else { c.ink }),
                                    ]
                                    .spacing(5)
                                    .align_y(Alignment::Center),
                                )
                                .width(Length::Fill)
                                .padding([5, 8]),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                                button::Style {
                                    background: Some(if is_act {
                                        v_grad(c.accent_mint, c.accent_cyan)
                                    } else if hov {
                                        Background::Color(mix_col(c.surface_hover, c.accent_mint, 0.22))
                                    } else {
                                        Background::Color(c.chip_fill)
                                    }),
                                    border: Border {
                                        color: if is_act { c.ring_white } else { Color { a: 0.45, ..c.surface_divider } },
                                        width: 1.3,
                                        radius: 10.0.into(),
                                    },
                                    text_color: c.ink,
                                    ..Default::default()
                                }
                            })
                            .on_press(map_msg(ViewAction::MediaLoadPreset(fav_clone)));
                            if i < 2 {
                                fav_r1 = fav_r1.push(chip);
                            } else {
                                fav_r2 = fav_r2.push(chip);
                            }
                        }
                        pcol = pcol.push(
                            text(format!("MOST USED · {preset_count_lbl}"))
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.ink_sub),
                        );
                        pcol = pcol.push(fav_r1);
                        if ee.most_used.len() > 2 {
                            pcol = pcol.push(fav_r2);
                        }
                    }

                    // Search box
                    let search = text_input("Cari preset EasyEffects...", args.media_preset_query)
                        .on_input(move |s| map_msg(ViewAction::MediaPresetSearch(s)))
                        .padding([6, 11])
                        .size(11.5)
                        .style(move |_, _| text_input::Style {
                            background: Background::Color(c.chip_fill),
                            border: Border {
                                color: Color { a: 0.55, ..c.surface_divider },
                                width: 1.4,
                                radius: 10.0.into(),
                            },
                            icon: c.accent_mint,
                            placeholder: c.ink_sub,
                            value: c.ink,
                            selection: Color { a: 0.35, ..c.accent_cyan },
                        });
                    pcol = pcol.push(search);

                    // Category filter pills
                    let mut cat_row = row![].spacing(5);
                    for cat in PresetCategory::ALL {
                        let on = args.media_preset_cat == cat;
                        cat_row = cat_row.push(
                            button(
                                container(
                                    text(cat.label())
                                        .font(BOLD_FONT)
                                        .size(10.0)
                                        .color(if on { c.on_accent } else { c.ink_sub }),
                                )
                                .width(Length::Fill)
                                .center_x(Length::Fill)
                                .padding([4, 4]),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, _| button::Style {
                                background: Some(Background::Color(if on {
                                    c.accent_mint
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if on { c.line } else { Color::TRANSPARENT },
                                    width: if on { 1.2 } else { 0.0 },
                                    radius: 8.0.into(),
                                },
                                text_color: c.ink,
                                ..Default::default()
                            })
                            .on_press(map_msg(ViewAction::MediaPresetCategory(cat))),
                        );
                    }
                    pcol = pcol.push(cat_row);

                    // Filtered scrollable preset list
                    let q_low = args.media_preset_query.trim().to_ascii_lowercase();
                    let mut list_col = column![].spacing(4);
                    let mut matched_n = 0usize;
                    for name in &ee.presets {
                        if !args.media_preset_cat.matches(name) {
                            continue;
                        }
                        if !q_low.is_empty() && !name.to_ascii_lowercase().contains(&q_low) {
                            continue;
                        }
                        matched_n += 1;
                        let is_act = ee.active_preset == *name;
                        let name_clone = name.clone();
                        list_col = list_col.push(
                            button(
                                container(
                                    row![
                                        sekai_diamond(
                                            6.5,
                                            if is_act { c.on_accent } else { c.accent_mint },
                                            Color::TRANSPARENT,
                                        ),
                                        text(truncate_chars(name, 38))
                                            .font(BOLD_FONT)
                                            .size(11.0)
                                            .color(if is_act { c.on_accent } else { c.ink }),
                                        Space::new().width(Length::Fill),
                                        text(if is_act { "ACTIVE" } else { "" })
                                            .font(BOLD_FONT)
                                            .size(9.0)
                                            .color(c.on_accent),
                                    ]
                                    .spacing(7)
                                    .align_y(Alignment::Center),
                                )
                                .width(Length::Fill)
                                .padding([6, 10]),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(move |_, st| {
                                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                                button::Style {
                                    background: Some(if is_act {
                                        v_grad(c.accent_mint, c.accent_cyan)
                                    } else if hov {
                                        Background::Color(mix_col(c.surface_hover, c.accent_mint, 0.20))
                                    } else {
                                        Background::Color(c.surface_hover)
                                    }),
                                    border: Border {
                                        color: if is_act { c.ring_white } else { Color::TRANSPARENT },
                                        width: if is_act { 1.3 } else { 0.0 },
                                        radius: 9.0.into(),
                                    },
                                    text_color: c.ink,
                                    ..Default::default()
                                }
                            })
                            .on_press(map_msg(ViewAction::MediaLoadPreset(name_clone))),
                        );
                    }
                    if matched_n == 0 {
                        list_col = list_col.push(
                            container(
                                text("No matching presets")
                                    .size(11.0)
                                    .color(c.ink_sub),
                            )
                            .width(Length::Fill)
                            .center_x(Length::Fill)
                            .padding([16, 8]),
                        );
                    }
                    pcol = pcol.push(
                        scrollable(list_col)
                            .direction(scrollable::Direction::Vertical(
                                scrollable::Scrollbar::hidden(),
                            ))
                            .height(Length::Fixed(164.0)),
                    );
                    pcol.into()
                };

                main_col = main_col.push(eq_tabs).push(studio_body);
            } else if args.media_lyrics_open {
                let lyr = args.lyrics;
                let float_on = args.floating_lyrics_on;

                let src_lbl = if lyr.state == "loading" {
                    "LOADING".to_string()
                } else if lyr.state == "instrumental" {
                    "INSTRUMENTAL".to_string()
                } else if !lyr.source.is_empty() {
                    lyr.source.to_ascii_uppercase()
                } else {
                    "LYRICS".to_string()
                };

                let mini_btn = |lbl: String, active: bool, msg: ViewAction| {
                    button(
                        text(lbl)
                            .font(BOLD_FONT)
                            .size(9.5)
                            .color(if active { c.on_accent } else { c.ink })
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([4, 7])
                    .on_press(map_msg(msg))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(Background::Color(if active {
                                c.accent_mint
                            } else if hov {
                                mix_col(c.chip_fill, c.accent_cyan, 0.24)
                            } else {
                                c.chip_fill
                            })),
                            border: Border {
                                color: if active { c.ring_white } else { c.surface_divider },
                                width: 1.1,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                };

                let lyr_toolbar = row![
                    container(
                        text(src_lbl)
                            .font(BOLD_FONT)
                            .size(9.0)
                            .color(c.on_accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([3, 7])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.accent_cyan)),
                        border: Border {
                            radius: 7.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                    Space::new().width(Length::Fill),
                    mini_btn("-0.25s".into(), false, ViewAction::MediaLyricsNudge(-250)),
                    text(format!("{:+}ms", lyr.offset_ms))
                        .font(BOLD_FONT)
                        .size(9.5)
                        .color(c.ink_sub),
                    mini_btn("+0.25s".into(), false, ViewAction::MediaLyricsNudge(250)),
                    mini_btn(
                        if float_on { "Float ON".into() } else { "Float".into() },
                        float_on,
                        ViewAction::MediaToggleFloatingLyrics,
                    ),
                    button(ms_icon_box("\u{E5D5}", 14.0, c.ink, 15.0, 15.0))
                        .padding([4, 5])
                        .on_press(map_msg(ViewAction::MediaLyricsRefresh))
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            border: Border {
                                color: c.surface_divider,
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            ..Default::default()
                        }),
                ]
                .spacing(5)
                .align_y(Alignment::Center);

                let lyr_body: Element<'a, M> = if ex.media_title.trim().is_empty() {
                    container(
                        text("Putar lagu terlebih dulu untuk mencari lirik sinkron")
                            .size(11.5)
                            .color(c.ink_sub),
                    )
                    .width(Length::Fill)
                    .height(168.0)
                    .center_x(Length::Fill)
                    .center_y(168.0)
                    .into()
                } else if lyr.state == "loading" {
                    container(
                        text("Mencari lirik sinkron (LRCLIB · NetEase)...")
                            .font(BOLD_FONT)
                            .size(12.0)
                            .color(c.accent_mint),
                    )
                    .width(Length::Fill)
                    .height(168.0)
                    .center_x(Length::Fill)
                    .center_y(168.0)
                    .into()
                } else if lyr.state == "instrumental" {
                    container(
                        text("♪  Trek Instrumental  ♪")
                            .font(BOLD_FONT)
                            .size(14.5)
                            .color(c.accent_mint),
                    )
                    .width(Length::Fill)
                    .height(168.0)
                    .center_x(Length::Fill)
                    .center_y(168.0)
                    .into()
                } else if lyr.synced && !lyr.lines.is_empty() {
                    let act_idx = active_lyric_index(&lyr.lines, args.media_pos_ms);
                    let center = act_idx.unwrap_or(0);
                    let start = center.saturating_sub(2);
                    let end = (start + 7).min(lyr.lines.len());
                    let mut col = column![].spacing(5).width(Length::Fill);
                    for (idx, line) in lyr.lines[start..end].iter().enumerate() {
                        let real_idx = start + idx;
                        let is_cur = act_idx == Some(real_idx);
                        let line_body: Element<'a, M> = if is_cur && !line.words.is_empty() {
                            let mut wr = row![].spacing(0).align_y(Alignment::Center);
                            let mut used = 0usize;
                            for w in &line.words {
                                if used >= 44 {
                                    break;
                                }
                                used += w.text.chars().count();
                                let col = if args.media_pos_ms >= w.start_ms as i64 {
                                    c.on_accent
                                } else {
                                    Color { a: 0.50, ..c.on_accent }
                                };
                                wr = wr.push(text(w.text.as_str()).font(BOLD_FONT).size(13.0).color(col));
                            }
                            wr.into()
                        } else {
                            text(line.text.as_str())
                                .font(BOLD_FONT)
                                .size(if is_cur { 13.0 } else { 11.2 })
                                .color(if is_cur { c.on_accent } else { c.ink_sub })
                                .into()
                        };
                        let line_el = container(line_body)
                        .width(Length::Fill)
                        .padding(if is_cur { [6, 10] } else { [2, 10] })
                        .style(move |_| container::Style {
                            background: if is_cur {
                                Some(v_grad(c.accent_mint, c.accent_cyan))
                            } else {
                                None
                            },
                            border: Border {
                                color: if is_cur { c.ring_white } else { Color::TRANSPARENT },
                                width: if is_cur { 1.3 } else { 0.0 },
                                radius: 9.0.into(),
                            },
                            ..Default::default()
                        });
                        col = col.push(line_el);
                    }
                    container(col)
                        .width(Length::Fill)
                        .height(186.0)
                        .padding([6, 4])
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.surface_hover)),
                            border: Border {
                                color: Color { a: 0.35, ..c.surface_divider },
                                width: 1.1,
                                radius: 12.0.into(),
                            },
                            ..Default::default()
                        })
                        .into()
                } else if !lyr.lines.is_empty() {
                    let mut pcol = column![].spacing(4).width(Length::Fill);
                    for line in &lyr.lines {
                        pcol = pcol.push(
                            text(line.text.as_str())
                                .size(11.5)
                                .color(c.ink),
                        );
                    }
                    scrollable(container(pcol).padding([8, 10]).width(Length::Fill))
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::hidden(),
                        ))
                        .height(186.0)
                        .into()
                } else {
                    container(
                        column![
                            text("Lirik belum ditemukan untuk lagu ini")
                                .font(BOLD_FONT)
                                .size(11.5)
                                .color(c.ink_sub),
                            mini_btn("Cari Ulang".into(), true, ViewAction::MediaLyricsRefresh),
                        ]
                        .spacing(8)
                        .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(168.0)
                    .center_x(Length::Fill)
                    .center_y(168.0)
                    .into()
                };

                main_col = main_col.push(lyr_toolbar).push(lyr_body);
            }

            let card_w = if args.media_eq_open || args.media_lyrics_open {
                424.0
            } else {
                382.0
            };
            let card = mouse_area(sekai_card(main_col.into(), card_w, 14, c))
                .on_press(map_msg(ViewAction::Noop));
            Some(
                container(card)
                    .width(Length::Fill)
                    .align_x(Alignment::Start)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 0.0,
                        bottom: 0.0,
                        left: 18.0,
                    })
                    .into(),
            )
}
