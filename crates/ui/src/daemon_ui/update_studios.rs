use super::*;

impl WibuUiDaemon {
    pub(super) fn handle_update_studios(&mut self, message: DaemonMsg) -> Task<DaemonMsg> {
        match message {
            DaemonMsg::Hud(msg) => match msg {
                HudMsg::DragStart => {
                    self.hud_edit.begin_drag();
                    Task::none()
                }
                HudMsg::FinishMove => self.set_hud_edit_mode(false),
                HudMsg::ResetPos => {
                    self.hud_edit.reset();
                    Task::none()
                }
                HudMsg::HideNow => {
                    self.hud_edit.edit_mode = false;
                    self.hud_edit.end_drag();
                    let mut cfg = self.shell_cfg.clone();
                    cfg.game_hud_on_game = false;
                    self.apply_shell_config(cfg.clone());
                    Task::batch([
                        Self::save_config_task(cfg),
                        Self::set_smart_mode_task(None, None, Some(false)),
                        self.set_hud_visible(false),
                    ])
                }
            },
            DaemonMsg::Desktop(msg) => match msg {
                DesktopMsg::ToggleAutoSuspend => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.desktop_auto_suspend = !cfg.desktop_auto_suspend;
                    self.apply_shell_config(cfg.clone());
                    self.desktop_widgets.status_hint = Some(if cfg.desktop_auto_suspend {
                        "Auto-Hide aktif: 0% CPU saat ada window terbuka".into()
                    } else {
                        "Always On aktif: widget selalu tampil di wallpaper".into()
                    });
                    Task::batch([Self::save_config_task(cfg), self.sync_desktop_widgets_surface()])
                }
                DesktopMsg::LyricsTogglePlay => self.handle_view_action(ViewAction::MediaToggle),
                DesktopMsg::LyricsNudge(d) => {
                    self.handle_view_action(ViewAction::MediaLyricsNudge(d))
                }
                DesktopMsg::ExitEditMode => {
                    self.desktop_widgets.handle_msg(msg);
                    self.sync_desktop_widgets_surface()
                }
                other => {
                    self.desktop_widgets.handle_msg(other);
                    if self.desktop_widgets.is_enabled(WidgetKind::Lyrics) {
                        return self.maybe_fetch_lyrics(false);
                    }
                    Task::none()
                }
            },
            DaemonMsg::Keybinds(msg) => match msg {
                KeybindsMsg::Noop => Task::none(),
                KeybindsMsg::Close => {
                    self.keybinds_studio.start_close();
                    Task::none()
                }
                KeybindsMsg::Refresh => {
                    self.keybinds_studio.reload();
                    Task::none()
                }
                KeybindsMsg::QueryChanged(q) => {
                    self.keybinds_studio.query = q;
                    Task::none()
                }
                KeybindsMsg::SetFilter(f) => {
                    self.keybinds_studio.filter = f;
                    Task::none()
                }
                KeybindsMsg::SetViewMode(m) => {
                    self.keybinds_studio.view_mode = m;
                    Task::none()
                }
                KeybindsMsg::SelectVisualKey(k) => {
                    self.keybinds_studio.selected_key = k;
                    Task::none()
                }
                KeybindsMsg::RunBind(idx) => {
                    if let Some(entry) = self.keybinds_studio.entries.get(idx).cloned() {
                        self.keybinds_studio.start_close();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(120));
                            execute_keybind(&entry);
                        });
                    }
                    Task::none()
                }
            },
            DaemonMsg::Emoji(msg) => match msg {
                EmojiMsg::Noop => Task::none(),
                EmojiMsg::Close => {
                    self.emoji_picker.start_close();
                    Task::none()
                }
                EmojiMsg::QueryChanged(q) => {
                    self.emoji_picker.query = q;
                    Task::none()
                }
                EmojiMsg::SetCat(cat) => {
                    self.emoji_picker.cat = cat;
                    self.emoji_picker.query.clear();
                    Task::none()
                }
                EmojiMsg::ToggleAutoPaste => {
                    self.emoji_picker.auto_paste = !self.emoji_picker.auto_paste;
                    Task::none()
                }
                EmojiMsg::Pick(glyph) => {
                    self.emoji_picker.record_recent(&glyph);
                    let do_paste = self.emoji_picker.auto_paste;
                    self.emoji_picker.start_close();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                copy_text_to_clipboard(&glyph);
                                if do_paste {
                                    spawn_delayed_auto_paste();
                                }
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
            },
            DaemonMsg::EqPad(msg) => match msg {
                EqPadMsg::Noop => Task::none(),
                EqPadMsg::Close => {
                    self.eq_pad.start_close();
                    Task::none()
                }
                EqPadMsg::SelectBand(i) => {
                    self.eq_pad.selected_band = i.min(9);
                    Task::none()
                }
                EqPadMsg::StepBand(d) => {
                    self.eq_pad.step_band(d);
                    Task::none()
                }
                EqPadMsg::NudgeSelectedGain(delta) => {
                    let idx = self.eq_pad.selected_band.min(9);
                    let cur = self
                        .audio
                        .easyeffects
                        .bands
                        .get(idx)
                        .map(|b| b.gain)
                        .unwrap_or(0.0);
                    self.eq_pad
                        .kick_left_stick(0.0, if delta > 0.0 { -0.85 } else { 0.85 });
                    self.handle_view_action(ViewAction::MediaSetBand(idx, cur + delta, true))
                }
                EqPadMsg::ResetSelectedBand => {
                    let idx = self.eq_pad.selected_band.min(9);
                    self.handle_view_action(ViewAction::MediaSetBand(idx, 0.0, true))
                }
                EqPadMsg::SetBand(i, g, commit) => {
                    self.eq_pad.selected_band = i.min(9);
                    self.handle_view_action(ViewAction::MediaSetBand(i, g, commit))
                }
                EqPadMsg::SetPreamp(db, commit) => {
                    self.handle_view_action(ViewAction::MediaSetPreamp(db, commit))
                }
                EqPadMsg::NudgePreamp(delta) => {
                    let next = (self.audio.easyeffects.input_gain + delta).clamp(-6.0, 6.0);
                    self.eq_pad
                        .kick_right_stick(0.0, if delta > 0.0 { -0.85 } else { 0.85 });
                    self.handle_view_action(ViewAction::MediaSetPreamp(next, true))
                }
                EqPadMsg::ToggleBypass => self.handle_view_action(ViewAction::MediaToggleBypass),
                EqPadMsg::ApplyCurve(curve) => {
                    self.handle_view_action(ViewAction::MediaApplyCurve(curve))
                }
                EqPadMsg::CyclePreset(delta) => {
                    self.eq_pad
                        .kick_right_stick(if delta > 0 { 0.85 } else { -0.85 }, 0.0);
                    let list = &self.audio.easyeffects.presets;
                    if list.is_empty() {
                        return Task::none();
                    }
                    let cur = list
                        .iter()
                        .position(|p| p == &self.audio.easyeffects.active_preset)
                        .unwrap_or(0);
                    let next = ((cur as isize + isize::from(delta)).rem_euclid(list.len() as isize))
                        as usize;
                    let target = list[next].clone();
                    self.handle_view_action(ViewAction::MediaLoadPreset(target))
                }
                EqPadMsg::LoadPreset(name) => {
                    self.handle_view_action(ViewAction::MediaLoadPreset(name))
                }
                EqPadMsg::ToggleAutoEq => self.handle_view_action(ViewAction::MediaToggleAutoEq),
                EqPadMsg::BindAutoEq => {
                    self.handle_view_action(ViewAction::MediaBindAutoEqCurrent)
                }
                EqPadMsg::ToggleScreenTab => {
                    self.eq_pad.toggle_screen_tab();
                    Task::none()
                }
                EqPadMsg::SetScreenTab(tab) => {
                    self.eq_pad.screen_tab = tab;
                    Task::none()
                }
                EqPadMsg::RecognizeSong => self.handle_view_action(ViewAction::MediaRecognizeSong),
                EqPadMsg::OpenEasyEffects => {
                    let _ = Command::new("easyeffects").spawn();
                    self.eq_pad.start_close();
                    Task::none()
                }
            },
            DaemonMsg::GamepadTick => {
                if !self.eq_pad_vis {
                    self.gamepad.disconnect();
                    self.eq_pad.gamepad_connected = false;
                    return Task::none();
                }
                let msgs = self.gamepad.poll(Instant::now());
                self.eq_pad.gamepad_connected = self.gamepad.is_connected();
                if self.gamepad.left_stick.0.abs() > 0.02 || self.gamepad.left_stick.1.abs() > 0.02 {
                    self.eq_pad
                        .kick_left_stick(self.gamepad.left_stick.0, self.gamepad.left_stick.1);
                }
                if self.gamepad.right_stick.0.abs() > 0.02 || self.gamepad.right_stick.1.abs() > 0.02 {
                    self.eq_pad
                        .kick_right_stick(self.gamepad.right_stick.0, self.gamepad.right_stick.1);
                }
                let mut tasks = Vec::new();
                for m in msgs {
                    tasks.push(self.update(DaemonMsg::EqPad(m)));
                }
                Task::batch(tasks)
            }
            DaemonMsg::PickerCaptured(cap) => {
                let Some(shot) = cap else {
                    Self::send_toast_bg("Color Picker".into(), "Gagal menangkap layar via grim".into());
                    return Task::none();
                };
                let sz = (shot.logical_w.max(320), shot.logical_h.max(240));
                self.color_picker = Some(ColorPickerState::new(shot));
                self.picker_vis = true;
                let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                let (id, show) = spawn_overlay(
                    sz,
                    full_anchor,
                    (0, 0, 0, 0),
                    Layer::Overlay,
                    KeyboardInteractivity::Exclusive,
                    false,
                );
                self.picker_id = Some(id);
                show
            }
            DaemonMsg::Picker(msg) => match msg {
                PickerMsg::Move(x, y) => {
                    if let Some(ref mut p) = self.color_picker {
                        p.cursor = iced::Point::new(x, y);
                    }
                    Task::none()
                }
                PickerMsg::ZoomDelta(d) => {
                    if let Some(ref mut p) = self.color_picker {
                        p.adjust_zoom(d);
                    }
                    Task::none()
                }
                PickerMsg::CycleFormat => {
                    if let Some(ref mut p) = self.color_picker {
                        p.format = p.format.next();
                    }
                    Task::none()
                }
                PickerMsg::Pick => {
                    if let Some(ref p) = self.color_picker {
                        let (formatted, hex) = p.current_formatted();
                        crate::color_picker::copy_text_to_clipboard(&formatted);
                        Self::send_toast_bg(
                            format!("Color Picker · {hex}"),
                            format!("Disalin ke clipboard: {formatted}"),
                        );
                    }
                    self.hide_picker()
                }
                PickerMsg::Cancel => self.hide_picker(),
            },
            DaemonMsg::Stash(msg) => match msg {
                StashMsg::Noop => Task::none(),
                StashMsg::Close => {
                    self.stash.start_close();
                    Task::none()
                }
                StashMsg::StashFocused(slot) => {
                    match self.stash.stash_focused(slot, &self.niri) {
                        Ok(txt) => Self::send_toast_bg("Stash Deck".into(), txt),
                        Err(e) => self.stash.set_status(e),
                    }
                    self.hide_stash()
                }
                StashMsg::Summon(slot) => {
                    match self.stash.summon_slot(slot, &self.niri) {
                        Ok(txt) => Self::send_toast_bg("Stash Deck".into(), txt),
                        Err(e) => self.stash.set_status(e),
                    }
                    self.hide_stash()
                }
                StashMsg::ClearSlot(slot) => {
                    self.stash.clear_slot(slot);
                    Task::none()
                }
                StashMsg::ToggleSlot(slot) => {
                    let occupied = self
                        .stash
                        .slots
                        .get(slot.saturating_sub(1) as usize)
                        .is_some_and(|s| s.is_occupied());
                    if occupied {
                        self.update(DaemonMsg::Stash(StashMsg::Summon(slot)))
                    } else {
                        self.update(DaemonMsg::Stash(StashMsg::StashFocused(slot)))
                    }
                }
            },
            DaemonMsg::Wheel(msg) => match msg {
                WheelMsg::Hover(hit) => {
                    if self.wheel.set_hover(hit) {
                        sfx_task("tick")
                    } else {
                        Task::none()
                    }
                }
                WheelMsg::Cancel => {
                    self.wheel.start_close();
                    Task::none()
                }
                WheelMsg::SwitchMode(mode) => {
                    self.wheel.set_mode(mode, &self.palette.theme_preset);
                    Task::none()
                }
                WheelMsg::ToggleThemePage => {
                    self.wheel.toggle_theme_page(&self.palette.theme_preset);
                    sfx_task("tick")
                }
                WheelMsg::ApplyScene(scene_id) => {
                    let close = self.hide_wheel();
                    let run = rpc_task(
                        Request::SceneApply {
                            id: scene_id.to_string(),
                        },
                        |r| match r {
                            Response::Ok { message } => Ok(message),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to apply scene".into()),
                        },
                        |res| match res {
                            Ok(_) => DaemonMsg::ThemeChanged,
                            Err(_) => DaemonMsg::Noop,
                        },
                    );
                    Task::batch([close, run])
                }
                WheelMsg::ActivateTheme(preset_id) => {
                    let close = self.hide_wheel();
                    let preset = preset_id.to_string();
                    let mode = if self.palette.theme_mode.is_empty() {
                        self.shell_cfg.theme_mode.clone()
                    } else {
                        self.palette.theme_mode.clone()
                    };
                    let mut cfg = self.shell_cfg.clone();
                    cfg.theme_preset = preset.clone();
                    cfg.theme_mode = mode.clone();
                    self.wall_studio.theme_preset = preset.clone();
                    self.settings_studio.config.theme_preset = preset.clone();
                    self.apply_shell_config(cfg.clone());
                    let custom_colors = if preset == "custom" {
                        Some(self.shell_cfg.custom_palette.clone())
                    } else {
                        None
                    };
                    Task::batch([
                        close,
                        Self::save_config_task(cfg),
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    match rpc(&Request::ThemeSetPreset {
                                        preset,
                                        mode,
                                        custom_colors,
                                    }) {
                                        Ok(Response::ThemePalette(p)) => Some(p),
                                        _ => None,
                                    }
                                })
                                .await
                                .ok()
                                .flatten()
                            },
                            |opt| match opt {
                                Some(p) => DaemonMsg::ThemeLoaded(p),
                                None => DaemonMsg::Noop,
                            },
                        ),
                    ])
                }
                WheelMsg::CycleThemeMode => {
                    let cur_mode = if self.palette.theme_mode.is_empty() {
                        self.shell_cfg.theme_mode.as_str()
                    } else {
                        self.palette.theme_mode.as_str()
                    };
                    let next_mode = match cur_mode {
                        "dark" => "darker",
                        "darker" => "light",
                        _ => "dark",
                    }
                    .to_string();
                    let preset = if self.palette.theme_preset.is_empty() {
                        self.shell_cfg.theme_preset.clone()
                    } else {
                        self.palette.theme_preset.clone()
                    };
                    let mut cfg = self.shell_cfg.clone();
                    cfg.theme_mode = next_mode.clone();
                    self.wall_studio.theme_mode = next_mode.clone();
                    self.settings_studio.config.theme_mode = next_mode.clone();
                    self.apply_shell_config(cfg.clone());
                    let custom_colors = if preset == "custom" {
                        Some(self.shell_cfg.custom_palette.clone())
                    } else {
                        None
                    };
                    Task::batch([
                        Self::save_config_task(cfg),
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    match rpc(&Request::ThemeSetPreset {
                                        preset,
                                        mode: next_mode,
                                        custom_colors,
                                    }) {
                                        Ok(Response::ThemePalette(p)) => Some(p),
                                        _ => None,
                                    }
                                })
                                .await
                                .ok()
                                .flatten()
                            },
                            |opt| match opt {
                                Some(p) => DaemonMsg::ThemeLoaded(p),
                                None => DaemonMsg::Noop,
                            },
                        ),
                    ])
                }
                WheelMsg::Activate(action) => {
                    let close = self.hide_wheel();
                    let run = match action {
                        WheelAction::Snip => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "screenshot".into(),
                            title: None,
                            value: None,
                        })),
                        WheelAction::Ocr => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "screenshot".into(),
                            title: Some("ocr".into()),
                            value: None,
                        })),
                        WheelAction::Picker => self.open_picker(),
                        WheelAction::Wallpapers => self.toggle_wall_stage(),
                        WheelAction::ControlHub => {
                            self.update(DaemonMsg::IpcRequest(Request::UiShow {
                                panel: "control".into(),
                                title: None,
                                value: None,
                            }))
                        }
                        WheelAction::EqPad => self.toggle_eq_pad(),
                        WheelAction::Clipboard => self.toggle_clipboard_studio(),
                        WheelAction::Lock => {
                            self.trigger_power_curtain(crate::PowerAction::Lock, None)
                        }
                    };
                    Task::batch([close, run])
                }
            },
            DaemonMsg::Switcher(msg) => match msg {
                SwitcherMsg::Noop => Task::none(),
                SwitcherMsg::Close => {
                    self.switcher.start_close();
                    Task::none()
                }
                SwitcherMsg::Activate(id) => {
                    self.switcher.start_close();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::NiriFocusWindow { id });
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                SwitcherMsg::ActivateSelected => {
                    if let Some(id) = self.switcher.selected_window_id() {
                        return self.update(DaemonMsg::Switcher(SwitcherMsg::Activate(id)));
                    }
                    self.switcher.start_close();
                    Task::none()
                }
                SwitcherMsg::CloseWindow(id) => {
                    self.switcher.entries.retain(|e| e.id != id);
                    if !self.switcher.entries.is_empty() {
                        self.switcher.selected =
                            self.switcher.selected.min(self.switcher.entries.len() - 1);
                    } else {
                        self.switcher.selected = 0;
                    }
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::NiriCloseWindow { id });
                            })
                            .await;
                        },
                        |()| DaemonMsg::NiriEvent,
                    )
                }
                SwitcherMsg::CloseSelected => {
                    if let Some(id) = self.switcher.selected_window_id() {
                        return self.update(DaemonMsg::Switcher(SwitcherMsg::CloseWindow(id)));
                    }
                    Task::none()
                }
            },
            DaemonMsg::SysMonTick => {
                if self.sysmon_vis {
                    Self::fetch_sysmon_task()
                } else {
                    Task::none()
                }
            }
            DaemonMsg::SysMonLoaded(snap) => {
                self.sys_monitor.push_snapshot(snap);
                Task::none()
            }
            DaemonMsg::SysKillDone(res) => {
                match res {
                    Ok(m) => self.sys_monitor.set_status(m),
                    Err(e) => self.sys_monitor.set_status(e),
                }
                Self::fetch_sysmon_task()
            }
            DaemonMsg::SysMon(msg) => match msg {
                SysMonMsg::Noop => Task::none(),
                SysMonMsg::Close => {
                    self.sys_monitor.start_close();
                    Task::none()
                }
                SysMonMsg::Refresh => Self::fetch_sysmon_task(),
                SysMonMsg::QueryChanged(q) => {
                    self.sys_monitor.query = q;
                    Task::none()
                }
                SysMonMsg::SetSort(s) => {
                    self.sys_monitor.sort = s;
                    Task::none()
                }
                SysMonMsg::ArmKillPid(pid) => {
                    self.sys_monitor.armed_kill = Some((pid, Instant::now()));
                    Task::none()
                }
                SysMonMsg::TerminatePid(pid) => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || match rpc(&Request::SysKillProcess {
                            pid,
                            force: false,
                        }) {
                            Ok(Response::Ok { message }) => Ok(message),
                            Ok(Response::Error { message }) => Err(message),
                            Err(e) => Err(e),
                            _ => Err("Gagal mengirim SIGTERM".into()),
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    DaemonMsg::SysKillDone,
                ),
                SysMonMsg::ConfirmKillPid(pid) => {
                    self.sys_monitor.armed_kill = None;
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || match rpc(&Request::SysKillProcess {
                                pid,
                                force: true,
                            }) {
                                Ok(Response::Ok { message }) => Ok(message),
                                Ok(Response::Error { message }) => Err(message),
                                Err(e) => Err(e),
                                _ => Err("Gagal mengirim SIGKILL".into()),
                            })
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                        },
                        DaemonMsg::SysKillDone,
                    )
                }
            },
            DaemonMsg::OutputsLoaded(res, ok_msg) => {
                match res {
                    Ok(outs) => {
                        self.settings_studio.set_outputs(outs);
                        if let Some(m) = ok_msg {
                            self.settings_studio.set_status(m);
                        }
                    }
                    Err(e) => {
                        self.settings_studio.set_status(format!("Display error: {e}"));
                    }
                }
                Task::none()
            }
            DaemonMsg::Welcome(msg) => match msg {
                WelcomeMsg::Noop => Task::none(),
                WelcomeMsg::Close => {
                    self.welcome_tour.start_close();
                    Task::none()
                }
                WelcomeMsg::Finish => {
                    self.welcome_tour.start_close();
                    let mut cfg = self.shell_cfg.clone();
                    cfg.welcome_seen = true;
                    self.apply_shell_config(cfg.clone());
                    Self::save_config_task(cfg)
                }
                WelcomeMsg::Next => {
                    self.welcome_tour.next_slide();
                    Task::none()
                }
                WelcomeMsg::Prev => {
                    self.welcome_tour.prev_slide();
                    Task::none()
                }
                WelcomeMsg::Goto(i) => {
                    self.welcome_tour.slide = i.min(crate::welcome_tour::TOTAL_SLIDES - 1);
                    Task::none()
                }
                WelcomeMsg::SetThemeMode(mode) => {
                    let preset = self.shell_cfg.theme_preset.clone();
                    let custom = self.shell_cfg.custom_palette.clone();
                    let mut cfg = self.shell_cfg.clone();
                    cfg.theme_mode = mode.clone();
                    self.apply_shell_config(cfg.clone());
                    Task::batch([
                        Self::save_config_task(cfg),
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    match rpc(&Request::ThemeSetPreset {
                                        preset,
                                        mode,
                                        custom_colors: Some(custom),
                                    }) {
                                        Ok(Response::ThemePalette(p)) => Some(p),
                                        _ => None,
                                    }
                                })
                                .await
                                .ok()
                                .flatten()
                            },
                            |opt| match opt {
                                Some(p) => DaemonMsg::ThemeLoaded(p),
                                None => DaemonMsg::Noop,
                            },
                        ),
                    ])
                }
                WelcomeMsg::OpenWallpaperStudio => {
                    self.welcome_tour.start_close();
                    self.toggle_wallpapers_tab(Some(WallStudioTab::Themes))
                }
                WelcomeMsg::OpenEqPad => {
                    self.welcome_tour.start_close();
                    self.toggle_eq_pad()
                }
                WelcomeMsg::OpenDesktopEdit => {
                    self.welcome_tour.start_close();
                    self.desktop_widgets.edit_mode = true;
                    self.sync_desktop_widgets_surface()
                }
                WelcomeMsg::OpenSysMonitor => {
                    self.welcome_tour.start_close();
                    self.toggle_sysmon()
                }
            },
            DaemonMsg::ShazamDone(res) => {
                self.shazam_busy = false;
                match res {
                    Ok(msg) => Self::send_toast_bg("Music Recognition".into(), msg),
                    Err(err) => Self::send_toast_bg("Music Recognition".into(), err),
                }
                Task::none()
            }
            DaemonMsg::WallStudio(msg) => match msg {
                WallStudioMsg::Noop => Task::none(),
                WallStudioMsg::Close => {
                    self.wall_studio.start_close();
                    Task::none()
                }
                WallStudioMsg::Refresh => {
                    self.wall_studio.status_override = None;
                    if self.wall_studio.tab == WallStudioTab::Wallhaven {
                        return self.fetch_wallhaven_task();
                    }
                    self.wall_studio.busy = true;
                    Self::fetch_wallpapers_task()
                }
                WallStudioMsg::SetTab(tab) => {
                    // Switching tabs also prunes thumbnail handles that are no
                    // longer in the active tab's result set (bounded RAM).
                    self.wall_studio.set_tab(tab);
                    if tab == WallStudioTab::Wallhaven {
                        let mut tasks = vec![focus(WidgetId::new(WALLHAVEN_SEARCH_ID))];
                        if self.wall_studio.wallhaven.items.is_empty() {
                            tasks.push(self.fetch_wallhaven_task());
                        }
                        return Task::batch(tasks);
                    }
                    Task::none()
                }
                WallStudioMsg::WallhavenQueryChanged(q) => {
                    self.wall_studio.wallhaven_query = q;
                    Task::none()
                }
                WallStudioMsg::WallhavenSubmit => {
                    self.wall_studio.wallhaven_page = 1;
                    self.wall_studio.status_override = None;
                    self.fetch_wallhaven_task()
                }
                WallStudioMsg::WallhavenSetSort(sort) => {
                    self.wall_studio.wallhaven_sort = sort;
                    self.wall_studio.wallhaven_page = 1;
                    self.fetch_wallhaven_task()
                }
                WallStudioMsg::WallhavenSetCategory(cat) => {
                    self.wall_studio.wallhaven_category = cat;
                    self.wall_studio.wallhaven_page = 1;
                    self.fetch_wallhaven_task()
                }
                WallStudioMsg::WallhavenPage(page) => {
                    self.wall_studio.wallhaven_page = page.max(1);
                    self.fetch_wallhaven_task()
                }
                WallStudioMsg::WallhavenDownload { id, url } => {
                    self.wall_studio.busy = true;
                    self.wall_studio.status_override =
                        Some(format!("Mengunduh wallhaven-{id} & menerapkan..."));
                    for it in &mut self.wall_studio.wallhaven.items {
                        if it.id == id {
                            it.downloaded = true;
                        }
                    }
                    let id_c = id.clone();
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let pal = match rpc(&Request::WallhavenDownload {
                                    id: id_c,
                                    url,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                };
                                let walls = match rpc(&Request::WallpaperList) {
                                    Ok(Response::Wallpapers(w)) => Some(w),
                                    _ => None,
                                };
                                (pal, walls)
                            })
                            .await
                            .ok()
                        },
                        |opt| match opt {
                            Some((Some(p), Some(w))) => Task::batch([
                                Task::done(DaemonMsg::ThemeLoaded(p)),
                                Task::done(DaemonMsg::WallpapersLoaded(w)),
                            ]),
                            Some((Some(p), None)) => Task::done(DaemonMsg::ThemeLoaded(p)),
                            Some((None, Some(w))) => Task::done(DaemonMsg::WallpapersLoaded(w)),
                            _ => Task::none(),
                        },
                    )
                    .then(|t| t)
                }
                WallStudioMsg::SetThemePreset(preset) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.theme_preset = preset.clone();
                    self.wall_studio.status_override = None;
                    self.shell_cfg.theme_preset = preset.clone();
                    self.settings_studio.config.theme_preset = preset.clone();
                    let mode = self.wall_studio.theme_mode.clone();
                    let custom_colors = if preset == "custom" {
                        Some(self.wall_studio.custom_palette.clone())
                    } else {
                        None
                    };
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset,
                                    mode,
                                    custom_colors,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::SetThemeMode(mode) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.theme_mode = mode.clone();
                    self.wall_studio.status_override = None;
                    self.shell_cfg.theme_mode = mode.clone();
                    self.settings_studio.config.theme_mode = mode.clone();
                    let preset = self.wall_studio.theme_preset.clone();
                    let custom_colors = if preset == "custom" {
                        Some(self.wall_studio.custom_palette.clone())
                    } else {
                        None
                    };
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset,
                                    mode,
                                    custom_colors,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::ShuffleCustomPalette => {
                    self.wall_studio.custom_shuffle_idx =
                        (self.wall_studio.custom_shuffle_idx + 1) % CUSTOM_PALETTE_SHUFFLES.len();
                    let next_pal: Vec<String> = CUSTOM_PALETTE_SHUFFLES
                        [self.wall_studio.custom_shuffle_idx]
                        .iter()
                        .map(|s| (*s).to_string())
                        .collect();
                    self.wall_studio.custom_palette = next_pal.clone();
                    self.wall_studio.theme_preset = "custom".into();
                    self.wall_studio.busy = true;
                    self.wall_studio.status_override =
                        Some("Palet Custom 5-Swatch baru diterapkan!".into());
                    self.shell_cfg.theme_preset = "custom".into();
                    self.shell_cfg.custom_palette = next_pal.clone();
                    let mode = self.wall_studio.theme_mode.clone();
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset: "custom".into(),
                                    mode,
                                    custom_colors: Some(next_pal),
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::SyncAllApps => {
                    self.wall_studio.busy = true;
                    self.wall_studio.status_override = Some(
                        "Sinkronisasi Vesktop/Vencord, Alacritty, Zed, Fish & Niri selesai!".into(),
                    );
                    Task::perform(
                        async {
                            tokio::task::spawn_blocking(|| {
                                let _ = rpc(&Request::ThemeSync);
                                match rpc(&Request::ThemePalette) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::Random => {
                    self.wall_studio.busy = true;
                    self.wall_studio.trigger_peek();
                    let cine = self.trigger_wallpaper_cine("Random");
                    let run = Task::perform(
                        async {
                            tokio::task::spawn_blocking(|| {
                                let pal = match rpc(&Request::WallpaperRandom { output: None }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                };
                                let walls = match rpc(&Request::WallpaperList) {
                                    Ok(Response::Wallpapers(w)) => Some(w),
                                    _ => None,
                                };
                                (pal, walls)
                            })
                            .await
                            .ok()
                        },
                        |opt| match opt {
                            Some((Some(p), Some(w))) => Task::batch([
                                Task::done(DaemonMsg::ThemeLoaded(p)),
                                Task::done(DaemonMsg::WallpapersLoaded(w)),
                            ]),
                            Some((Some(p), None)) => Task::done(DaemonMsg::ThemeLoaded(p)),
                            Some((None, Some(w))) => Task::done(DaemonMsg::WallpapersLoaded(w)),
                            _ => Task::none(),
                        },
                    )
                    .then(|t| t);
                    Task::batch([cine, run])
                }
                WallStudioMsg::ApplyWallpaper(path) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.trigger_peek();
                    self.wall_studio.snapshot.current_path = path.clone();
                    for item in &mut self.wall_studio.snapshot.items {
                        item.active = item.path == path;
                    }
                    self.wall_stage.mark_active_path(&path);
                    let cine = self.trigger_wallpaper_cine(&path);
                    let run = Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::WallpaperApply { path, output: None }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => match rpc(&Request::ThemePalette) {
                                        Ok(Response::ThemePalette(p)) => Some(p),
                                        _ => None,
                                    },
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    );
                    Task::batch([cine, run])
                }
                WallStudioMsg::SetWallpaperShader(shader) => {
                    let duration_ms = self.shell_cfg.wallpaper_duration_ms;
                    self.shell_cfg.wallpaper_shader = shader.clone();
                    self.wall_studio.sync_transition(&shader, duration_ms);
                    self.wall_stage.sync_transition(&shader, duration_ms);
                    self.wall_studio.status_override = Some(format!(
                        "Shader GPU 144Hz: {} ({duration_ms}ms)",
                        shader_cinema_label(&shader)
                    ));
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::WallpaperSetTransition {
                                    shader,
                                    duration_ms,
                                });
                            })
                            .await
                            .ok();
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                WallStudioMsg::CycleWallpaperSpeed => {
                    let next_ms = next_speed_ms(self.shell_cfg.wallpaper_duration_ms);
                    let shader = self.shell_cfg.wallpaper_shader.clone();
                    self.shell_cfg.wallpaper_duration_ms = next_ms;
                    self.wall_studio.sync_transition(&shader, next_ms);
                    self.wall_stage.sync_transition(&shader, next_ms);
                    self.wall_studio.status_override = Some(format!(
                        "Durasi transisi GPU diubah ke {next_ms}ms ({})",
                        shader_cinema_label(&shader)
                    ));
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::WallpaperSetTransition {
                                    shader,
                                    duration_ms: next_ms,
                                });
                            })
                            .await
                            .ok();
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                WallStudioMsg::OpenStageCarousel => self.toggle_wall_stage(),
                WallStudioMsg::SetScheme(scheme) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.snapshot.scheme = scheme.clone();
                    let contrast = self.wall_studio.snapshot.contrast;
                    let rgb_sync = self.wall_studio.snapshot.rgb_sync_wallpaper;
                    self.shell_cfg.matugen_scheme = scheme.clone();
                    self.settings_studio.config.matugen_scheme = scheme.clone();
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetStyle {
                                    scheme,
                                    contrast,
                                    rgb_sync_wallpaper: rgb_sync,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::SetContrast(contrast) => {
                    self.wall_studio.busy = true;
                    self.wall_studio.snapshot.contrast = contrast;
                    let scheme = self.wall_studio.snapshot.scheme.clone();
                    let rgb_sync = self.wall_studio.snapshot.rgb_sync_wallpaper;
                    self.shell_cfg.matugen_contrast = contrast;
                    self.settings_studio.config.matugen_contrast = contrast;
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetStyle {
                                    scheme,
                                    contrast,
                                    rgb_sync_wallpaper: rgb_sync,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                WallStudioMsg::ToggleRgbSync => {
                    let next = !self.wall_studio.snapshot.rgb_sync_wallpaper;
                    self.wall_studio.snapshot.rgb_sync_wallpaper = next;
                    self.shell_cfg.rgb_sync_wallpaper = next;
                    self.settings_studio.config.rgb_sync_wallpaper = next;
                    let scheme = self.wall_studio.snapshot.scheme.clone();
                    let contrast = self.wall_studio.snapshot.contrast;
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetStyle {
                                    scheme,
                                    contrast,
                                    rgb_sync_wallpaper: next,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
            },
            DaemonMsg::WallStage(msg) => match msg {
                WallStageMsg::Noop => Task::none(),
                WallStageMsg::Close => {
                    self.wall_stage.start_close();
                    Task::none()
                }
                WallStageMsg::Step(delta) => {
                    self.wall_stage.step_selection(delta);
                    Task::none()
                }
                WallStageMsg::FocusAndApply(idx) => {
                    if let Some(ent) = self.wall_stage.snapshot.items.get(idx) {
                        let path = ent.path.clone();
                        let target_out = self.wall_stage.target_output.clone();
                        self.wall_stage.selected = idx;
                        self.wall_stage.busy = true;
                        self.wall_stage.mark_active_path(&path);
                        self.wall_stage.trigger_peek();
                        if target_out.is_none() {
                            self.wall_studio.snapshot.current_path = path.clone();
                            for it in &mut self.wall_studio.snapshot.items {
                                it.active = it.path == path;
                            }
                        }
                        let cine = self.trigger_wallpaper_cine(&path);
                        let run = Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let pal = match rpc(&Request::WallpaperApply {
                                        path,
                                        output: target_out,
                                    }) {
                                        Ok(Response::ThemePalette(p)) => Some(p),
                                        _ => match rpc(&Request::ThemePalette) {
                                            Ok(Response::ThemePalette(p)) => Some(p),
                                            _ => None,
                                        },
                                    };
                                    let walls = match rpc(&Request::WallpaperList) {
                                        Ok(Response::Wallpapers(w)) => Some(w),
                                        _ => None,
                                    };
                                    (pal, walls)
                                })
                                .await
                                .ok()
                            },
                            |opt| match opt {
                                Some((Some(p), Some(w))) => Task::batch([
                                    Task::done(DaemonMsg::ThemeLoaded(p)),
                                    Task::done(DaemonMsg::WallpapersLoaded(w)),
                                ]),
                                Some((Some(p), None)) => Task::done(DaemonMsg::ThemeLoaded(p)),
                                Some((None, Some(w))) => Task::done(DaemonMsg::WallpapersLoaded(w)),
                                _ => Task::none(),
                            },
                        )
                        .then(|t| t);
                        Task::batch([cine, run])
                    } else {
                        Task::none()
                    }
                }
                WallStageMsg::ApplySelected => {
                    let idx = self.wall_stage.selected;
                    self.update(DaemonMsg::WallStage(WallStageMsg::FocusAndApply(idx)))
                }
                WallStageMsg::Random => {
                    self.wall_stage.busy = true;
                    self.wall_stage.trigger_peek();
                    let target_out = self.wall_stage.target_output.clone();
                    let cine = self.trigger_wallpaper_cine("Random");
                    let run = Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let pal = match rpc(&Request::WallpaperRandom {
                                    output: target_out,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                };
                                let walls = match rpc(&Request::WallpaperList) {
                                    Ok(Response::Wallpapers(w)) => Some(w),
                                    _ => None,
                                };
                                (pal, walls)
                            })
                            .await
                            .ok()
                        },
                        |opt| match opt {
                            Some((Some(p), Some(w))) => Task::batch([
                                Task::done(DaemonMsg::ThemeLoaded(p)),
                                Task::done(DaemonMsg::WallpapersLoaded(w)),
                            ]),
                            Some((Some(p), None)) => Task::done(DaemonMsg::ThemeLoaded(p)),
                            Some((None, Some(w))) => Task::done(DaemonMsg::WallpapersLoaded(w)),
                            _ => Task::none(),
                        },
                    )
                    .then(|t| t);
                    Task::batch([cine, run])
                }
                WallStageMsg::SetTargetOutput(target) => {
                    self.wall_stage.target_output = target;
                    sfx_task("tick")
                }
                WallStageMsg::SetShader(shader) => {
                    let duration_ms = self.shell_cfg.wallpaper_duration_ms;
                    self.shell_cfg.wallpaper_shader = shader.clone();
                    self.wall_stage.sync_transition(&shader, duration_ms);
                    self.wall_studio.sync_transition(&shader, duration_ms);
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::WallpaperSetTransition {
                                    shader,
                                    duration_ms,
                                });
                            })
                            .await
                            .ok();
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                WallStageMsg::CycleShader => {
                    let next = next_shader_id(&self.shell_cfg.wallpaper_shader).to_string();
                    self.update(DaemonMsg::WallStage(WallStageMsg::SetShader(next)))
                }
                WallStageMsg::CycleSpeed => {
                    let next_ms = next_speed_ms(self.shell_cfg.wallpaper_duration_ms);
                    let shader = self.shell_cfg.wallpaper_shader.clone();
                    self.shell_cfg.wallpaper_duration_ms = next_ms;
                    self.wall_stage.sync_transition(&shader, next_ms);
                    self.wall_studio.sync_transition(&shader, next_ms);
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::WallpaperSetTransition {
                                    shader,
                                    duration_ms: next_ms,
                                });
                            })
                            .await
                            .ok();
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                WallStageMsg::OpenStudio => self.toggle_wallpapers(),
            },
            DaemonMsg::DisplayStateLoaded(res, ok_msg) => {
                match res {
                    Ok(snap) => {
                        self.settings_studio.set_outputs(snap.outputs.clone());
                        self.display_studio.set_snapshot(snap, ok_msg);
                    }
                    Err(e) => {
                        self.display_studio.busy = false;
                        self.display_studio.status = Some(format!("Display error: {e}"));
                    }
                }
                Task::none()
            }
            DaemonMsg::DisplayColorUpdated(res, ok_msg) => {
                match res {
                    Ok(snap) => {
                        self.display_studio.sync_color_from_snapshot(snap, ok_msg);
                    }
                    Err(e) => {
                        self.display_studio.status = Some(format!("Brightness error: {e}"));
                    }
                }
                Task::none()
            }
            DaemonMsg::DisplayStudio(msg) => match msg {
                DisplayMsg::Noop => Task::none(),
                DisplayMsg::Close => {
                    self.display_studio.start_close();
                    Task::none()
                }
                DisplayMsg::Refresh => {
                    self.display_studio.busy = true;
                    self.display_studio.status = Some("Memindai monitor terhubung…".into());
                    Self::fetch_display_state_task(Some("Daftar monitor diperbarui".into()))
                }
                DisplayMsg::SelectMonitor(idx) => {
                    if idx < self.display_studio.drafts.len() {
                        self.display_studio.selected = idx;
                    }
                    Task::none()
                }
                DisplayMsg::DragMove { idx, x, y, guides } => {
                    self.display_studio.update_drag(idx, x, y, guides);
                    Task::none()
                }
                DisplayMsg::DragEnd => {
                    self.display_studio.end_drag();
                    Task::none()
                }
                DisplayMsg::ApplyPreset(preset) => {
                    self.display_studio.apply_quick_preset(preset);
                    Task::none()
                }
                DisplayMsg::ToggleEnabled => {
                    let can_off = self.display_studio.enabled_count() > 1;
                    let idx = self.display_studio.selected;
                    if let Some(d) = self.display_studio.drafts.get_mut(idx) {
                        if d.enabled && !can_off {
                            self.display_studio.status =
                                Some("At least one display must stay active!".into());
                        } else {
                            d.enabled = !d.enabled;
                            self.display_studio.dirty = true;
                        }
                    }
                    Task::none()
                }
                DisplayMsg::SetPrimary(name) => {
                    self.display_studio.busy = true;
                    let label = format!("Primary display set to {name} (desktop & SDDM)");
                    rpc_task(
                        Request::DisplaySetPrimary { name },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to set primary display".into()),
                        },
                        move |res| DaemonMsg::DisplayStateLoaded(res, Some(label)),
                    )
                }
                DisplayMsg::SetResolution(w, h) => {
                    let idx = self.display_studio.selected;
                    if let Some(d) = self.display_studio.drafts.get_mut(idx) {
                        d.width = w;
                        d.height = h;
                        let best_hz = d
                            .modes
                            .iter()
                            .filter(|m| m.width == w && m.height == h)
                            .map(|m| m.refresh_mhz)
                            .max()
                            .unwrap_or(60_000);
                        d.refresh_mhz = best_hz;
                        self.display_studio.dirty = true;
                    }
                    Task::none()
                }
                DisplayMsg::SetRefresh(mhz) => {
                    let idx = self.display_studio.selected;
                    if let Some(d) = self.display_studio.drafts.get_mut(idx) {
                        d.refresh_mhz = mhz;
                        self.display_studio.dirty = true;
                    }
                    Task::none()
                }
                DisplayMsg::SetScale(sc) => {
                    let idx = self.display_studio.selected;
                    if let Some(d) = self.display_studio.drafts.get_mut(idx) {
                        d.scale = sc.clamp(0.5, 4.0);
                        self.display_studio.dirty = true;
                    }
                    Task::none()
                }
                DisplayMsg::SetTransform(tr) => {
                    let idx = self.display_studio.selected;
                    if let Some(d) = self.display_studio.drafts.get_mut(idx) {
                        d.transform = tr;
                        self.display_studio.dirty = true;
                    }
                    Task::none()
                }
                DisplayMsg::SetVrr(vrr) => {
                    let idx = self.display_studio.selected;
                    if let Some(d) = self.display_studio.drafts.get_mut(idx) {
                        d.vrr = vrr;
                        self.display_studio.dirty = true;
                    }
                    Task::none()
                }
                DisplayMsg::SetBrightness(pct) => {
                    let idx = self.display_studio.selected;
                    let Some(d) = self.display_studio.drafts.get_mut(idx) else {
                        return Task::none();
                    };
                    let min_b = if d.is_laptop_panel() { 5 } else { 15 };
                    let clamped = pct.clamp(min_b, 100);
                    d.brightness = clamped;
                    let name = d.name.clone();
                    let label = format!("{name} Brightness → {clamped}%");
                    rpc_task(
                        Request::DisplaySetColor {
                            name,
                            brightness: Some(clamped),
                            delta_brightness: None,
                            temp_k: None,
                        },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to set display brightness".into()),
                        },
                        move |res| DaemonMsg::DisplayColorUpdated(res, Some(label)),
                    )
                }
                DisplayMsg::StepBrightness(delta) => {
                    let idx = self.display_studio.selected;
                    let Some(d) = self.display_studio.drafts.get_mut(idx) else {
                        return Task::none();
                    };
                    let min_b: i16 = if d.is_laptop_panel() { 5 } else { 15 };
                    let next = (i16::from(d.brightness) + delta).clamp(min_b, 100) as u8;
                    d.brightness = next;
                    let name = d.name.clone();
                    let label = format!("{name} Brightness → {next}%");
                    rpc_task(
                        Request::DisplaySetColor {
                            name,
                            brightness: Some(next),
                            delta_brightness: None,
                            temp_k: None,
                        },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to adjust display brightness".into()),
                        },
                        move |res| DaemonMsg::DisplayColorUpdated(res, Some(label)),
                    )
                }
                DisplayMsg::SetTempK(temp_k) => {
                    let idx = self.display_studio.selected;
                    let Some(d) = self.display_studio.drafts.get_mut(idx) else {
                        return Task::none();
                    };
                    let clamped = temp_k.clamp(2700, 6500);
                    d.temp_k = clamped;
                    let name = d.name.clone();
                    let label = if clamped >= 6500 {
                        format!("{name} Warmth → Normal (6500K)")
                    } else {
                        format!("{name} Warmth → {clamped}K")
                    };
                    rpc_task(
                        Request::DisplaySetColor {
                            name,
                            brightness: None,
                            delta_brightness: None,
                            temp_k: Some(clamped),
                        },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to set display warmth".into()),
                        },
                        move |res| DaemonMsg::DisplayColorUpdated(res, Some(label)),
                    )
                }
                DisplayMsg::ResetDraft => {
                    self.display_studio.reset_draft();
                    Task::none()
                }
                DisplayMsg::ApplyBatch { persist } => {
                    let specs = self.display_studio.draft_specs();
                    self.display_studio.arm_safety_revert(persist);
                    self.display_studio.busy = true;
                    self.display_studio.status =
                        Some("Applying display layout (15s safety check)…".into());
                    rpc_task(
                        Request::DisplayApplyBatch {
                            outputs: specs,
                            persist: false,
                            save_profile_name: None,
                        },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to apply display layout".into()),
                        },
                        |res| DaemonMsg::DisplayStateLoaded(res, None),
                    )
                }
                DisplayMsg::ConfirmKeep => {
                    let should_persist = self.display_studio.confirm_keep().unwrap_or(true);
                    if !should_persist {
                        self.display_studio.status = Some("Display layout kept live".into());
                        return Task::none();
                    }
                    let specs = self.display_studio.draft_specs();
                    self.display_studio.busy = true;
                    rpc_task(
                        Request::DisplayApplyBatch {
                            outputs: specs,
                            persist: true,
                            save_profile_name: Some(String::new()),
                        },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to save display profile".into()),
                        },
                        |res| {
                            DaemonMsg::DisplayStateLoaded(
                                res,
                                Some("Saved to display.kdl & auto-hotplug profile".into()),
                            )
                        },
                    )
                }
                DisplayMsg::RevertSafety => {
                    let Some(prev_specs) = self.display_studio.take_safety_revert() else {
                        return Task::none();
                    };
                    self.display_studio.busy = true;
                    rpc_task(
                        Request::DisplayApplyBatch {
                            outputs: prev_specs,
                            persist: false,
                            save_profile_name: None,
                        },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to revert display layout".into()),
                        },
                        |res| {
                            DaemonMsg::DisplayStateLoaded(
                                res,
                                Some("Reverted to previous display layout".into()),
                            )
                        },
                    )
                }
                DisplayMsg::ApplySavedProfile(id) => {
                    if self.display_studio.apply_profile_to_draft(&id) {
                        return self.update(DaemonMsg::DisplayStudio(DisplayMsg::ApplyBatch {
                            persist: true,
                        }));
                    }
                    Task::none()
                }
                DisplayMsg::DeleteSavedProfile(id) => {
                    self.display_studio.busy = true;
                    rpc_task(
                        Request::DisplayDeleteProfile { id },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to delete profile".into()),
                        },
                        |res| DaemonMsg::DisplayStateLoaded(res, Some("Display profile deleted".into())),
                    )
                }
                DisplayMsg::ToggleAutoHotplug => {
                    let next = !self.display_studio.auto_hotplug;
                    let open_new = self.display_studio.auto_open_on_new;
                    self.display_studio.auto_hotplug = next;
                    rpc_task(
                        Request::DisplaySetHotplug {
                            auto_hotplug: next,
                            auto_open_on_new: open_new,
                        },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to update hotplug setting".into()),
                        },
                        move |res| {
                            DaemonMsg::DisplayStateLoaded(
                                res,
                                Some(if next {
                                    "Auto-apply display profile on hotplug ON".into()
                                } else {
                                    "Auto-apply display profile on hotplug OFF".into()
                                }),
                            )
                        },
                    )
                }
                DisplayMsg::ToggleAutoOpenNew => {
                    let auto_hp = self.display_studio.auto_hotplug;
                    let next = !self.display_studio.auto_open_on_new;
                    self.display_studio.auto_open_on_new = next;
                    rpc_task(
                        Request::DisplaySetHotplug {
                            auto_hotplug: auto_hp,
                            auto_open_on_new: next,
                        },
                        |r| match r {
                            Response::DisplayState(s) => Ok(s),
                            Response::Error { message } => Err(message),
                            _ => Err("Failed to update auto-popup setting".into()),
                        },
                        move |res| {
                            DaemonMsg::DisplayStateLoaded(
                                res,
                                Some(if next {
                                    "Display Studio will pop up for new monitors".into()
                                } else {
                                    "Auto-popup for new monitors OFF".into()
                                }),
                            )
                        },
                    )
                }
            },
            DaemonMsg::SettingsCmdDone(msg) => {
                self.settings_studio.set_status(msg);
                Task::none()
            }
            DaemonMsg::BootSyncFinished(res) => {
                self.settings_studio.boot_sync_busy = false;
                match res {
                    Ok(tag) => {
                        self.settings_studio.boot_synced_tag = tag;
                        self.settings_studio
                            .set_status("Tema Plymouth & Limine berhasil disync ke initramfs!");
                    }
                    Err(e) => {
                        self.settings_studio
                            .set_status(format!("Sync boot dibatalkan / gagal: {e}"));
                    }
                }
                Task::none()
            }
            DaemonMsg::Settings(msg) => match msg {
                SettingsMsg::Noop => Task::none(),
                SettingsMsg::Close => {
                    self.settings_studio.start_close();
                    Task::none()
                }
                SettingsMsg::SetTab(tab) => {
                    self.settings_studio.tab = tab;
                    if tab == SettingsTab::Modes {
                        return Self::fetch_smart_modes_task();
                    }
                    if tab == SettingsTab::Display {
                        return Self::fetch_outputs_task();
                    }
                    Task::none()
                }
                SettingsMsg::SetSearch(q) => {
                    self.settings_studio.search = q;
                    Task::none()
                }
                SettingsMsg::SetDepth(depth) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.depth_effect = depth;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Mode kedalaman UI disimpan (efek penuh saat buka panel)");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetOsdMs(ms) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.osd_timeout_ms = ms;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Durasi OSD diubah ke {:.1}s", ms as f32 / 1000.0));
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleAutoBar => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_show_bar = !cfg.auto_show_bar;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Auto-show Top Bar diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleBarAutoHide => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bar_auto_hide = !cfg.bar_auto_hide;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.bar_auto_hide {
                        "Auto-Hide Top Bar aktif"
                    } else {
                        "Auto-Hide hanya saat fullscreen game/video"
                    });
                    Task::batch([Self::save_config_task(cfg), self.sync_bar_mode()])
                }
                SettingsMsg::ToggleAutoDock => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_show_dock = !cfg.auto_show_dock;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Auto-show Dock diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetDockPosition(pos) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.dock_position = pos.clone();
                    self.apply_shell_config(cfg.clone());
                    let label = match pos.as_str() {
                        "right" => "Samping Kanan",
                        "bottom" => "Bawah",
                        _ => "Samping Kiri",
                    };
                    self.settings_studio
                        .set_status(format!("Posisi Dock dipindah ke {label}"));
                    let mut tasks = vec![Self::save_config_task(cfg)];
                    if self.dock_vis {
                        self.dock.start_reveal();
                        tasks.push(self.reposition_dock_surface());
                    }
                    Task::batch(tasks)
                }
                SettingsMsg::SetBarStyle(style) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bar_style = style.clone();
                    self.apply_shell_config(cfg.clone());
                    let label = match style.as_str() {
                        "capsule" => "Capsule",
                        "straight" => "Straight",
                        "transparent" => "Glass",
                        _ => "Float",
                    };
                    self.settings_studio
                        .set_status(format!("Gaya Top Bar diubah ke {label}"));
                    let mut tasks = vec![Self::save_config_task(cfg)];
                    if self.bar_vis {
                        let top = self.bar_active_top();
                        self.bar_margin_top = top;
                        tasks.push(Task::done(DaemonMsg::MarginChange {
                            id: self.bar_id,
                            margin: (top, 0, 0, 0),
                        }));
                    }
                    Task::batch(tasks)
                }
                SettingsMsg::SetThemeMode(mode) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.theme_mode = mode.clone();
                    self.apply_shell_config(cfg);
                    let lbl = match mode.as_str() {
                        "darker" => "Darker (AMOLED)",
                        "light" => "Light (SekaiPop)",
                        _ => "Dark (Enamel)",
                    };
                    self.settings_studio
                        .set_status(format!("Mode tema diubah ke {lbl}"));
                    let preset = self.shell_cfg.theme_preset.clone();
                    let custom_colors = if preset == "custom" {
                        Some(self.shell_cfg.custom_palette.clone())
                    } else {
                        None
                    };
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                match rpc(&Request::ThemeSetPreset {
                                    preset,
                                    mode,
                                    custom_colors,
                                }) {
                                    Ok(Response::ThemePalette(p)) => Some(p),
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        |opt| match opt {
                            Some(p) => DaemonMsg::ThemeLoaded(p),
                            None => DaemonMsg::Noop,
                        },
                    )
                }
                SettingsMsg::SetTransitionStyle(style) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.transition_style = style.clone();
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Animasi transisi diubah ke {style}"));
                    Task::batch([Self::save_config_task(cfg), self.trigger_transition(Some(&style))])
                }
                SettingsMsg::PreviewTransition => self.trigger_transition(None),
                SettingsMsg::SetWindowShader(shader) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.window_shader = shader.clone();
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Window shader diubah ke {shader} (Niri hot-reload)"));
                    let play = sfx_task("tick");
                    Task::batch([Self::save_config_task(cfg), play])
                }
                SettingsMsg::SyncBootTheme => {
                    if self.settings_studio.boot_sync_busy {
                        return Task::none();
                    }
                    let expected_tag = format!(
                        "{}:{}",
                        self.shell_cfg.theme_preset, self.shell_cfg.theme_mode
                    );
                    self.settings_studio.boot_sync_busy = true;
                    self.settings_studio
                        .set_status("Meminta polkit untuk sync Plymouth & Limine…");
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let ok = Command::new("wibu-ctl")
                                    .args(["theme", "sync-boot"])
                                    .status()
                                    .map(|s| s.success())
                                    .unwrap_or(false);
                                if ok {
                                    Ok(expected_tag)
                                } else {
                                    Err("exit non-zero".into())
                                }
                            })
                            .await
                            .unwrap_or_else(|e| Err(e.to_string()))
                        },
                        DaemonMsg::BootSyncFinished,
                    )
                }
                SettingsMsg::ToggleUiSfx => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.ui_sfx_enabled = !cfg.ui_sfx_enabled;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.ui_sfx_enabled {
                        "Tactile Enamel SFX AKTIF"
                    } else {
                        "Tactile Enamel SFX dimatikan"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::TestUiSfx => sfx_task("select"),
                SettingsMsg::ToggleIdleDim => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.idle_dim_enabled = !cfg.idle_dim_enabled;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.idle_dim_enabled {
                        "Smart Idle Auto-Dim (3 menit) AKTIF"
                    } else {
                        "Smart Idle Auto-Dim dimatikan"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleAutoNightLight => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_night_light = !cfg.auto_night_light;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.auto_night_light {
                        "Auto Night Light (19:00–06:00 → 4000K) AKTIF"
                    } else {
                        "Auto Night Light dimatikan"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleReducedMotion => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.reduced_motion = !cfg.reduced_motion;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.reduced_motion {
                        "Reduced Motion enabled (instant snaps)"
                    } else {
                        "Reduced Motion disabled (144Hz springs)"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetLockStyle(style) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.lock_style = style.clone();
                    self.apply_shell_config(cfg.clone());
                    let lbl = if style == "poster" {
                        "Calendar Poster"
                    } else {
                        "Gacha Classic"
                    };
                    self.settings_studio
                        .set_status(format!("Gaya wibu-lock diubah ke {lbl}"));
                    Self::save_config_task(cfg)
                }
                SettingsMsg::OpenEqPad => {
                    self.settings_studio.start_close();
                    self.toggle_eq_pad()
                }
                SettingsMsg::OpenSysMonitor => {
                    self.settings_studio.start_close();
                    self.toggle_sysmon()
                }
                SettingsMsg::OpenColorPicker => {
                    self.settings_studio.start_close();
                    self.open_picker()
                }
                SettingsMsg::OpenWelcomeTour => {
                    self.settings_studio.start_close();
                    self.toggle_welcome()
                }
                SettingsMsg::ToggleBarKbLayout => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bar_show_kb_layout = !cfg.bar_show_kb_layout;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.bar_show_kb_layout {
                        "Indikator Keyboard Layout selalu tampil di Top Bar"
                    } else {
                        "Indikator Keyboard Layout otomatis tampil saat >1 layout"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::OpenDisplayStudio => self.toggle_display(),
                SettingsMsg::RefreshOutputs => {
                    self.settings_studio.set_status("Reloading connected displays…");
                    Self::fetch_outputs_task()
                }
                SettingsMsg::SelfUpdateWibu => {
                    self.settings_studio.start_close();
                    self.handle_view_action(ViewAction::UpdatesSelfUpdate)
                }
                SettingsMsg::ToggleBarUpdates => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bar_show_updates = !cfg.bar_show_updates;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Badge Arch/AUR Updates diperbarui");
                    Task::batch([Self::save_config_task(cfg), Self::fetch_wave_a_task()])
                }
                SettingsMsg::ToggleUpdatesAur => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.updates_check_aur = !cfg.updates_check_aur;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Pengecekan AUR diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleClock24h => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.clock_24h = !cfg.clock_24h;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.clock_24h {
                        "Format jam 24-jam aktif"
                    } else {
                        "Format jam 12-jam (AM/PM) aktif"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleClockSec => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.clock_seconds = !cfg.clock_seconds;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.clock_seconds {
                        "Detik pada jam Top Bar ditampilkan"
                    } else {
                        "Detik pada jam Top Bar disembunyikan"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleClipAutoPaste => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.clip_auto_paste = !cfg.clip_auto_paste;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Default Auto-Paste Clipboard disimpan");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleAutoCinema => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_cinema = !cfg.auto_cinema;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Auto Cinema Mode diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleAutoGame => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.auto_game = !cfg.auto_game;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status("Auto Game Mode updated");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::TogglePowerLock => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.power_lock = !cfg.power_lock;
                    let on = cfg.power_lock;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if on {
                        "Manual Power Lock ON — profiles stay strictly yours"
                    } else {
                        "Manual Power Lock OFF — Scenes may switch power/fan"
                    });
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleGameHudAuto => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.game_hud_on_game = !cfg.game_hud_on_game;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Auto Game Telemetry HUD diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetHudPreset(preset) => {
                    if let Some((px, py)) = hud_preset_pos(&preset) {
                        let mut cfg = self.shell_cfg.clone();
                        cfg.hud_x = px;
                        cfg.hud_y = py;
                        self.apply_shell_config(cfg.clone());
                        self.settings_studio
                            .set_status(format!("Posisi Game HUD diubah ke {}", preset.to_ascii_uppercase()));
                        return Task::batch([Self::save_config_task(cfg), self.reposition_hud_surface()]);
                    }
                    Task::none()
                }
                SettingsMsg::EnterHudMoveMode => {
                    self.settings_studio.start_close();
                    self.set_hud_edit_mode(true)
                }
                SettingsMsg::ManualCinemaToggle => {
                    let next = !self.modes.cinema_active;
                    self.settings_studio.set_status(if next {
                        "Cinema Mode diaktifkan manual"
                    } else {
                        "Cinema Mode dimatikan"
                    });
                    Self::set_smart_mode_task(Some(next), None, None)
                }
                SettingsMsg::ManualGameToggle => {
                    let next = !self.modes.game_active;
                    self.settings_studio.set_status(if next {
                        "Game Mode diaktifkan manual"
                    } else {
                        "Game Mode dimatikan"
                    });
                    Self::set_smart_mode_task(None, Some(next), None)
                }
                SettingsMsg::ManualHudToggle => {
                    let next = !self.modes.hud_visible;
                    self.settings_studio.set_status(if next {
                        "Click-Through HUD ditampilkan"
                    } else {
                        "Click-Through HUD disembunyikan"
                    });
                    Self::set_smart_mode_task(None, None, Some(next))
                }
                SettingsMsg::ToggleDesktopWidgets => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.desktop_widgets_enabled = !cfg.desktop_widgets_enabled;
                    if !cfg.desktop_widgets_enabled {
                        self.desktop_widgets.edit_mode = false;
                    }
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.desktop_widgets_enabled {
                        "Desktop Scrapbook Widgets diaktifkan"
                    } else {
                        "Desktop Scrapbook Widgets dimatikan"
                    });
                    Task::batch([Self::save_config_task(cfg), self.sync_desktop_widgets_surface()])
                }
                SettingsMsg::ToggleDesktopAutoSuspend => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.desktop_auto_suspend = !cfg.desktop_auto_suspend;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio.set_status(if cfg.desktop_auto_suspend {
                        "Desktop Focus Auto-Suspend ON (0% CPU saat buka app)"
                    } else {
                        "Desktop Widgets Always On di wallpaper"
                    });
                    Task::batch([Self::save_config_task(cfg), self.sync_desktop_widgets_surface()])
                }
                SettingsMsg::OpenDesktopEdit => {
                    self.settings_studio.start_close();
                    self.desktop_widgets.edit_mode = true;
                    self.sync_desktop_widgets_surface()
                }
                SettingsMsg::ToggleRgbSync => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.rgb_sync_wallpaper = !cfg.rgb_sync_wallpaper;
                    self.apply_shell_config(cfg.clone());
                    self.wall_studio.snapshot.rgb_sync_wallpaper = cfg.rgb_sync_wallpaper;
                    self.settings_studio
                        .set_status("Wallpaper-Synced RGB Keyboard diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetBatLowPct(pct) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.battery_low_pct = pct;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Peringatan baterai lemah: {pct}%"));
                    Self::save_config_task(cfg)
                }
                SettingsMsg::SetThermalWarnC(c_deg) => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.thermal_warn_c = c_deg;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status(format!("Batas peringatan suhu CPU: {c_deg}°C"));
                    Self::save_config_task(cfg)
                }
                SettingsMsg::ToggleBtToast => {
                    let mut cfg = self.shell_cfg.clone();
                    cfg.bt_connect_toast = !cfg.bt_connect_toast;
                    self.apply_shell_config(cfg.clone());
                    self.settings_studio
                        .set_status("Toast koneksi Bluetooth diperbarui");
                    Self::save_config_task(cfg)
                }
                SettingsMsg::OpenWallpaperStudio => self.toggle_wallpapers(),
                SettingsMsg::CaptureDotfiles => {
                    self.settings_studio.set_status("Menjalankan wibu-setup capture...");
                    Task::perform(
                        async {
                            tokio::task::spawn_blocking(|| {
                                let ok = Command::new("wibu-setup")
                                    .arg("capture")
                                    .status()
                                    .map(|s| s.success())
                                    .unwrap_or(false);
                                if ok {
                                    "Dotfiles berhasil di-capture ke repo!".into()
                                } else {
                                    "Gagal menjalankan wibu-setup capture".into()
                                }
                            })
                            .await
                            .unwrap_or_else(|_| "Gagal menjalankan wibu-setup capture".into())
                        },
                        DaemonMsg::SettingsCmdDone,
                    )
                }
                SettingsMsg::ReloadNiri => {
                    let _ = Command::new("niri")
                        .args(["msg", "action", "load-config-file"])
                        .spawn();
                    self.settings_studio.set_status("Konfigurasi Niri dimuat ulang!");
                    Task::none()
                }
                SettingsMsg::RestartAudio => {
                    let _ = Command::new("systemctl")
                        .args(["--user", "restart", "pipewire", "wireplumber"])
                        .spawn();
                    self.settings_studio
                        .set_status("Restarting PipeWire & WirePlumber…");
                    Task::none()
                }
                SettingsMsg::ExportLookPack => {
                    let preset = self.shell_cfg.theme_preset.clone();
                    let mode = self.shell_cfg.theme_mode.clone();
                    self.settings_studio.set_status("Exporting Look Pack…");
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let home = std::env::var("HOME").unwrap_or_default();
                                let out_dir = format!("{home}/Pictures/Wibu-LookPack-{preset}-{mode}");
                                let ok = Command::new("skwd-helm")
                                    .args(["export", "--out", &out_dir, "--name", &format!("wibu-{preset}-{mode}")])
                                    .status()
                                    .map(|s| s.success())
                                    .unwrap_or(false);
                                if ok {
                                    let _ = std::fs::write(
                                        format!("{out_dir}/wibu-preset.txt"),
                                        format!("{preset}:{mode}\n"),
                                    );
                                    format!("Saved Look Pack → ~/Pictures/Wibu-LookPack-{preset}-{mode}")
                                } else {
                                    "Look Pack export failed (is skwd-wall running?)".into()
                                }
                            })
                            .await
                            .unwrap_or_else(|e| format!("Export error: {e}"))
                        },
                        DaemonMsg::SettingsCmdDone,
                    )
                }
                SettingsMsg::ImportLookPack => {
                    self.settings_studio.set_status("Importing newest Look Pack…");
                    Task::perform(
                        async {
                            tokio::task::spawn_blocking(|| {
                                let home = std::env::var("HOME").unwrap_or_default();
                                let pics = std::path::PathBuf::from(&home).join("Pictures");
                                let mut packs: Vec<_> = std::fs::read_dir(&pics)
                                    .into_iter()
                                    .flatten()
                                    .flatten()
                                    .filter(|e| {
                                        e.file_name()
                                            .to_string_lossy()
                                            .starts_with("Wibu-LookPack-")
                                            && e.path().is_dir()
                                    })
                                    .collect();
                                packs.sort_by_key(|e| {
                                    e.metadata().and_then(|m| m.modified()).ok()
                                });
                                let Some(latest) = packs.pop() else {
                                    return "No Wibu-LookPack-* folder found in ~/Pictures".into();
                                };
                                let p = latest.path();
                                let ok = Command::new("skwd-helm")
                                    .args(["import", &p.to_string_lossy(), "--merge"])
                                    .status()
                                    .map(|s| s.success())
                                    .unwrap_or(false);
                                if !ok {
                                    return "Look Pack import failed".into();
                                }
                                if let Ok(tag) = std::fs::read_to_string(p.join("wibu-preset.txt"))
                                    && let Some((pr, md)) = tag.trim().split_once(':')
                                {
                                    let _ = rpc(&Request::ThemeSetPreset {
                                        preset: pr.to_string(),
                                        mode: md.to_string(),
                                        custom_colors: None,
                                    });
                                }
                                format!("Imported {}", p.file_name().unwrap_or_default().to_string_lossy())
                            })
                            .await
                            .unwrap_or_else(|e| format!("Import error: {e}"))
                        },
                        DaemonMsg::SettingsCmdDone,
                    )
                }
            },
            DaemonMsg::ClipStudio(msg) => match msg {
                ClipStudioMsg::Noop => Task::none(),
                ClipStudioMsg::Close => {
                    self.clip_studio.start_close();
                    Task::none()
                }
                ClipStudioMsg::Refresh => Self::fetch_clipboard_studio_task(),
                ClipStudioMsg::QueryChanged(q) => {
                    self.clip_studio.query = q;
                    self.clip_studio.selected_idx = 0;
                    self.clip_studio.clamp_selection();
                    Task::none()
                }
                ClipStudioMsg::ClearQuery => {
                    self.clip_studio.query.clear();
                    self.clip_studio.selected_idx = 0;
                    focus(WidgetId::new(CLIP_SEARCH_ID))
                }
                ClipStudioMsg::SetFilter(f) => {
                    self.clip_studio.filter = f;
                    self.clip_studio.selected_idx = 0;
                    self.clip_studio.clamp_selection();
                    Task::none()
                }
                ClipStudioMsg::ToggleAutoPaste => {
                    self.clip_studio.auto_paste = !self.clip_studio.auto_paste;
                    self.clip_studio.set_hint(if self.clip_studio.auto_paste {
                        "Auto-Paste AKTIF — klik item langsung paste (Ctrl+V)"
                    } else {
                        "Copy Only — klik item hanya menyalin ke clipboard"
                    });
                    Task::none()
                }
                ClipStudioMsg::ClearUnpinnedClick => {
                    let armed = self
                        .clip_studio
                        .confirm_clear_at
                        .map(|t| t.elapsed() < Duration::from_secs(4))
                        .unwrap_or(false);
                    if armed {
                        self.clip_studio.confirm_clear_at = None;
                        self.clip_studio
                            .set_hint("Riwayat non-pin dibersihkan (Pinned aman!)");
                        Task::perform(
                            async {
                                tokio::task::spawn_blocking(|| {
                                    match rpc(&Request::ClipClearUnpinned) {
                                        Ok(Response::Clipboard(s)) => s,
                                        _ => ClipboardSnapshot::default(),
                                    }
                                })
                                .await
                                .unwrap_or_default()
                            },
                            DaemonMsg::ClipSnapshotLoaded,
                        )
                    } else {
                        self.clip_studio.confirm_clear_at = Some(Instant::now());
                        self.clip_studio
                            .set_hint("Klik WIPE? sekali lagi untuk hapus riwayat non-pin");
                        Task::none()
                    }
                }
                ClipStudioMsg::SelectIndex(idx) => {
                    self.clip_studio.selected_idx = idx;
                    Task::none()
                }
                ClipStudioMsg::ActivateItem {
                    id,
                    force_copy_only,
                } => {
                    let do_paste = self.clip_studio.auto_paste && !force_copy_only && !self.shift_held;
                    self.clip_studio.start_close();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::ClipCopy { id });
                                if do_paste {
                                    spawn_delayed_auto_paste();
                                }
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                ClipStudioMsg::PinToggle(id) => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || match rpc(&Request::ClipPinToggle { id }) {
                            Ok(Response::Clipboard(s)) => s,
                            _ => ClipboardSnapshot::default(),
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ClipSnapshotLoaded,
                ),
                ClipStudioMsg::DeleteItem(id) => Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || match rpc(&Request::ClipDelete { id }) {
                            Ok(Response::Clipboard(s)) => s,
                            _ => ClipboardSnapshot::default(),
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ClipSnapshotLoaded,
                ),
                ClipStudioMsg::SnippetPaste(snip) => {
                    let do_paste = self.clip_studio.auto_paste && !self.shift_held;
                    self.clip_studio.start_close();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                copy_text_to_clipboard(&snip);
                                if do_paste {
                                    spawn_delayed_auto_paste();
                                }
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
                ClipStudioMsg::ScratchAction(act) => {
                    let is_edit = act.is_edit();
                    self.clip_studio.scratch_content.perform(act);
                    if is_edit {
                        self.clip_studio.scratch_dirty = true;
                        let body = self.clip_studio.scratch_content.text();
                        return Task::perform(
                            async move {
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = rpc(&Request::ScratchpadSave { text: body });
                                })
                                .await;
                            },
                            |()| DaemonMsg::Noop,
                        );
                    }
                    Task::none()
                }
                ClipStudioMsg::ScratchCopyAll => {
                    let body = self.clip_studio.scratch_content.text();
                    if !body.trim().is_empty() {
                        copy_text_to_clipboard(&body);
                        self.clip_studio.set_hint("Seluruh catatan Scratchpad disalin!");
                    }
                    Task::none()
                }
                ClipStudioMsg::ScratchClear => {
                    self.clip_studio.scratch_content = iced::widget::text_editor::Content::new();
                    self.clip_studio.scratch_dirty = false;
                    self.clip_studio.set_hint("Scratchpad dibersihkan");
                    Task::perform(
                        async {
                            let _ = tokio::task::spawn_blocking(|| {
                                let _ = rpc(&Request::ScratchpadSave { text: String::new() });
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
            },
            _ => Task::none(),
        }
    }
}
