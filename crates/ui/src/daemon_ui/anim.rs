use super::*;

impl WibuUiDaemon {
    pub(super) fn step_all_animations(&mut self, now: Instant) -> Task<DaemonMsg> {
        // Deduplicate multi-surface RedrawRequested events arriving in the same compositor cycle
        // so 2-3 open windows advance animations EXACTLY ONCE per native VSync refresh (144Hz/60Hz).
        if now.saturating_duration_since(self.last_frame_step) < Duration::from_millis(3) {
            return Task::none();
        }
        let dt = now
            .saturating_duration_since(self.last_frame_step)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_frame_step = now;

        let mut tasks = Vec::new();
        if self.desktop_viz_live() {
            self.desktop_widgets.step_phase(dt);
        }
        if self.launcher_vis && self.launcher.has_active_animation() {
            let was_trans = self.launcher.is_transitioning();
            let res = self.launcher.step_animations(now, &self.palette);
            if res.changed_chassis {
                self.launcher_cache.clear();
            }
            if res.finished_close {
                tasks.push(self.hide_launcher());
            } else if was_trans && !self.launcher.is_transitioning() && self.launcher_dirty {
                self.launcher_dirty = false;
                self.launcher.redraw_screen(&self.palette);
            }
        }
        if self.hub_vis && self.hub.has_active_animation() {
            let was_trans = self.hub.is_transitioning();
            let (changed, finished) = self.hub.step_animations(now);
            if changed {
                self.hub_cache.clear();
            }
            if finished {
                tasks.push(self.hide_hub());
            } else if was_trans && !self.hub.is_transitioning() && self.hub_dirty {
                self.hub_dirty = false;
                self.redraw_hub();
            }
        }
        if self.power_vis && self.power.has_active_animation() {
            let was_trans = self.power.is_transitioning();
            let (changed, finished) = self.power.step_animations(now);
            if changed {
                self.power_cache.clear();
            }
            if finished {
                tasks.push(self.hide_power());
            } else if was_trans && !self.power.is_transitioning() && self.power_dirty {
                self.power_dirty = false;
                self.power.redraw(&self.palette, &self.laptop);
            }
        }
        if self.pocket_vis && self.pocket.has_active_animation() {
            let was_trans = self.pocket.is_transitioning();
            let (changed, finished) = self.pocket.step_animations(
                now,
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
            if changed {
                self.pocket_cache.clear();
            }
            if finished {
                tasks.push(self.hide_pocket());
            } else if was_trans && !self.pocket.is_transitioning() && self.pocket_dirty {
                self.pocket_dirty = false;
                self.redraw_pocket();
            }
        }
        if self.mc_vis && self.mc.has_active_animation() {
            let was_direct = self.mc.is_direct();
            let (changed, finished) = self.mc.step_animations(now, &self.palette);
            if changed {
                self.mc_cache.clear();
            }
            if finished {
                tasks.push(self.hide_mc());
            } else if was_direct
                && self.mc.is_flat_ready()
                && self.mc.auto_scroll
                && self.mc.tab == crate::mc_tablet::McTab::Console
            {
                tasks.push(McTabletState::scroll_console_to_bottom());
            }
        }
        if self.osd_vis && self.osd.has_active_animation() {
            let (changed, finished) = self.osd.step_animations(now);
            if changed {
                self.osd_cache.clear();
            }
            if finished {
                tasks.push(self.hide_osd());
            }
        }
        if self.scrim_anim.is_animating() {
            let _ = self.scrim_anim.tick(now);
        }
        if self.bar_vis && (!self.bar_y_spring.is_settled() || self.bar_closing) {
            if self.bar_spring_ready {
                let moving = self.bar_y_spring.step(dt);
                if self.bar_closing && (!moving || self.bar_y_spring.pos <= 0.015) {
                    if self.bar_auto_hidden {
                        tasks.push(self.park_bar_edge_sensor());
                    } else {
                        tasks.push(self.hide_bar());
                    }
                }
            } else {
                // Wait one painted frame so the surface is actually mapped before dropping in.
                self.bar_spring_ready = true;
            }
        }
        if self.bar_popup_anim.is_animating() {
            let pop_res = self.bar_popup_anim.tick(now);
            if let Some(opened) = pop_res.just_opened {
                tasks.push(self.fetch_bar_popup_data(opened));
            }
            if pop_res.just_closed {
                tasks.push(self.shrink_bar_to_strip());
            }
        }
        if self.dock_vis && self.dock.has_active_animation() {
            let out = self.dock.step_animation(now);
            if out.popup_just_opened == Some(DockPopup::Clipboard) {
                tasks.push(Self::fetch_cliphist_task());
            }
            if out.popup_just_closed {
                tasks.push(self.sync_dock_popup_surface());
            }
            if out.sank_to_hidden {
                tasks.push(self.sync_dock_input_region(true));
            }
        }
        if self.notify_vis && self.notify.has_active_animation() {
            let (_changed, empty) = self.notify.tick(now);
            if empty {
                tasks.push(self.hide_notify());
            } else {
                let h = self.notify.used_height();
                if h != self.notify_region_h {
                    self.notify_region_h = h;
                    if let Some(nid) = self.notify_id {
                        tasks.push(Task::done(DaemonMsg::SetInputRegion {
                            id: nid,
                            callback: top_region(NOTIFY_SZ.0 as i32, h),
                        }));
                    }
                }
            }
        }
        if self.polkit_vis && self.polkit.has_active_animation() && self.polkit.step_animation(now) {
            tasks.push(self.hide_polkit());
        }
        if self.clip_vis && self.clip_studio.has_active_anim() && self.clip_studio.step_anim(now) {
            tasks.push(self.hide_clipboard());
        }
        if self.wall_vis && self.wall_studio.has_active_anim() && self.wall_studio.step_anim(now) {
            tasks.push(self.hide_wallpapers());
        }
        if self.settings_vis
            && self.settings_studio.has_active_anim()
            && self.settings_studio.step_anim(now)
        {
            tasks.push(self.hide_settings());
        }
        if self.keybinds_vis
            && self.keybinds_studio.has_active_anim()
            && self.keybinds_studio.step_anim(now)
        {
            tasks.push(self.hide_keybinds());
        }
        if self.emoji_vis
            && self.emoji_picker.has_active_anim()
            && self.emoji_picker.step_anim(now)
        {
            tasks.push(self.hide_emoji());
        }
        if self.eq_pad_vis
            && self.eq_pad.has_active_anim()
            && self.eq_pad.step_anim(now)
        {
            tasks.push(self.hide_eq_pad());
        }
        if self.switcher_vis
            && self.switcher.has_active_anim()
            && self.switcher.step_anim(now)
        {
            tasks.push(self.hide_switcher());
        }
        if self.wheel_vis && self.wheel.has_active_anim() && self.wheel.step_anim(now) {
            tasks.push(self.hide_wheel());
        }
        if self.stash_vis && self.stash.has_active_anim() && self.stash.step_anim(now) {
            tasks.push(self.hide_stash());
        }
        if self.sysmon_vis
            && self.sys_monitor.has_active_anim()
            && self.sys_monitor.step_anim(now)
        {
            tasks.push(self.hide_sysmon());
        }
        if self.welcome_vis
            && self.welcome_tour.has_active_anim()
            && self.welcome_tour.step_anim(now)
        {
            tasks.push(self.hide_welcome());
        }
        if self.wall_stage_vis
            && self.wall_stage.has_active_anim()
            && self.wall_stage.step_anim(now)
        {
            tasks.push(self.hide_wall_stage());
        }
        if self.display_vis && self.display_studio.has_active_anim() {
            let (closed, auto_revert) = self.display_studio.step_anim(now);
            if let Some(prev_specs) = auto_revert {
                self.display_studio.busy = true;
                tasks.push(Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            match rpc(&Request::DisplayApplyBatch {
                                outputs: prev_specs,
                                persist: false,
                                save_profile_name: None,
                            }) {
                                Ok(Response::DisplayState(s)) => Ok(s),
                                Ok(Response::Error { message }) => Err(message),
                                Err(e) => Err(e),
                                _ => Err("Gagal revert display".into()),
                            }
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()));
                        (
                            res,
                            Some("Konfirmasi habis — layout display dikembalikan otomatis!".into()),
                        )
                    },
                    |(res, msg)| DaemonMsg::DisplayStateLoaded(res, msg),
                ));
            }
            if closed {
                tasks.push(self.hide_display());
            }
        }
        if let Some((ref from_p, ref to_p, started_at)) = self.palette_lerp {
            let t = (now.saturating_duration_since(started_at).as_secs_f32() / 0.42).clamp(0.0, 1.0);
            if t >= 1.0 {
                self.palette = to_p.clone();
                self.palette_lerp = None;
            } else {
                self.palette = lerp_palette(from_p, to_p, t);
            }
            if self.launcher_vis {
                self.launcher.redraw_screen(&self.palette);
                self.launcher_cache.clear();
            }
            if self.hub_vis {
                self.redraw_hub();
                self.hub_cache.clear();
            }
            if self.power_vis {
                self.power.redraw(&self.palette, &self.laptop);
                self.power_cache.clear();
            }
            if self.pocket_vis {
                self.redraw_pocket();
                self.pocket_cache.clear();
            }
            if self.mc_vis {
                self.mc_cache.clear();
            }
            if self.osd_vis {
                self.osd_cache.clear();
            }
        }
        if self.transition_vis && self.transition_fx.is_active() {
            match self.transition_fx.step_detailed(now) {
                TransitionStep::Continue => {}
                TransitionStep::ExecutePower { kind, lock_style } => {
                    match kind {
                        PowerCurtainKind::Lock => {
                            let mut cmd = Command::new("wibu-lock");
                            if let Some(style) = lock_style
                                && !style.is_empty()
                            {
                                cmd.args(["--style", &style]);
                            }
                            if cmd.spawn().is_err() {
                                let _ = Command::new("loginctl").arg("lock-session").spawn();
                            }
                        }
                        PowerCurtainKind::Shutdown => {
                            run_power_action(crate::PowerAction::Shutdown);
                        }
                        PowerCurtainKind::Reboot => {
                            run_power_action(crate::PowerAction::Reboot);
                        }
                        PowerCurtainKind::Firmware => {
                            run_power_action(crate::PowerAction::Firmware);
                        }
                        PowerCurtainKind::Sleep => {
                            run_power_action(crate::PowerAction::Sleep);
                        }
                        PowerCurtainKind::Hibernate => {
                            run_power_action(crate::PowerAction::Hibernate);
                        }
                        PowerCurtainKind::Logout => {
                            run_power_action(crate::PowerAction::Logout);
                        }
                    }
                }
                TransitionStep::Finished => {
                    tasks.push(self.hide_transition());
                }
            }
        }
        if self.shot_preview_vis
            && self.shot_preview.has_active_animation()
            && self.shot_preview.tick(now)
        {
            tasks.push(self.hide_shot_preview());
        }
        Task::batch(tasks)
    }

}
