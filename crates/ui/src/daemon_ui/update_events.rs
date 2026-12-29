use super::*;

impl WibuUiDaemon {
    pub(super) fn handle_iced_event(&mut self, ev: iced::Event) -> Task<DaemonMsg> {
                if let iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) = &ev {
                    self.shift_held = m.shift();
                }
                if self.hud_vis && self.hud_edit.edit_mode {
                    match &ev {
                        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position })
                            if self.hud_edit.dragging =>
                        {
                            self.hud_edit.move_drag(*position);
                            return Task::none();
                        }
                        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                            iced::mouse::Button::Left,
                        )) if self.hud_edit.dragging => {
                            self.hud_edit.end_drag();
                            return Task::none();
                        }
                        _ => {}
                    }
                }
                if self.desktop_vis && self.desktop_widgets.edit_mode {
                    match &ev {
                        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position })
                            if self.desktop_widgets.is_dragging() =>
                        {
                            self.desktop_widgets.on_cursor_moved(*position);
                            return Task::none();
                        }
                        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                            iced::mouse::Button::Left,
                        )) if self.desktop_widgets.is_dragging() => {
                            self.desktop_widgets.on_pointer_released();
                            return Task::none();
                        }
                        _ => {}
                    }
                }
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) = ev
                {
                    if self.hud_vis && self.hud_edit.edit_mode {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                            | keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                return self.set_hud_edit_mode(false);
                            }
                            keyboard::Key::Character("r") | keyboard::Key::Character("R") => {
                                self.hud_edit.reset();
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.desktop_vis && self.desktop_widgets.edit_mode {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.desktop_widgets.handle_msg(DesktopMsg::ExitEditMode);
                                return self.sync_desktop_widgets_surface();
                            }
                            keyboard::Key::Character("z") | keyboard::Key::Character("Z")
                                if modifiers.control() =>
                            {
                                self.desktop_widgets.handle_msg(DesktopMsg::Undo);
                                return Task::none();
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.keybinds_vis {
                        if matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                        ) {
                            self.keybinds_studio.start_close();
                        }
                        return Task::none();
                    }
                    if self.emoji_vis {
                        if matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                        ) {
                            self.emoji_picker.start_close();
                        }
                        return Task::none();
                    }
                    if self.picker_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                return self.update(DaemonMsg::Picker(PickerMsg::Cancel));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                return self.update(DaemonMsg::Picker(PickerMsg::CycleFormat));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                return self.update(DaemonMsg::Picker(PickerMsg::Pick));
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.stash_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.stash.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                                self.stash.step_sel(1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                                self.stash.step_sel(-1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                let slot = (self.stash.selected as u8) + 1;
                                return self.update(DaemonMsg::Stash(StashMsg::ToggleSlot(slot)));
                            }
                            keyboard::Key::Character(ch) => {
                                if let Some(d) = ch.chars().next().and_then(|c| c.to_digit(10))
                                    && (1..=3).contains(&d)
                                {
                                    return self
                                        .update(DaemonMsg::Stash(StashMsg::ToggleSlot(d as u8)));
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.display_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                if self.display_studio.has_safety_pending() {
                                    return self.update(DaemonMsg::DisplayStudio(
                                        DisplayMsg::RevertSafety,
                                    ));
                                }
                                self.display_studio.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                if self.display_studio.has_safety_pending() {
                                    return self.update(DaemonMsg::DisplayStudio(
                                        DisplayMsg::ConfirmKeep,
                                    ));
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                let n = self.display_studio.drafts.len();
                                if n > 1 {
                                    self.display_studio.selected =
                                        (self.display_studio.selected + 1) % n;
                                }
                            }
                            keyboard::Key::Character(ch) => {
                                if let Some(d) = ch.chars().next().and_then(|c| c.to_digit(10))
                                    && d >= 1
                                    && (d as usize) <= self.display_studio.drafts.len()
                                {
                                    self.display_studio.selected = (d - 1) as usize;
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.wall_stage_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.wall_stage.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                self.wall_stage.step_selection(1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                self.wall_stage.step_selection(-1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter)
                            | keyboard::Key::Named(keyboard::key::Named::Space) => {
                                return self.update(DaemonMsg::WallStage(
                                    WallStageMsg::ApplySelected,
                                ));
                            }
                            keyboard::Key::Character(ch) => {
                                if let Some(c0) = ch.chars().next() {
                                    match c0 {
                                        'l' | 'L' => self.wall_stage.step_selection(1),
                                        'h' | 'H' => self.wall_stage.step_selection(-1),
                                        's' | 'S' => {
                                            return self.update(DaemonMsg::WallStage(
                                                WallStageMsg::CycleShader,
                                            ));
                                        }
                                        'd' | 'D' => {
                                            return self.update(DaemonMsg::WallStage(
                                                WallStageMsg::CycleSpeed,
                                            ));
                                        }
                                        'r' | 'R' => {
                                            return self.update(DaemonMsg::WallStage(
                                                WallStageMsg::Random,
                                            ));
                                        }
                                        'w' | 'W' => {
                                            return self.update(DaemonMsg::WallStage(
                                                WallStageMsg::OpenStudio,
                                            ));
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.wheel_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.wheel.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                self.wheel.toggle_mode(&self.palette.theme_preset);
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter)
                            | keyboard::Key::Named(keyboard::key::Named::Space) => {
                                match self.wheel.mode {
                                    WheelMode::Tools => {
                                        if let Some(action) = self.wheel.selected_action() {
                                            return self
                                                .update(DaemonMsg::Wheel(WheelMsg::Activate(action)));
                                        }
                                    }
                                    WheelMode::Themes => {
                                        if self.wheel.hub_hovered {
                                            return self
                                                .update(DaemonMsg::Wheel(WheelMsg::CycleThemeMode));
                                        }
                                        if let Some(preset) = self.wheel.selected_theme() {
                                            return self.update(DaemonMsg::Wheel(
                                                WheelMsg::ActivateTheme(preset.id),
                                            ));
                                        }
                                    }
                                    WheelMode::Scenes => {
                                        if let Some(sc) = self.wheel.selected_scene() {
                                            return self.update(DaemonMsg::Wheel(
                                                WheelMsg::ApplyScene(sc.id),
                                            ));
                                        }
                                    }
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight)
                            | keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                                self.wheel.step_sel(1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft)
                            | keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                                self.wheel.step_sel(-1);
                            }
                            keyboard::Key::Character(ch) => {
                                if let Some(c0) = ch.chars().next() {
                                    match self.wheel.mode {
                                        WheelMode::Tools => {
                                            if let Some(d) = c0.to_digit(10)
                                                && (1..=8).contains(&d)
                                            {
                                                let action = WheelAction::ALL[(d - 1) as usize];
                                                return self.update(DaemonMsg::Wheel(
                                                    WheelMsg::Activate(action),
                                                ));
                                            }
                                        }
                                        WheelMode::Themes => {
                                            if matches!(c0, 'm' | 'M') {
                                                return self.update(DaemonMsg::Wheel(
                                                    WheelMsg::CycleThemeMode,
                                                ));
                                            }
                                            if matches!(c0, 'a' | 'A') {
                                                return self.update(DaemonMsg::Wheel(
                                                    WheelMsg::ActivateTheme("matugen"),
                                                ));
                                            }
                                            if matches!(c0, 'p' | 'P') {
                                                return self.update(DaemonMsg::Wheel(
                                                    WheelMsg::ToggleThemePage,
                                                ));
                                            }
                                            let idx_opt = match c0 {
                                                '1'..='9' => c0.to_digit(10).map(|d| (d - 1) as usize),
                                                '0' => Some(9),
                                                '-' => Some(10),
                                                '=' => Some(11),
                                                _ => None,
                                            };
                                            if let Some(preset) = idx_opt
                                                .and_then(|idx| self.wheel.active_theme_slice().get(idx))
                                            {
                                                return self.update(DaemonMsg::Wheel(
                                                    WheelMsg::ActivateTheme(preset.id),
                                                ));
                                            }
                                        }
                                        WheelMode::Scenes => {
                                            if let Some(d) = c0.to_digit(10)
                                                && (1..=4).contains(&d)
                                                && let Some(sc) = crate::radial_wheel::SCENE_ITEMS
                                                    .get((d - 1) as usize)
                                            {
                                                return self.update(DaemonMsg::Wheel(
                                                    WheelMsg::ApplyScene(sc.id),
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.switcher_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.switcher.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                return self
                                    .update(DaemonMsg::Switcher(SwitcherMsg::ActivateSelected));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                self.switcher.step(1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                self.switcher.step(-1);
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                self.switcher.step(if self.shift_held { -1 } else { 1 });
                            }
                            keyboard::Key::Named(keyboard::key::Named::Delete) => {
                                return self
                                    .update(DaemonMsg::Switcher(SwitcherMsg::CloseSelected));
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.sysmon_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.sys_monitor.start_close();
                            }
                            keyboard::Key::Character(s)
                                if modifiers.control() && s.eq_ignore_ascii_case("f") =>
                            {
                                return focus(WidgetId::new(SYSMON_SEARCH_ID));
                            }
                            keyboard::Key::Character(s)
                                if modifiers.control() && s.eq_ignore_ascii_case("r") =>
                            {
                                return self.update(DaemonMsg::SysMon(SysMonMsg::Refresh));
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.welcome_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.welcome_tour.start_close();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                self.welcome_tour.next_slide();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                self.welcome_tour.prev_slide();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                if self.welcome_tour.slide + 1 >= crate::welcome_tour::TOTAL_SLIDES {
                                    return self.update(DaemonMsg::Welcome(WelcomeMsg::Finish));
                                }
                                self.welcome_tour.next_slide();
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.eq_pad_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.eq_pad.start_close();
                                return Task::none();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::StepBand(-1)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::StepBand(1)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                                return self
                                    .update(DaemonMsg::EqPad(EqPadMsg::NudgeSelectedGain(1.0)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                                return self
                                    .update(DaemonMsg::EqPad(EqPadMsg::NudgeSelectedGain(-1.0)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Space) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::ToggleBypass));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::ToggleScreenTab));
                            }
                            keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::ResetSelectedBand));
                            }
                            keyboard::Key::Character("[") => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::CyclePreset(-1)));
                            }
                            keyboard::Key::Character("]") => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::CyclePreset(1)));
                            }
                            keyboard::Key::Character("0") => {
                                return self.update(DaemonMsg::EqPad(EqPadMsg::ResetSelectedBand));
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.clip_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                self.clip_studio.start_close();
                                return Task::none();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown)
                                if self.clip_studio.filter != ClipFilter::Notes =>
                            {
                                self.clip_studio.move_selection(1);
                                return Task::none();
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp)
                                if self.clip_studio.filter != ClipFilter::Notes =>
                            {
                                self.clip_studio.move_selection(-1);
                                return Task::none();
                            }
                            keyboard::Key::Character("p") | keyboard::Key::Character("P")
                                if modifiers.control()
                                    && self.clip_studio.filter != ClipFilter::Notes =>
                            {
                                if let Some(id) = self.clip_studio.selected_item_id() {
                                    return self.update(DaemonMsg::ClipStudio(
                                        ClipStudioMsg::PinToggle(id),
                                    ));
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.wall_vis {
                        if matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                        ) {
                            self.wall_studio.start_close();
                        }
                        return Task::none();
                    }
                    if self.settings_vis {
                        if matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Escape)
                        ) {
                            self.settings_studio.start_close();
                        }
                        return Task::none();
                    }
                    if self.shot_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                return self.hide_shot();
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                if self.shot.has_sel {
                                    return self.run_shot_action(self.shot.lit_action);
                                }
                            }
                            keyboard::Key::Character(ch)
                                if !modifiers.control() && !modifiers.alt() && !modifiers.logo() =>
                            {
                                let low = ch.to_ascii_lowercase();
                                if low == "f" {
                                    self.shot.select_fullscreen();
                                } else {
                                    let picked = match low.as_str() {
                                        "c" => Some(ShotAction::Copy),
                                        "s" => Some(ShotAction::Save),
                                        "a" => Some(ShotAction::Annotate),
                                        "t" | "x" => Some(ShotAction::Ocr),
                                        "q" => Some(ShotAction::Qr),
                                        "v" => Some(ShotAction::VisualSearch),
                                        "r" if modifiers.shift() => Some(ShotAction::RecordAudio),
                                        "r" => Some(ShotAction::Record),
                                        "m" => Some(ShotAction::RecordAudio),
                                        _ => None,
                                    };
                                    if let Some(act) = picked {
                                        self.shot.lit_action = act;
                                        if self.shot.has_sel {
                                            return self.run_shot_action(act);
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.polkit_vis {
                        if matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::Escape)) {
                            return self.update(DaemonMsg::Polkit(PolkitMsg::Cancel));
                        }
                        return Task::none();
                    }
                    if self.mc_vis {
                        match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                if !self.mc.is_closing() {
                                    self.mc.start_close_animation(&self.palette);
                                    self.mc_cache.clear();
                                }
                                return self.sync_scrim();
                            }
                            keyboard::Key::Character(ch)
                                if modifiers.control() && ch.eq_ignore_ascii_case("v") =>
                            {
                                return Task::perform(
                                    async {
                                        tokio::task::spawn_blocking(
                                            crate::mc_tablet::read_wayland_clipboard_text,
                                        )
                                        .await
                                        .ok()
                                        .flatten()
                                    },
                                    |opt| match opt {
                                        Some(s) => DaemonMsg::Mc(McMsg::PasteText(s)),
                                        None => DaemonMsg::Noop,
                                    },
                                );
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) if modifiers.alt() => {
                                self.mc.nudge_pose(-7.0, 0.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) if modifiers.alt() => {
                                self.mc.nudge_pose(7.0, 0.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) if modifiers.alt() => {
                                self.mc.nudge_pose(0.0, -4.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) if modifiers.alt() => {
                                self.mc.nudge_pose(0.0, 4.0, &self.palette);
                            }
                            keyboard::Key::Character("0") if modifiers.alt() => {
                                self.mc.reset_pose();
                            }
                            _ => {}
                        }
                        return Task::none();
                    }
                    if self.power_vis {
                        if let Some(act) = handle_power_key(
                            &mut self.power,
                            &self.palette,
                            &self.laptop,
                            key.as_ref(),
                            modifiers,
                        ) {
                            return self.handle_view_action(act);
                        }
                        return Task::none();
                    }
                    if self.pocket_vis {
                        let act = self.pocket.handle_key(
                            key.as_ref(),
                            modifiers,
                            text.as_deref(),
                            PocketData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                extras: &self.extras,
                                sysctl: &self.sysctl,
                                audio: &self.audio,
                                notifs: &self.notify.snapshot,
                                shell_cfg: &self.shell_cfg,
                                niri: &self.niri,
                            },
                        );
                        return self.handle_pocket_action(act);
                    }
                    if self.launcher_vis {
                        let is_enter = matches!(
                            key.as_ref(),
                            keyboard::Key::Named(keyboard::key::Named::Enter)
                        );
                        if is_enter {
                            if parse_translate_query(&self.launcher.query).is_some()
                                && self
                                    .launcher
                                    .tr_cache
                                    .as_ref()
                                    .map(|(cq, _)| cq != self.launcher.query.trim())
                                    .unwrap_or(true)
                            {
                                return self.maybe_trigger_translate();
                            }
                            if let Some(act) = self.launcher.selected_omni_action() {
                                return self.execute_omni_action(act);
                            }
                        }
                        let launch_id = if is_enter {
                            self.launcher.selected_entry().map(|e| e.id.clone())
                        } else {
                            None
                        };
                        let banner_act = if is_enter && launch_id.is_none() {
                            self.launcher.omni_banner().and_then(|b| b.action)
                        } else {
                            None
                        };
                        let prev_q = self.launcher.query.clone();
                        if let Some(true) = handle_launcher_key(
                            &mut self.launcher,
                            &self.palette,
                            key.as_ref(),
                            modifiers,
                            text.as_deref(),
                            false,
                        ) {
                            if let Some(act) = banner_act {
                                return self.execute_omni_action(act);
                            }
                            self.launcher.start_close_animation();
                            self.launcher_cache.clear();
                            let scrim = self.sync_scrim();
                            if let Some(id) = launch_id {
                                return Task::batch([scrim, Self::launch_app_async(id)]);
                            }
                            return scrim;
                        }
                        if self.launcher.query != prev_q
                            && parse_translate_query(&self.launcher.query).is_some()
                        {
                            // Keep translation snappy only on explicit Enter or >=4 chars? Trigger on Enter so we never spam API on every keystroke!
                            self.launcher.tr_loading = false;
                        }
                        return Task::none();
                    }
                    if self.hub_vis {
                        if self.hub.is_typing_wifi_pw() {
                            match key.as_ref() {
                                keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                    return self.dispatch_hub_hit(HubHit::WifiPwCancel, false);
                                }
                                keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                    return self.dispatch_hub_hit(HubHit::WifiPwSubmit, false);
                                }
                                keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                                    self.hub.wifi_pw_input.pop();
                                    self.redraw_hub();
                                    return Task::none();
                                }
                                _ => {
                                    if !modifiers.control()
                                        && !modifiers.alt()
                                        && !modifiers.logo()
                                        && let Some(t) = text.as_deref()
                                    {
                                        let added: String =
                                            t.chars().filter(|c| !c.is_control()).collect();
                                        if !added.is_empty() {
                                            self.hub.wifi_pw_input.push_str(&added);
                                            self.redraw_hub();
                                        }
                                    }
                                    return Task::none();
                                }
                            }
                        }
                        match handle_hub_key(&mut self.hub, key.as_ref(), modifiers) {
                            Some(true) => {
                                self.hub.start_close_animation();
                                self.hub_cache.clear();
                                return self.sync_scrim();
                            }
                            Some(false) => {
                                self.redraw_hub();
                                if self.hub.tab == HubTab::Audio {
                                    return Self::fetch_audio_task();
                                } else if self.hub.tab == HubTab::Net {
                                    return Self::fetch_sysctl_task();
                                }
                                return Task::none();
                            }
                            None => {}
                        }
                    }
                    if self.bar_vis
                        && self.bar_popup_anim.is_open_or_opening()
                        && matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::Escape))
                    {
                        return self.handle_view_action(ViewAction::CloseBarPopup);
                    }
                    if self.dock_vis
                        && self.dock.popup_anim.is_open_or_opening()
                        && matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::Escape))
                    {
                        self.dock.close_popup_smooth();
                        return Task::none();
                    }
                }
                Task::none()
    }
}
