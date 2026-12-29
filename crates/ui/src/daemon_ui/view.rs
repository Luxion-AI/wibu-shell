use super::*;

impl WibuUiDaemon {
    pub(super) fn view(&self, id: Id) -> Element<'_, DaemonMsg> {
        let dim_a = self.scrim_anim.alpha.clamp(0.0, 0.22);

        if self.launcher_id == Some(id) && self.launcher_vis {
            wrap_with_scrim(
                self.launcher
                    .view(&self.palette, &self.launcher_cache)
                    .map(DaemonMsg::PhoneUi),
                LAUNCHER_SZ,
                Alignment::Center,
                Alignment::End,
                Padding::ZERO,
                dim_a,
            )
        } else if self.hub_id == Some(id) && self.hub_vis {
            wrap_with_scrim(
                self.hub
                    .view(&self.palette, &self.hub_cache)
                    .map(DaemonMsg::HubUi),
                HUB_SZ,
                Alignment::End,
                Alignment::End,
                Padding {
                    top: 0.0,
                    right: 16.0,
                    bottom: 14.0,
                    left: 0.0,
                },
                dim_a,
            )
        } else if self.power_id == Some(id) && self.power_vis {
            wrap_with_scrim(
                self.power
                    .view(&self.palette, &self.power_cache)
                    .map(DaemonMsg::PowerUi),
                POWER_SZ,
                Alignment::Center,
                Alignment::Center,
                Padding::ZERO,
                dim_a,
            )
        } else if self.pocket_id == Some(id) && self.pocket_vis {
            let (ax, pad) = self.pocket.alignment();
            wrap_with_scrim(
                self.pocket
                    .view(&self.palette, &self.pocket_cache)
                    .map(DaemonMsg::PocketUi),
                POCKET_SZ,
                ax,
                Alignment::End,
                pad,
                dim_a,
            )
        } else if self.mc_id == Some(id) && self.mc_vis {
            wrap_with_scrim(
                self.mc
                    .view(&self.palette, &self.mc_cache)
                    .map(DaemonMsg::Mc),
                MC_LAYER_SZ,
                Alignment::Center,
                Alignment::End,
                Padding::ZERO,
                dim_a,
            )
        } else if id == self.dock_id && self.dock_vis {
            self.dock
                .view(&self.palette, &self.extras, self.album_art.as_ref())
                .map(DaemonMsg::Dock)
        } else if self.notify_id == Some(id) && self.notify_vis {
            self.notify.view_toasts(&self.palette).map(DaemonMsg::Notify)
        } else if self.polkit_id == Some(id) && self.polkit_vis {
            self.polkit.view(&self.palette).map(DaemonMsg::Polkit)
        } else if self.shot_id == Some(id) && self.shot_vis {
            self.shot.view(&self.palette).map(DaemonMsg::Shot)
        } else if self.shot_preview_id == Some(id) && self.shot_preview_vis {
            self.shot_preview
                .view(&self.palette)
                .map(DaemonMsg::ShotPreview)
        } else if self.clip_id == Some(id) && self.clip_vis {
            self.clip_studio
                .view(&self.palette)
                .map(DaemonMsg::ClipStudio)
        } else if self.wall_id == Some(id) && self.wall_vis {
            self.wall_studio
                .view(&self.palette)
                .map(DaemonMsg::WallStudio)
        } else if self.wall_stage_id == Some(id) && self.wall_stage_vis {
            self.wall_stage
                .view(&self.palette)
                .map(DaemonMsg::WallStage)
        } else if self.display_id == Some(id) && self.display_vis {
            self.display_studio
                .view(&self.palette)
                .map(DaemonMsg::DisplayStudio)
        } else if self.settings_id == Some(id) && self.settings_vis {
            self.settings_studio
                .view(&self.palette, &self.modes)
                .map(DaemonMsg::Settings)
        } else if self.keybinds_id == Some(id) && self.keybinds_vis {
            self.keybinds_studio
                .view(&self.palette)
                .map(DaemonMsg::Keybinds)
        } else if self.emoji_id == Some(id) && self.emoji_vis {
            self.emoji_picker
                .view(&self.palette)
                .map(DaemonMsg::Emoji)
        } else if self.eq_pad_id == Some(id) && self.eq_pad_vis {
            self.eq_pad
                .view(
                    &self.palette,
                    &self.audio,
                    &self.spectrum.bars,
                    &self.spectrum.peaks,
                    self.shazam_busy,
                )
                .map(DaemonMsg::EqPad)
        } else if self.picker_id == Some(id) && self.picker_vis {
            if let Some(ref picker) = self.color_picker {
                picker.view(&self.palette).map(DaemonMsg::Picker)
            } else {
                Space::new().into()
            }
        } else if self.switcher_id == Some(id) && self.switcher_vis {
            self.switcher.view(&self.palette).map(DaemonMsg::Switcher)
        } else if self.wheel_id == Some(id) && self.wheel_vis {
            self.wheel.view(&self.palette).map(DaemonMsg::Wheel)
        } else if self.stash_id == Some(id) && self.stash_vis {
            self.stash.view(&self.palette, &self.niri).map(DaemonMsg::Stash)
        } else if self.sysmon_id == Some(id) && self.sysmon_vis {
            self.sys_monitor.view(&self.palette).map(DaemonMsg::SysMon)
        } else if self.welcome_id == Some(id) && self.welcome_vis {
            self.welcome_tour
                .view(&self.palette)
                .map(DaemonMsg::Welcome)
        } else if self.transition_id == Some(id) && self.transition_vis {
            self.transition_fx.view(&self.palette)
        } else if self.hud_id == Some(id) && self.hud_vis {
            if self.hud_edit.edit_mode {
                view_game_hud_move(
                    &self.palette,
                    &self.laptop,
                    &self.extras,
                    &self.modes,
                    &self.hud_edit,
                )
                .map(DaemonMsg::Hud)
            } else {
                view_game_hud(
                    &self.palette,
                    &self.laptop,
                    &self.extras,
                    &self.modes,
                    self.hud_edit.x,
                )
            }
        } else if self.lyrics_hud_id == Some(id) && self.lyrics_hud_vis {
            view_lyrics_hud(
                &self.palette,
                &self.extras,
                &self.lyrics,
                self.current_media_pos_ms(),
            )
        } else if self.desktop_id == Some(id) && self.desktop_vis {
            self.desktop_widgets
                .view(
                    &self.palette,
                    &self.laptop,
                    &self.extras,
                    &self.lyrics,
                    self.album_art.as_ref(),
                    self.current_media_pos_ms(),
                    &self.spectrum.bars,
                    &self.spectrum.peaks,
                    self.shell_cfg.clock_24h,
                    self.shell_cfg.desktop_auto_suspend,
                )
                .map(DaemonMsg::Desktop)
        } else if self.osd_id == Some(id) && self.osd_vis {
            view_osd(&self.palette, &self.osd, &self.osd_cache)
        } else if self.bar_popup_id == Some(id) && self.bar_popup_anim.is_active() {
            let pop_vis = self.bar_popup_anim.visible().unwrap_or(BarPopup::None);
            let pop_hi = self.bar_popup_anim.highlighted().unwrap_or(BarPopup::None);
            let pop_y = self.bar_popup_anim.slide_y(-52.0);
            let pop_prog = self.bar_popup_anim.progress;
            view_bar_popup(
                BarViewArgs {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    niri: &self.niri,
                    extras: &self.extras,
                    notifications: &self.notify.snapshot,
                    active_icon: &self.active_icon,
                    album_art: self.album_art.as_ref(),
                    album_accent: self.album_accent,
                    audio_env: self.audio_env,
                    eq_phase: self.eq_phase,
                    popup_visible: pop_vis,
                    popup_highlighted: pop_hi,
                    popup_y: pop_y,
                    popup_progress: pop_prog,
                    audio: &self.audio,
                    spectrum_bars: &self.spectrum.bars,
                    spectrum_peaks: &self.spectrum.peaks,
                    caffeine_on: self.extras.caffeine_on,
                    night_light_on: self.extras.night_light_on,
                    modes: &self.modes,
                    clock_24h: self.shell_cfg.clock_24h,
                    clock_seconds: self.shell_cfg.clock_seconds,
                    media_eq_open: self.media_eq_open,
                    media_eq_tab: self.media_eq_tab,
                    media_preset_query: &self.media_preset_query,
                    media_preset_cat: self.media_preset_cat,
                    weather_tab: self.weather_tab,
                    weather_hourly: self.weather_hourly,
                    cal_month_offset: self.cal_month_offset,
                    tray: &self.tray,
                    tray_icons: &self.tray_icons,
                    tray_menu_target: self
                        .tray_menu_target
                        .as_ref()
                        .map(|(s, m, t)| (s.as_str(), m.as_str(), t.as_str())),
                    tray_menu_entries: &self.tray_menu_entries,
                    privacy: &self.privacy,
                    updates: &self.updates,
                    bar_show_updates: self.shell_cfg.bar_show_updates,
                    bar_show_kb_layout: self.shell_cfg.bar_show_kb_layout,
                    bar_style: &self.shell_cfg.bar_style,
                    lyrics: &self.lyrics,
                    media_pos_ms: self.current_media_pos_ms(),
                    media_lyrics_open: self.media_lyrics_open,
                    floating_lyrics_on: self.lyrics_hud_vis,
                    shazam_busy: self.shazam_busy,
                },
                DaemonMsg::Action,
            )
        } else if id == self.bar_id && self.bar_vis {
            let pop_hi = self.bar_popup_anim.highlighted().unwrap_or(BarPopup::None);
            let bar_el = view_bar(
                BarViewArgs {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    niri: &self.niri,
                    extras: &self.extras,
                    notifications: &self.notify.snapshot,
                    active_icon: &self.active_icon,
                    album_art: self.album_art.as_ref(),
                    album_accent: self.album_accent,
                    audio_env: self.audio_env,
                    eq_phase: self.eq_phase,
                    popup_visible: BarPopup::None,
                    popup_highlighted: pop_hi,
                    popup_y: 0.0,
                    popup_progress: 0.0,
                    audio: &self.audio,
                    spectrum_bars: &self.spectrum.bars,
                    spectrum_peaks: &self.spectrum.peaks,
                    caffeine_on: self.extras.caffeine_on,
                    night_light_on: self.extras.night_light_on,
                    modes: &self.modes,
                    clock_24h: self.shell_cfg.clock_24h,
                    clock_seconds: self.shell_cfg.clock_seconds,
                    media_eq_open: self.media_eq_open,
                    media_eq_tab: self.media_eq_tab,
                    media_preset_query: &self.media_preset_query,
                    media_preset_cat: self.media_preset_cat,
                    weather_tab: self.weather_tab,
                    weather_hourly: self.weather_hourly,
                    cal_month_offset: self.cal_month_offset,
                    tray: &self.tray,
                    tray_icons: &self.tray_icons,
                    tray_menu_target: None,
                    tray_menu_entries: &[],
                    privacy: &self.privacy,
                    updates: &self.updates,
                    bar_show_updates: self.shell_cfg.bar_show_updates,
                    bar_show_kb_layout: self.shell_cfg.bar_show_kb_layout,
                    bar_style: &self.shell_cfg.bar_style,
                    lyrics: &self.lyrics,
                    media_pos_ms: self.current_media_pos_ms(),
                    media_lyrics_open: self.media_lyrics_open,
                    floating_lyrics_on: self.lyrics_hud_vis,
                    shazam_busy: self.shazam_busy,
                },
                DaemonMsg::Action,
            );
            if self.bar_auto_hidden {
                if !self.bar_peek_hover && self.bar_y_spring.pos <= 0.015 {
                    mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                        .on_enter(DaemonMsg::BarEdgeEnter)
                        .into()
                } else {
                    let top_f = self.bar_active_top() as f32;
                    let dy = top_f + (1.0 - self.bar_y_spring.pos) * BAR_SLIDE_HIDDEN_Y;
                    let inner = float(bar_el).translate(move |_, _| Vector::new(0.0, dy));
                    mouse_area(inner)
                        .on_enter(DaemonMsg::BarEdgeEnter)
                        .on_exit(DaemonMsg::BarEdgeExit)
                        .into()
                }
            } else {
                let dy = (1.0 - self.bar_y_spring.pos) * BAR_SLIDE_HIDDEN_Y;
                if dy.abs() < 0.05 {
                    bar_el
                } else {
                    float(bar_el).translate(move |_, _| Vector::new(0.0, dy)).into()
                }
            }
        } else {
            Space::new().into()
        }
    }
}

fn wrap_with_scrim<'a>(
    inner: Element<'a, DaemonMsg>,
    sz: (u32, u32),
    ax: Alignment,
    ay: Alignment,
    pad: Padding,
    dim_a: f32,
) -> Element<'a, DaemonMsg> {
    let bg = mouse_area(
        container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
            container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                ..Default::default()
            }
        }),
    )
    .on_press(DaemonMsg::ClickOutside)
    .on_right_press(DaemonMsg::ClickOutside);

    let fg = container(
        container(inner)
            .width(Length::Fixed(sz.0 as f32))
            .height(Length::Fixed(sz.1 as f32)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(ax)
    .align_y(ay)
    .padding(pad);

    stack![bg, fg]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
