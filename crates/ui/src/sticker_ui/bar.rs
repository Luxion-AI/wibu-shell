use super::*;
use iced::widget::column;

pub fn view_bar<'a, M>(args: BarViewArgs<'a>, map_msg: fn(ViewAction) -> M) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let BarViewArgs {
        palette,
        laptop,
        niri,
        extras,
        notifications,
        active_icon,
        album_art,
        album_accent,
        audio_env,
        eq_phase,
        popup_highlighted: popup,
        popup_y,
        popup_progress,
        caffeine_on,
        night_light_on,
        modes,
        clock_24h,
        clock_seconds,
        tray,
        tray_icons,
        privacy,
        updates,
        bar_show_updates,
        bar_show_kb_layout,
        bar_style,
        ..
    } = &args;
    let is_capsule = *bar_style == "capsule";
    let is_straight = *bar_style == "straight";
    let is_transparent = *bar_style == "transparent";
    let bar_surface = mix_col(hex_color(&palette.deep), hex_color(&palette.surface), 0.35);
    let dark = hex_color(&palette.sticker_border);
    let deep = hex_color(&palette.deep);
    let primary_cont = hex_color(&palette.primary_cont);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let surface_var = hex_color(&palette.light_surface_var);
    let mint = hex_color(&palette.primary);
    let accent_hi = hex_color(&palette.light_accent);
    let cyan = hex_color(&palette.tertiary);
    let white = Color::WHITE;
    let dim_white = Color::from_rgba(1.0, 1.0, 1.0, 0.36);
    // 100% adaptive semantic hues derived straight from live wallpaper ThemePalette!
    let rose = hex_color(&palette.red);
    let coral = SekaiPalette::from_theme(palette).coral;
    let amber = hex_color(&palette.yellow);
    let lavender = hex_color(&palette.magenta);
    let green = hex_color(&palette.green);
    let ring_hover = mix_col(accent_hi, white, 0.72);
    let inner_bevel = Color::from_rgba(accent_hi.r, accent_hi.g, accent_hi.b, 0.30);
    let ws_colors = [cyan, rose, amber, lavender, green, mint];

    // Style-aware pill metrics (Float = full sticker double ring; Capsule/Straight = slim flat enamel; Transparent = borderless glassy tint)
    let pill_h = if is_capsule {
        31.0
    } else if is_straight {
        32.0
    } else if is_transparent {
        34.0
    } else {
        39.0
    };
    let pill_ring = if is_capsule || is_straight || is_transparent {
        0.0
    } else {
        2.6
    };
    let pill_bw = if is_capsule {
        1.4
    } else if is_straight || is_transparent {
        1.5
    } else {
        2.8
    };
    let pill_sh_y = if is_capsule {
        0.0
    } else if is_straight {
        1.5
    } else if is_transparent {
        2.0
    } else {
        4.0
    };
    let pill_rad = if is_capsule {
        13.0
    } else if is_straight {
        11.0
    } else if is_transparent {
        13.5
    } else {
        15.0
    };

    // Tonal enamel dark pill (subtle top-to-bottom depth + inner luminous hairline — never flat!)
    let chip_ps = |fill: Color, pad_x: u16| PillStyle {
        bg: if is_transparent {
            Background::Color(Color { a: 0.78, ..mix_col(fill, deep, 0.45) })
        } else {
            v_grad(mix_col(fill, primary_cont, 0.35), mix_col(fill, deep, 0.55))
        },
        border: if is_transparent {
            Color::from_rgba(accent_hi.r, accent_hi.g, accent_hi.b, 0.58)
        } else if is_capsule || is_straight {
            Color::from_rgba(1.0, 1.0, 1.0, 0.28)
        } else {
            dark
        },
        shadow: shadow_col,
        inner_rim: if is_capsule || is_straight {
            Color::TRANSPARENT
        } else {
            inner_bevel
        },
        ring_col: if is_capsule || is_straight || is_transparent {
            Color::TRANSPARENT
        } else {
            white
        },
        ring_hover: if is_capsule || is_straight || is_transparent {
            Color::from_rgba(mint.r, mint.g, mint.b, 0.22)
        } else {
            ring_hover
        },
        ring: pill_ring,
        border_w: pill_bw,
        height: pill_h,
        shadow_y: pill_sh_y,
        pad_x,
        radius: pill_rad,
    };
    let grad_ps = |top: Color, bot: Color, pad_x: u16, ring: f32| PillStyle {
        bg: v_grad(top, bot),
        border: if is_transparent {
            Color::from_rgba(1.0, 1.0, 1.0, 0.72)
        } else if is_capsule || is_straight {
            Color::from_rgba(1.0, 1.0, 1.0, 0.65)
        } else {
            dark
        },
        shadow: shadow_col,
        inner_rim: Color::from_rgba(1.0, 1.0, 1.0, 0.55),
        ring_col: if is_capsule || is_straight || is_transparent {
            Color::TRANSPARENT
        } else {
            white
        },
        ring_hover: if is_capsule || is_straight || is_transparent {
            Color::from_rgba(1.0, 1.0, 1.0, 0.25)
        } else {
            ring_hover
        },
        ring: if is_capsule || is_straight || is_transparent {
            0.0
        } else {
            ring
        },
        border_w: pill_bw,
        height: pill_h,
        shadow_y: pill_sh_y,
        pad_x,
        radius: pill_rad,
    };

    let (clock_hm, date_str) = local_clock_formatted(*clock_24h, *clock_seconds);

    // ---------------- LEFT: ActiveWindowKey + MediaPill (SekaiPop clean mint->cyan!) ----------------
    let focused_win = niri.windows.iter().find(|w| w.is_focused);
    let app_raw = focused_win.and_then(|w| w.app_id.as_deref()).unwrap_or("Desktop");
    let raw_title = focused_win.and_then(|w| w.title.as_deref()).unwrap_or("");
    let pretty_app = if app_raw.starts_with("chrome-") || app_raw.starts_with("chromium-") {
        if !raw_title.is_empty() {
            raw_title.split(" - ").last().unwrap_or(raw_title).trim()
        } else {
            "Web App"
        }
    } else {
        app_raw.rsplit('.').next().unwrap_or(app_raw)
    };
    let app_name = truncate_chars(pretty_app, 20);
    let win_title = if raw_title.is_empty() {
        "Wibu-Shell".into()
    } else {
        truncate_chars(raw_title, 32)
    };

    let app_letter = app_raw
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_else(|| "W".into());

    let icon_el: Element<'a, M> = match active_icon {
        ActiveAppIcon::Png(h) => iced::widget::image(h.clone())
            .width(20)
            .height(20)
            .content_fit(ContentFit::Contain)
            .into(),
        ActiveAppIcon::Svg(h) => iced::widget::svg(h.clone())
            .width(20)
            .height(20)
            .content_fit(ContentFit::Contain)
            .into(),
        ActiveAppIcon::None => container(
            text(app_letter)
                .size(13.0)
                .color(white)
                .line_height(1.0)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .width(22)
        .height(22)
        .center_x(22)
        .center_y(22)
        .style(move |_| container::Style {
            background: Some(Background::Color(dark)),
            border: Border {
                radius: 7.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into(),
    };

    let active_pill = sekai_pill(
        row![
            icon_el,
            column![
                text(app_name).font(BOLD_FONT).size(11.5).color(dark).line_height(1.0),
                text(win_title)
                    .size(8.6)
                    .color(Color::from_rgba(dark.r, dark.g, dark.b, 0.78))
                    .line_height(1.0),
            ]
            .spacing(1),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into(),
        grad_ps(mint, cyan, 9, 2.8),
        Some(map_msg(ViewAction::OpenLauncher)),
    );

    let media_active = !extras.media_title.is_empty();
    let is_mono_bar = palette.theme_preset.eq_ignore_ascii_case("mono");
    let c_bar = SekaiPalette::from_theme(palette);
    let media_pill = if media_active {
        let track = truncate_chars(&extras.media_title, 18);
        let sub = if !extras.media_artist.is_empty() {
            truncate_chars(&extras.media_artist, 20)
        } else if extras.media_playing {
            "Playing".into()
        } else {
            "Paused".into()
        };
        let is_spot = extras.media_player.to_ascii_uppercase().contains("SPOTIFY");
        let (m_top, m_bot, m_glow) =
            media_plate_colors(*album_accent, is_mono_bar, is_spot, c_bar);
        let m_ink = if (0.2126 * m_bot.r + 0.7152 * m_bot.g + 0.0722 * m_bot.b) > 0.42 {
            dark
        } else {
            white
        };
        let art_el: Element<'a, M> = if let Some(h) = album_art {
            container(
                iced::widget::image((*h).clone())
                    .width(26)
                    .height(26)
                    .content_fit(ContentFit::Cover),
            )
            .width(26)
            .height(26)
            .clip(true)
            .style(move |_| container::Style {
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.55),
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            ms_icon_box("\u{E6EE}", 18.0, m_ink, 24.0, 24.0)
        };
        let prog = if extras.media_len_secs > 0 {
            (extras.media_pos_secs as f32 / extras.media_len_secs as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let text_col_block = column![
            text(track)
                .font(BOLD_FONT)
                .size(10.0)
                .color(m_ink)
                .line_height(1.0)
                .wrapping(text::Wrapping::None),
            text(sub)
                .size(7.8)
                .color(Color { a: 0.78, ..m_ink })
                .line_height(1.0)
                .wrapping(text::Wrapping::None),
            sekai_progress_hairline(
                prog,
                *audio_env,
                Color::from_rgba(0.0, 0.0, 0.0, 0.22),
                mix_col(m_glow, white, 0.45),
                2.0,
            ),
        ]
        .spacing(1.5)
        .width(136);
        let text_col_clipped = container(text_col_block).width(136).clip(true);
        sekai_pill(
            row![
                art_el,
                container(rule::vertical(2))
                    .height(22)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color { a: 0.45, ..m_ink })),
                        ..Default::default()
                    }),
                text_col_clipped,
                Canvas::new(EqBarsCanvas {
                    playing: extras.media_playing,
                    phase: *eq_phase,
                    color: m_ink,
                })
                .width(18)
                .height(14),
            ]
            .spacing(7)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(m_top, m_bot, 7, 2.2),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Media))),
        )
    } else {
        // Calm dark-enamel resting pill when idle (blooms alive when music plays).
        sekai_pill(
            row![
                ms_icon("\u{E019}", 15.5, mint),
                text("Idle")
                    .font(MED_FONT)
                    .size(10.8)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into(),
            chip_ps(if *popup == BarPopup::Media { mix_col(dark, cyan, 0.25) } else { dark }, 10),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Media))),
        )
    };

    let media_pill = mouse_area(media_pill)
        .on_middle_press(map_msg(ViewAction::MediaToggle))
        .on_scroll(move |delta| {
            let y = match delta {
                mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
            };
            if y > 0.0 {
                map_msg(ViewAction::AdjustVolume(5))
            } else if y < 0.0 {
                map_msg(ViewAction::AdjustVolume(-5))
            } else {
                map_msg(ViewAction::Noop)
            }
        });

    let mut left_zone = row![active_pill, media_pill].spacing(7).align_y(Alignment::Center);
    if extras.recording {
        let pulse_bright = (extras.recording_secs % 2) == 0;
        let rec_dot = container(Space::new().width(8).height(8)).style(move |_| container::Style {
            background: Some(Background::Color(if pulse_bright {
                white
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.35)
            })),
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        let rec_pill = sekai_pill(
            row![
                rec_dot,
                text(format!("REC {}", fmt_mmss(extras.recording_secs)))
                    .font(BOLD_FONT)
                    .size(11.2)
                    .color(white),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(
                mix_col(coral, white, 0.14),
                coral,
                10,
                2.4,
            ),
            Some(map_msg(ViewAction::RunCommand("record"))),
        );
        left_zone = left_zone.push(rec_pill);
    }
    if privacy.any_live() {
        let mut priv_icons = row![].spacing(4).align_y(Alignment::Center);
        if !privacy.mic_apps.is_empty() {
            priv_icons = priv_icons.push(ms_icon("\u{e029}", 15.5, dark));
        }
        if !privacy.audio_apps.is_empty() {
            priv_icons = priv_icons.push(ms_icon("\u{e1b8}", 15.5, dark));
        }
        if !privacy.screen_apps.is_empty() {
            priv_icons = priv_icons.push(ms_icon("\u{e0e2}", 15.5, dark));
        }
        let priv_pill = sekai_pill(
            priv_icons.into(),
            grad_ps(mix_col(coral, white, 0.28), coral, 9, 2.2),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Privacy))),
        );
        left_zone = left_zone.push(priv_pill);
    }

    // ---------------- CENTER: Status, Weather*, Workspaces, Clock*, Date* ----------------
    let wifi_cp = if extras.wifi_on { "\u{E63E}" } else { "\u{E648}" };
    let bt_cp = if extras.bt_on { "\u{E1A7}" } else { "\u{E1A9}" };
    let spk_cp = if extras.volume_muted || extras.volume_pct == 0 {
        "\u{E04F}"
    } else {
        "\u{E050}"
    };

    let mut status_icons = row![
        ms_icon(wifi_cp, 17.5, if extras.wifi_on { white } else { dim_white }),
        ms_icon(bt_cp, 17.5, if extras.bt_on { white } else { dim_white }),
        ms_icon(spk_cp, 17.5, if extras.volume_muted { rose } else { white }),
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    if *night_light_on {
        status_icons = status_icons.push(ms_icon("\u{EF44}", 16.0, amber));
    }
    if *caffeine_on {
        status_icons = status_icons.push(ms_icon("\u{E541}", 16.0, mint));
    }
    if modes.game_active {
        status_icons = status_icons.push(ms_icon("\u{EA0B}", 16.0, coral));
    } else if modes.cinema_active {
        status_icons = status_icons.push(ms_icon("\u{E02C}", 16.0, amber));
    }

    let status_pill = mouse_area(sekai_pill(
        status_icons.into(),
        chip_ps(dark, 10),
        Some(map_msg(ViewAction::OpenHub)),
    ))
    .on_right_press(map_msg(ViewAction::OpenHubNet))
    .on_middle_press(map_msg(ViewAction::ToggleSpeakerMute))
    .on_scroll(move |delta| {
        let y = match delta {
            mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
        };
        if y > 0.0 {
            map_msg(ViewAction::AdjustVolume(5))
        } else if y < 0.0 {
            map_msg(ViewAction::AdjustVolume(-5))
        } else {
            map_msg(ViewAction::Noop)
        }
    });

    let weather_cp = match extras.weather_kind.as_str() {
        "sun" => "\u{E81A}",
        "rain" => "\u{F176}",
        _ => "\u{F15C}",
    };
    let weather_pill = sekai_pill(
        row![
            ms_icon(weather_cp, 19.0, white),
            text(extras.weather_temp.clone()).size(12.0).color(white),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if *popup == BarPopup::Weather { mix_col(dark, cyan, 0.25) } else { dark }, 10),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Weather))),
    );

    let mut outputs: Vec<&str> = Vec::new();
    for ws in &niri.workspaces {
        if let Some(out) = ws.output.as_deref()
            && !out.is_empty()
            && !outputs.contains(&out)
        {
            outputs.push(out);
        }
    }
    let multi_output = outputs.len() > 1;
    let active_output = niri
        .focused_output
        .as_deref()
        .filter(|o| outputs.contains(o))
        .or_else(|| outputs.first().copied());

    let any_ws_focused = niri.workspaces.iter().any(|w| w.is_focused);
    let mut ws_row = row![].spacing(5).align_y(Alignment::Center);
    if multi_output && let Some(out_name) = active_output {
        let short = if out_name.starts_with("eDP") {
            "eDP"
        } else if out_name.starts_with("HDMI") {
            "HDMI"
        } else if out_name.starts_with("DP") {
            "DP"
        } else {
            "MON"
        };
        ws_row = ws_row.push(sekai_pill(
            text(short)
                .font(BOLD_FONT)
                .size(10.5)
                .color(cyan)
                .into(),
            chip_ps(if *popup == BarPopup::Workspaces { mix_col(dark, cyan, 0.28) } else { dark }, 9),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Workspaces))),
        ));
    }
    for (i, ws) in niri.workspaces.iter().enumerate() {
        let urgent_any = niri
            .windows
            .iter()
            .any(|w| w.workspace_id == Some(ws.id) && w.is_urgent);
        if multi_output
            && let Some(out_name) = active_output
            && ws.output.as_deref() != Some(out_name)
            && !urgent_any
        {
            continue;
        }
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        let active = if any_ws_focused {
            ws.is_focused
        } else {
            ws.is_active
        };
        let other_display_active = any_ws_focused && ws.is_active && !ws.is_focused;
        let win_count = niri
            .windows
            .iter()
            .filter(|w| w.workspace_id == Some(ws.id))
            .count();
        let occupied = win_count > 0;
        let urgent = !active
            && niri
                .windows
                .iter()
                .any(|w| w.workspace_id == Some(ws.id) && w.is_urgent);
        let fill = if urgent {
            coral
        } else if active {
            ws_colors[i % ws_colors.len()]
        } else if other_display_active {
            mix_col(ws_colors[i % ws_colors.len()], surface_var, 0.45)
        } else if occupied {
            mint
        } else {
            surface_var
        };
        let ws_btn: Element<'a, M> = if !is_capsule && !is_straight && !is_transparent {
            let coin_sz = if active || urgent { 42.0 } else { 36.0 };
            button(sekai_ws_token(WsTokenArgs {
                label,
                active,
                occupied,
                urgent,
                other_display: other_display_active,
                window_count: win_count,
                fill,
                size: coin_sz,
                c: c_bar,
            }))
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)))
            .into()
        } else {
            let (ws_w, ws_h) = if is_capsule {
                (if active { 42.0 } else { 26.0 }, 26.0)
            } else {
                (if active { 34.0 } else { 28.0 }, 28.0)
            };
            button(
                container(
                    text(label)
                        .font(BOLD_FONT)
                        .size(if is_capsule { 12.0 } else { 13.0 })
                        .color(if urgent {
                            if crate::sekai::bright_fill_needs_dark_numeral(fill) {
                                c_bar.number_fill
                            } else {
                                c_bar.ring_white
                            }
                        } else {
                            dark
                        })
                        .line_height(1.0)
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(v_grad(mix_col(fill, white, 0.32), fill)),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, if active || urgent { 0.72 } else { 0.3 }),
                        width: 1.0,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .width(ws_w)
            .height(ws_h)
            .padding(2.2)
            .style(move |_, status| {
                let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov {
                        ring_hover
                    } else {
                        Color::TRANSPARENT
                    })),
                    border: Border {
                        color: Color::from_rgba(1.0, 1.0, 1.0, if active { 0.80 } else { 0.35 }),
                        width: 1.4,
                        radius: 999.0.into(),
                    },
                    shadow: Shadow {
                        color: if pill_sh_y > 0.0 {
                            shadow_col
                        } else {
                            Color::TRANSPARENT
                        },
                        offset: Vector::new(0.0, pill_sh_y),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }
            })
            .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)))
            .into()
        };
        let ws_wrapped = mouse_area(ws_btn)
            .on_right_press(map_msg(ViewAction::ToggleBarPopup(BarPopup::Workspaces)));
        ws_row = ws_row.push(ws_wrapped);
    }
    let ws_strip = mouse_area(ws_row).on_scroll(move |delta| {
        let y = match delta {
            mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
        };
        if y > 0.0 {
            map_msg(ViewAction::StepWorkspace(-1))
        } else if y < 0.0 {
            map_msg(ViewAction::StepWorkspace(1))
        } else {
            map_msg(ViewAction::Noop)
        }
    });

    let cal_active = *popup == BarPopup::Calendar;
    let clock_pill = sekai_pill(
        text(clock_hm).size(12.5).color(white).into(),
        chip_ps(if cal_active { mix_col(dark, rose, 0.25) } else { dark }, 11),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Calendar))),
    );

    let date_pill = sekai_pill(
        row![
            ms_icon("\u{EBCC}", 16.5, white),
            text(date_str).size(11.8).color(white),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if cal_active { mix_col(dark, rose, 0.25) } else { dark }, 10),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Calendar))),
    );

    // ---------------- RIGHT: Resources*, UtilKeys, Battery* ----------------
    let res_pill = sekai_pill(
        row![
            ms_icon("\u{E9E4}", 15.5, mint),
            text(format!("{}%", extras.cpu_pct)).size(11.2).color(white),
            ms_icon("\u{E322}", 15.5, cyan),
            text(format!("{}%", extras.ram_pct)).size(11.2).color(white),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if *popup == BarPopup::Resources { mix_col(dark, mint, 0.25) } else { dark }, 9),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Resources))),
    );

    let tool_hover = Color::from_rgba(1.0, 1.0, 1.0, 0.16);
    let profile_cp = match laptop.mode.as_str() {
        "performance" => "\u{E9E4}",
        "battery" => "\u{EC1A}",
        _ => "\u{EAF6}",
    };
    let profile_lit = (laptop.mode == "performance").then_some(Color::from_rgba(rose.r, rose.g, rose.b, 0.30));
    let mic_cp = if extras.mic_muted { "\u{E02B}" } else { "\u{E31D}" };
    let mic_lit = extras.mic_muted.then_some(Color::from_rgba(rose.r, rose.g, rose.b, 0.35));
    let rec_cp = if extras.recording { "\u{E047}" } else { "\u{F679}" };
    let rec_lit = extras.recording.then_some(Color::from_rgba(coral.r, coral.g, coral.b, 0.45));

    let unread_n = notifications.items.iter().filter(|n| !n.read).count();
    let notif_active = *popup == BarPopup::Notifications;
    let notif_btn: Element<'a, M> = if unread_n > 0 && !notifications.dnd {
        button(
            row![
                ms_icon_box("\u{e7f4}", 16.5, amber, 18.0, 22.0),
                text(format!("{}", unread_n.min(99)))
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(amber),
            ]
            .spacing(1)
            .align_y(Alignment::Center),
        )
        .height(24)
        .padding([0, 4])
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if notif_active {
                Some(Background::Color(Color::from_rgba(mint.r, mint.g, mint.b, 0.30)))
            } else if hov {
                Some(Background::Color(tool_hover))
            } else {
                None
            };
            button::Style {
                background: bg,
                border: Border {
                    radius: 7.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press(map_msg(ViewAction::ToggleBarPopup(BarPopup::Notifications)))
        .into()
    } else {
        util_key(
            if notifications.dnd { "\u{e7f6}" } else { "\u{e7f4}" },
            if notifications.dnd {
                rose
            } else if !notifications.items.is_empty() {
                amber
            } else {
                white
            },
            (*popup == BarPopup::Notifications)
                .then_some(Color::from_rgba(mint.r, mint.g, mint.b, 0.30)),
            tool_hover,
            map_msg(ViewAction::ToggleBarPopup(BarPopup::Notifications)),
        )
    };

    let wall_btn = mouse_area(util_key(
        "\u{E1BC}",
        white,
        None,
        tool_hover,
        map_msg(ViewAction::OpenWallpaperStudio),
    ))
    .on_right_press(map_msg(ViewAction::RunCommand("wallpapers")));

    let hub_btn = mouse_area(util_key(
        "\u{E429}",
        mint,
        None,
        tool_hover,
        map_msg(ViewAction::OpenHub),
    ))
    .on_right_press(map_msg(ViewAction::OpenSettings));

    let utils_pill = sekai_pill(
        row![
            util_key("\u{F7D2}", white, None, tool_hover, map_msg(ViewAction::RunCommand("screenshot"))),
            util_key("\u{E3B8}", white, None, tool_hover, map_msg(ViewAction::RunCommand("picker"))),
            util_key(mic_cp, if extras.mic_muted { rose } else { white }, mic_lit, tool_hover, map_msg(ViewAction::ToggleMic)),
            util_key(profile_cp, if laptop.mode == "performance" { rose } else { mint }, profile_lit, tool_hover, map_msg(ViewAction::CyclePowerMode)),
            util_key(rec_cp, if extras.recording { coral } else { white }, rec_lit, tool_hover, map_msg(ViewAction::RunCommand("record"))),
            wall_btn,
            util_key("\u{E9B0}", white, None, tool_hover, map_msg(ViewAction::RunCommand("overview"))),
            notif_btn,
            util_key("\u{E5C3}", mint, None, tool_hover, map_msg(ViewAction::OpenLauncher)),
            hub_btn,
            util_key("\u{F8C7}", rose, None, Color::from_rgba(rose.r, rose.g, rose.b, 0.22), map_msg(ViewAction::OpenPowerMenu)),
        ]
        .spacing(1)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(dark, 6),
        None,
    );

    let cap = laptop.power_supply.battery_capacity.clamp(0, 100) as u8;
    let ac = laptop.power_supply.ac_online;
    let bat_col = if cap <= 15 && !ac { coral } else { white };
    let bat_pill = mouse_area(sekai_pill(
        row![
            ms_icon(battery_icon_cp(cap, ac), 18.5, bat_col),
            text(format!("{cap}%")).size(12.0).color(white),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into(),
        chip_ps(if *popup == BarPopup::Battery { mix_col(dark, cyan, 0.25) } else { dark }, 10),
        Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Battery))),
    ))
    .on_scroll(move |delta| {
        let y = match delta {
            mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
        };
        if y > 0.0 {
            map_msg(ViewAction::AdjustBrightness(5))
        } else if y < 0.0 {
            map_msg(ViewAction::AdjustBrightness(-5))
        } else {
            map_msg(ViewAction::Noop)
        }
    });

    let mut right_zone = row![].spacing(6).align_y(Alignment::Center);

    // Context-aware live status pill (visible only while active!)
    if extras.recording {
        right_zone = right_zone.push(sekai_pill(
            row![
                ms_icon("\u{e047}", 14.5, white),
                text(if extras.recording_secs == 0 {
                    "REC".to_string()
                } else {
                    format!("REC {}", fmt_mmss(extras.recording_secs))
                })
                .font(BOLD_FONT)
                .size(10.0)
                .color(white),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(mix_col(coral, white, 0.14), coral, 10, 2.0),
            Some(map_msg(ViewAction::RunCommand("record"))),
        ));
    } else if modes.game_active {
        right_zone = right_zone.push(sekai_pill(
            row![
                ms_icon("\u{e30f}", 14.0, dark),
                text("GAME").font(BOLD_FONT).size(9.8).color(dark),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(mix_col(amber, white, 0.18), amber, 9, 2.0),
            Some(map_msg(ViewAction::OpenHub)),
        ));
    } else if modes.cinema_active {
        right_zone = right_zone.push(sekai_pill(
            row![
                ms_icon("\u{e02c}", 14.0, dark),
                text("CINEMA").font(BOLD_FONT).size(9.8).color(dark),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            grad_ps(mix_col(lavender, white, 0.18), lavender, 9, 2.0),
            Some(map_msg(ViewAction::OpenHub)),
        ));
    } else if notifications.dnd {
        right_zone = right_zone.push(sekai_pill(
            row![
                ms_icon("\u{e7f6}", 13.5, rose),
                text("DND").font(BOLD_FONT).size(9.5).color(white),
            ]
            .spacing(3)
            .align_y(Alignment::Center)
            .into(),
            chip_ps(mix_col(dark, rose, 0.22), 9),
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Notifications))),
        ));
    }

    if privacy.discord_voice {
        let vc_muted = privacy.mic_muted;
        let vc_app = if privacy.discord_app.is_empty() {
            "Voice".to_string()
        } else {
            truncate_chars(&privacy.discord_app, 10)
        };
        let vc_pill = sekai_pill(
            row![
                ms_icon(
                    if vc_muted { "\u{e02b}" } else { "\u{e029}" },
                    15.5,
                    if vc_muted { white } else { dark },
                ),
                text(if vc_muted {
                    format!("Muted · {vc_app}")
                } else {
                    format!("Voice · {vc_app}")
                })
                .font(BOLD_FONT)
                .size(10.5)
                .color(if vc_muted { white } else { dark }),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            if vc_muted {
                grad_ps(mix_col(coral, white, 0.12), coral, 9, 2.2)
            } else {
                grad_ps(mix_col(mint, white, 0.25), mint, 9, 2.2)
            },
            Some(map_msg(ViewAction::ToggleMic)),
        );
        right_zone = right_zone.push(vc_pill);
    }

    if *bar_show_updates
        && (updates.total > 0 || updates.wibu_behind > 0 || updates.check_state == "checking")
    {
        let nudging = updates.total >= 25 || updates.wibu_behind > 0;
        let total_shown = updates.total + updates.wibu_behind;
        let upd_inner: Element<'a, M> = if total_shown > 0 {
            row![
                ms_icon("\u{e8d7}", 15.5, dark),
                text(format!("{total_shown}"))
                    .font(BOLD_FONT)
                    .size(11.0)
                    .color(dark),
            ]
            .spacing(3)
            .align_y(Alignment::Center)
            .into()
        } else {
            ms_icon("\u{e627}", 15.5, mint)
        };
        let upd_style = if total_shown > 0 {
            if nudging {
                grad_ps(mix_col(amber, white, 0.25), amber, 8, 2.2)
            } else {
                grad_ps(mint, cyan, 8, 2.2)
            }
        } else {
            chip_ps(dark, 8)
        };
        let upd_pill = mouse_area(sekai_pill(
            upd_inner,
            upd_style,
            Some(map_msg(ViewAction::ToggleBarPopup(BarPopup::Updates))),
        ))
        .on_right_press(map_msg(ViewAction::UpdatesRefresh));
        right_zone = right_zone.push(upd_pill);
    }

    if niri.keyboard_layouts.len() > 1 || (*bar_show_kb_layout && !niri.keyboard_layouts.is_empty()) {
        let cur_name = niri
            .keyboard_layouts
            .get(niri.current_layout_idx)
            .or_else(|| niri.keyboard_layouts.first())
            .map(String::as_str)
            .unwrap_or("US");
        let code = short_kb_layout_code(cur_name);
        let kb_pill = sekai_pill(
            row![
                ms_icon("\u{e312}", 14.5, mint),
                text(code).font(BOLD_FONT).size(10.5).color(white),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            chip_ps(dark, 8),
            Some(map_msg(ViewAction::SwitchKbLayout)),
        );
        right_zone = right_zone.push(kb_pill);
    }

    if !tray.items.is_empty() {
        let mut tray_row = row![].spacing(3).align_y(Alignment::Center);
        let mut unpinned_count = 0usize;
        let mut unpinned_attn = false;
        for it in &tray.items {
            if it.pinned {
                let ic: Element<'a, M> = match it
                    .icon_path
                    .as_deref()
                    .and_then(|p| tray_icons.get(p))
                {
                    Some(ActiveAppIcon::Png(h)) => iced::widget::image(h.clone())
                        .width(17)
                        .height(17)
                        .content_fit(ContentFit::Contain)
                        .into(),
                    Some(ActiveAppIcon::Svg(h)) => iced::widget::svg(h.clone())
                        .width(17)
                        .height(17)
                        .content_fit(ContentFit::Contain)
                        .into(),
                    _ => text(
                        it.title
                            .chars()
                            .next()
                            .unwrap_or('T')
                            .to_ascii_uppercase()
                            .to_string(),
                    )
                    .font(BOLD_FONT)
                    .size(11.0)
                    .color(mint)
                    .into(),
                };
                let left_msg = if it.item_is_menu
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
                let btn = button(container(ic).width(22).height(22).center_x(22).center_y(22))
                    .padding(0)
                    .on_press(map_msg(left_msg))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: if hov {
                                Some(Background::Color(tool_hover))
                            } else {
                                None
                            },
                            border: Border {
                                radius: 6.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    });
                let wrapped: Element<'a, M> = if let Some(mp) = &it.menu_path {
                    mouse_area(btn)
                        .on_right_press(map_msg(ViewAction::TrayOpenMenu {
                            service: it.service.clone(),
                            menu_path: mp.clone(),
                            title: it.title.clone(),
                        }))
                        .into()
                } else {
                    btn.into()
                };
                tray_row = tray_row.push(wrapped);
            } else {
                unpinned_count += 1;
                if it.status.eq_ignore_ascii_case("NeedsAttention") {
                    unpinned_attn = true;
                }
            }
        }
        let drop_btn = button(
            row![
                ms_icon(
                    "\u{e5cf}",
                    16.0,
                    if unpinned_attn { coral } else { white },
                ),
                text(format!(
                    "{}",
                    if unpinned_count > 0 {
                        unpinned_count
                    } else {
                        tray.items.len()
                    }
                ))
                .font(BOLD_FONT)
                .size(10.0)
                .color(if unpinned_attn { coral } else { mint }),
            ]
            .spacing(1)
            .align_y(Alignment::Center),
        )
        .height(22)
        .padding([0, 4])
        .on_press(map_msg(ViewAction::ToggleBarPopup(BarPopup::Tray)))
        .style(move |_, st| {
            let hov = matches!(st, button::Status::Hovered);
            button::Style {
                background: if hov {
                    Some(Background::Color(tool_hover))
                } else {
                    None
                },
                border: Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
        tray_row = tray_row.push(drop_btn);
        let tray_pill = sekai_pill(
            tray_row.into(),
            chip_ps(
                if *popup == BarPopup::Tray {
                    mix_col(dark, cyan, 0.25)
                } else {
                    dark
                },
                6,
            ),
            None,
        );
        right_zone = right_zone.push(tray_pill);
    }

    right_zone = right_zone
        .push(res_pill)
        .push(utils_pill)
        .push(bat_pill);

    let bar_content = row![
        container(left_zone)
            .width(Length::FillPortion(3))
            .align_x(Alignment::Start),
        row![status_pill, weather_pill, ws_strip, clock_pill, date_pill]
            .spacing(6)
            .align_y(Alignment::Center),
        container(right_zone)
            .width(Length::FillPortion(3))
            .align_x(Alignment::End),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let bar_row: Element<'a, M> = if is_capsule {
        let cap_inner = container(bar_content)
            .width(Length::Fill)
            .height(42)
            .padding([0, 10])
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(bar_surface)),
                border: Border {
                    color: white,
                    width: 2.0,
                    radius: 21.0.into(),
                },
                ..Default::default()
            });
        let cap_outer = container(cap_inner)
            .width(Length::Fill)
            .padding(2.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(dark)),
                border: Border {
                    color: dark,
                    width: 1.8,
                    radius: 23.0.into(),
                },
                shadow: Shadow {
                    color: shadow_col,
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });
        container(cap_outer)
            .height(56)
            .padding(iced::Padding {
                top: 4.0,
                right: 16.0,
                bottom: 4.0,
                left: 16.0,
            })
            .width(Length::Fill)
            .into()
    } else if is_straight {
        container(
            container(bar_content)
                .width(Length::Fill)
                .height(46)
                .padding([0, 16])
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(bar_surface)),
                    border: Border {
                        color: Color::from_rgba(accent_hi.r, accent_hi.g, accent_hi.b, 0.55),
                        width: 1.4,
                        radius: 0.0.into(),
                    },
                    shadow: Shadow {
                        color: shadow_col,
                        offset: Vector::new(0.0, 3.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                }),
        )
        .height(56)
        .width(Length::Fill)
        .into()
    } else {
        container(bar_content)
            .height(56)
            .padding([3, 16])
            .width(Length::Fill)
            .into()
    };

    if let Some(pop) = build_bar_popup(&args, map_msg) {
        let dy = *popup_y;
        let dim_a = 0.12 * popup_progress.clamp(0.0, 1.0);
        let dismiss_bg = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                    ..Default::default()
                }
            }),
        )
        .on_press(map_msg(ViewAction::CloseBarPopup))
        .on_right_press(map_msg(ViewAction::CloseBarPopup));

        let anim_pop: Element<'a, M> = float(
            container(pop).padding(iced::Padding {
                top: 6.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            }),
        )
        .translate(move |_, _| Vector::new(0.0, dy))
        .into();

        // Clip popup layer cleanly beneath bar_row so sliding in/out tucks smoothly behind the Top Bar.
        let popup_stage = container(stack![dismiss_bg, anim_pop])
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true);

        column![bar_row, popup_stage]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        bar_row
    }
}
