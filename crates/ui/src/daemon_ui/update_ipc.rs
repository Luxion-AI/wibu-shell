use super::*;

impl WibuUiDaemon {
    pub(super) fn handle_window_opened(&mut self, id: Id) -> Task<DaemonMsg> {
                let now = Instant::now();
                if self.launcher_id == Some(id) && self.launcher_vis {
                    self.launcher.notify_surface_ready(now);
                    self.launcher_cache.clear();
                    return Task::none();
                }
                if self.hub_id == Some(id) && self.hub_vis {
                    self.hub.notify_surface_ready(now);
                    self.hub_cache.clear();
                    return Task::none();
                }
                if self.power_id == Some(id) && self.power_vis {
                    self.power.notify_surface_ready(now);
                    self.power_cache.clear();
                    return Task::none();
                }
                if self.pocket_id == Some(id) && self.pocket_vis {
                    self.pocket.notify_surface_ready(now);
                    self.pocket_cache.clear();
                    return Task::none();
                }
                if self.mc_id == Some(id) && self.mc_vis {
                    self.mc.notify_surface_ready(now);
                    self.mc_cache.clear();
                    return Task::none();
                }
                if self.osd_id == Some(id) && self.osd_vis {
                    self.osd.notify_surface_ready(now);
                    self.osd_cache.clear();
                    return Task::none();
                }
                if self.clip_id == Some(id) && self.clip_vis {
                    self.clip_studio.notify_surface_ready(now);
                    return focus(WidgetId::new(CLIP_SEARCH_ID));
                }
                if self.wall_id == Some(id) && self.wall_vis {
                    self.wall_studio.notify_surface_ready(now);
                    return Task::none();
                }
                if self.wall_stage_id == Some(id) && self.wall_stage_vis {
                    self.wall_stage.notify_surface_ready(now);
                    return Task::none();
                }
                if self.display_id == Some(id) && self.display_vis {
                    self.display_studio.notify_surface_ready(now);
                    return Task::none();
                }
                if self.settings_id == Some(id) && self.settings_vis {
                    self.settings_studio.notify_surface_ready(now);
                    return Task::none();
                }
                if self.keybinds_id == Some(id) && self.keybinds_vis {
                    self.keybinds_studio.notify_surface_ready(now);
                    return focus(WidgetId::new(KEYBINDS_SEARCH_ID));
                }
                if self.emoji_id == Some(id) && self.emoji_vis {
                    self.emoji_picker.notify_surface_ready(now);
                    return focus(WidgetId::new(EMOJI_SEARCH_ID));
                }
                if self.eq_pad_id == Some(id) && self.eq_pad_vis {
                    self.eq_pad.notify_surface_ready(now);
                    return Task::none();
                }
                if self.switcher_id == Some(id) && self.switcher_vis {
                    self.switcher.notify_surface_ready(now);
                    return Task::none();
                }
                if self.wheel_id == Some(id) && self.wheel_vis {
                    self.wheel.notify_surface_ready(now);
                    return Task::none();
                }
                if self.stash_id == Some(id) && self.stash_vis {
                    self.stash.notify_surface_ready(now);
                    return Task::none();
                }
                if self.sysmon_id == Some(id) && self.sysmon_vis {
                    self.sys_monitor.notify_surface_ready(now);
                    return focus(WidgetId::new(SYSMON_SEARCH_ID));
                }
                if self.welcome_id == Some(id) && self.welcome_vis {
                    self.welcome_tour.notify_surface_ready(now);
                    return Task::none();
                }
                if self.bar_popup_id == Some(id) {
                    self.bar_popup_anim.reset_open_clock(now);
                    return Task::none();
                }
                if self.polkit_id == Some(id) && self.polkit_vis {
                    return PolkitUiState::focus_input();
                }
                if self.notify_id == Some(id) && self.notify_vis {
                    return Task::done(DaemonMsg::SetInputRegion {
                        id,
                        callback: top_region(NOTIFY_SZ.0 as i32, self.notify_region_h),
                    });
                }
                if id == self.dock_id && self.dock_vis {
                    return self.sync_dock_input_region(true);
                }
                if !self.is_visible(id) {
                    return Task::done(DaemonMsg::SetInputRegion {
                        id,
                        callback: empty_region(),
                    });
                }
                Task::none()
    }

    pub(super) fn handle_ipc_request(&mut self, req: Request) -> Task<DaemonMsg> {
        match req {
                Request::UiShow { panel, title, value } => match panel.as_str() {
                    "launcher" => {
                        if self.launcher_vis {
                            if !self.launcher.is_closing() {
                                self.launcher.start_close_animation();
                                self.launcher_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("launcher");
                        self.launcher_vis = true;
                        self.launcher_dirty = false;
                        self.launcher.niri = self.niri.clone();
                        self.launcher.clips = self.clip_studio.snapshot.items.clone();
                        self.launcher.tr_cache = None;
                        self.launcher.tr_loading = false;
                        self.launcher.start_open_animation(&self.palette, false);
                        self.launcher_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let show = replace_overlay(
                            &mut self.launcher_id,
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::Exclusive,
                            false,
                        );
                        Task::batch([
                            close_others,
                            scrim,
                            show,
                            fetch_all_task(),
                            fetch_apps_task(),
                            Self::fetch_clipboard_studio_task(),
                        ])
                    }
                    "control" | "hub" | "phone" => {
                        if let Some(sub) = title.as_deref() {
                            self.hub.tab = match sub {
                                "audio" | "eq" => HubTab::Audio,
                                "net" | "network" => HubTab::Net,
                                "power" | "hardware" => HubTab::Power,
                                _ => HubTab::Quick,
                            };
                            if self.hub_vis && !self.hub.is_closing() {
                                self.redraw_hub();
                                return Task::batch([Self::fetch_audio_task(), Self::fetch_sysctl_task()]);
                            }
                        }
                        if self.hub_vis {
                            if !self.hub.is_closing() {
                                self.hub.start_close_animation();
                                self.hub_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("hub");
                        self.hub_vis = true;
                        self.hub_dirty = false;
                        self.hub.start_open_animation(
                            HubData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                niri: &self.niri,
                                extras: &self.extras,
                                audio: &self.audio,
                                sysctl: &self.sysctl,
                                notifs: &self.notify.snapshot,
                            },
                            false,
                        );
                        self.hub_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let show = replace_overlay(
                            &mut self.hub_id,
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::OnDemand,
                            false,
                        );
                        Task::batch([
                            close_others,
                            scrim,
                            show,
                            fetch_all_task(),
                            self.refresh_extras_task(),
                            Self::fetch_audio_task(),
                            Self::fetch_sysctl_task(),
                        ])
                    }
                    "powermenu" => {
                        if self.power_vis {
                            // Debounce duplicate ACPI/EC XF86PowerOff events (some laptops fire 2 events per press).
                            if let Some(t0) = self.power_opened_at
                                && t0.elapsed() < Duration::from_millis(650)
                            {
                                return Task::none();
                            }
                            if !self.power.is_closing() {
                                self.power.start_close_animation();
                                self.power_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("power");
                        self.power_vis = true;
                        self.power_dirty = false;
                        self.power_opened_at = Some(Instant::now());
                        self.power.start_open_animation(&self.palette, &self.laptop, false);
                        self.power_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let show = replace_overlay(
                            &mut self.power_id,
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::Exclusive,
                            false,
                        );
                        Task::batch([close_others, scrim, show, fetch_all_task()])
                    }
                    "pocket" | "pocketphone" | "wibuphone" => {
                        if let Some(sub) = title.as_deref() {
                            use crate::pocket_phone::{PocketApp, PocketScreen};
                            match sub {
                                "home" => {
                                    self.pocket.shade_open = false;
                                    self.pocket.screen = PocketScreen::Home;
                                }
                                "lock" => {
                                    self.pocket.shade_open = false;
                                    self.pocket.screen = PocketScreen::Locked;
                                }
                                "shade" => {
                                    self.pocket.screen = PocketScreen::Home;
                                    self.pocket.shade_open = true;
                                    self.pocket.shade_progress = 1.0;
                                }
                                "recents" => {
                                    self.pocket.shade_open = false;
                                    self.pocket.screen = PocketScreen::Recents;
                                }
                                "settings" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Main;
                                }
                                "settings:net" | "settings:network" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Network;
                                }
                                "settings:bt" | "settings:bluetooth" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Bluetooth;
                                }
                                "settings:sound" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Sound;
                                }
                                "settings:display" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Display;
                                }
                                "settings:shell" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Shell;
                                }
                                "settings:battery" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Battery;
                                }
                                "settings:storage" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.real_sys =
                                        crate::pocket_phone::gather_real_sys_stats();
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::Storage;
                                }
                                "settings:about" => {
                                    self.pocket.open_app(PocketApp::Settings);
                                    self.pocket.real_sys =
                                        crate::pocket_phone::gather_real_sys_stats();
                                    self.pocket.settings_page =
                                        crate::pocket_phone::SettingsPage::About;
                                }
                                "chat" => self.pocket.open_app(PocketApp::Chat),
                                "dialer" => self.pocket.open_app(PocketApp::Dialer),
                                "gram" => self.pocket.open_app(PocketApp::SekaiGram),
                                "gacha" => self.pocket.open_app(PocketApp::Gacha),
                                "snake" => self.pocket.open_app(PocketApp::Snake),
                                "camera" => self.pocket.open_app(PocketApp::Camera),
                                "store" => self.pocket.open_app(PocketApp::Store),
                                "calc" => self.pocket.open_app(PocketApp::Calculator),
                                "notes" => self.pocket.open_app(PocketApp::Notes),
                                _ => {}
                            }
                            if self.pocket_vis && !self.pocket.is_closing() {
                                self.redraw_pocket();
                                return Task::none();
                            }
                        }
                        if self.pocket_vis {
                            if !self.pocket.is_closing() {
                                self.pocket.start_close_animation();
                                self.pocket_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("pocket");
                        self.pocket_vis = true;
                        self.pocket_dirty = false;
                        self.pocket.start_open_animation(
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
                            false,
                        );
                        self.pocket_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let show = replace_overlay(
                            &mut self.pocket_id,
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::Exclusive,
                            false,
                        );
                        Task::batch([
                            close_others,
                            scrim,
                            show,
                            fetch_all_task(),
                            self.refresh_extras_task(),
                            Self::fetch_sysctl_task(),
                            Self::fetch_audio_task(),
                            Self::fetch_notifications_task(),
                            Self::fetch_config_task(),
                        ])
                    }
                    "mc" | "mctablet" | "tablet" => {
                        if self.mc_vis {
                            if !self.mc.is_closing() {
                                self.mc.start_close_animation(&self.palette);
                                self.mc_cache.clear();
                            }
                            return self.sync_scrim();
                        }
                        let close_others = self.close_competing_overlays("mc");
                        self.mc_vis = true;
                        self.mc.start_open_animation(&self.palette, false);
                        self.mc_cache.clear();
                        let scrim = self.sync_scrim();
                        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                        let show = replace_overlay(
                            &mut self.mc_id,
                            SCRIM_SZ,
                            full_anchor,
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::OnDemand,
                            false,
                        );
                        let jobs: Vec<Task<DaemonMsg>> = self
                            .mc
                            .initial_jobs()
                            .into_iter()
                            .map(Self::spawn_mc_job)
                            .collect();
                        let mut all = vec![close_others, scrim, show];
                        all.extend(jobs);
                        Task::batch(all)
                    }
                    "notify" | "notifications" => Self::fetch_notifications_task(),
                    "polkit" => Self::fetch_polkit_task(),
                    "screenshot" | "snip" | "region" => {
                        if self.shot_vis {
                            return self.hide_shot();
                        }
                        let preselect_full = title
                            .as_deref()
                            .map(|s| s.eq_ignore_ascii_case("fullscreen"))
                            .unwrap_or(false);
                        let default_act = title
                            .as_deref()
                            .map(ShotAction::from_mode_str)
                            .unwrap_or(ShotAction::Copy);
                        let mut pre_tasks = Vec::new();
                        let mut wait_ms = 0u64;
                        if self.shot_preview_vis {
                            pre_tasks.push(self.hide_shot_preview());
                            wait_ms = 90;
                        }
                        if self.notify_vis {
                            pre_tasks.push(self.hide_notify());
                            wait_ms = wait_ms.max(90);
                        }
                        if self.hub_vis {
                            pre_tasks.push(self.hide_hub());
                            wait_ms = 110;
                        }
                        if self.launcher_vis {
                            pre_tasks.push(self.hide_launcher());
                            wait_ms = 110;
                        }
                        if self.bar_popup_anim.is_active() {
                            self.bar_popup_anim.close_instant();
                            pre_tasks.push(self.shrink_bar_to_strip());
                            wait_ms = wait_ms.max(90);
                        }
                        if self.dock.has_popup() {
                            self.dock.close_popup();
                            pre_tasks.push(self.sync_dock_popup_surface());
                            wait_ms = wait_ms.max(90);
                        }
                        let cap_task = Task::perform(
                            async move {
                                if wait_ms > 0 {
                                    tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                                }
                                tokio::task::spawn_blocking(capture_focused_monitor)
                                    .await
                                    .ok()
                                    .flatten()
                            },
                            move |cap| DaemonMsg::ShotCaptured(cap, default_act, preselect_full),
                        );
                        pre_tasks.push(cap_task);
                        Task::batch(pre_tasks)
                    }
                    "dock" => {
                        if self.dock_vis {
                            return self.hide_dock();
                        }
                        self.dock_vis = true;
                        self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                        self.dock.start_reveal();
                        let sz = self.dock.surface_size();
                        let ez = self.dock.exclusive_zone(true);
                        let show = show_surface(
                            self.dock_id,
                            Layer::Top,
                            KeyboardInteractivity::None,
                            sz,
                            ez,
                            (0, 0, 0, 0),
                            false,
                        );
                        let region = self.sync_dock_input_region(true);
                        Task::batch([show, region, fetch_all_task()])
                    }
                    "clipboard" | "dock-clipboard" => self.toggle_clipboard_studio(),
                    "wallpapers" | "wallpaper" => {
                        let tab = match title.as_deref() {
                            Some("wallhaven" | "wh" | "online") => Some(WallStudioTab::Wallhaven),
                            Some("themes" | "theme" | "unit" | "units" | "tema") => {
                                Some(WallStudioTab::Themes)
                            }
                            Some("local" | "lokal") => Some(WallStudioTab::Local),
                            _ => None,
                        };
                        self.toggle_wallpapers_tab(tab)
                    }
                    "lyrics" | "lyric" => {
                        let target = match title.as_deref() {
                            Some("on") | Some("true") | Some("1") => true,
                            Some("off") | Some("false") | Some("0") => false,
                            _ => !self.lyrics_hud_vis,
                        };
                        self.set_lyrics_hud_visible(target)
                    }
                    "desktop" | "desktop-edit" => {
                        if panel == "desktop-edit" || matches!(title.as_deref(), Some("edit")) {
                            let next = !self.desktop_widgets.edit_mode;
                            self.desktop_widgets.edit_mode = next;
                            let mut tasks = Vec::new();
                            if next {
                                tasks.push(self.close_competing_overlays("desktop"));
                            } else {
                                self.desktop_widgets.save();
                            }
                            tasks.push(self.sync_desktop_widgets_surface());
                            return Task::batch(tasks);
                        }
                        let mut cfg = self.shell_cfg.clone();
                        let next_on = match title.as_deref() {
                            Some("on" | "true" | "1") => true,
                            Some("off" | "false" | "0") => false,
                            _ => !cfg.desktop_widgets_enabled,
                        };
                        cfg.desktop_widgets_enabled = next_on;
                        if !next_on {
                            self.desktop_widgets.edit_mode = false;
                        }
                        self.apply_shell_config(cfg.clone());
                        Task::batch([Self::save_config_task(cfg), self.sync_desktop_widgets_surface()])
                    }
                    "settings" | "config" => {
                        let want_display = matches!(title.as_deref(), Some("display" | "outputs"));
                        if want_display {
                            self.settings_studio.tab = SettingsTab::Display;
                        }
                        let t = self.toggle_settings();
                        if want_display && self.settings_vis {
                            Task::batch([t, Self::fetch_outputs_task()])
                        } else {
                            t
                        }
                    }
                    "keybinds" | "cheatsheet" => {
                        if matches!(title.as_deref(), Some("visual" | "map" | "keyboard")) {
                            self.keybinds_studio.view_mode =
                                crate::keybinds_studio::KeybindsViewMode::VisualMap;
                        }
                        self.toggle_keybinds()
                    }
                    "emoji" | "kaomoji" => self.toggle_emoji(),
                    "eqpad" | "eq-pad" => self.toggle_eq_pad(),
                    "picker" | "color-picker" | "colorpicker" => self.open_picker(),
                    "switcher" | "alt-tab" | "windows" => {
                        let prev = matches!(title.as_deref(), Some("prev" | "back" | "shift"));
                        self.toggle_switcher(prev)
                    }
                    "wheel" | "radial" | "quickwheel" => {
                        let mode = match title.as_deref() {
                            Some("theme" | "themes" | "palette" | "color" | "colors") => {
                                WheelMode::Themes
                            }
                            Some("scene" | "scenes" | "preset" | "presets") => WheelMode::Scenes,
                            _ => WheelMode::Tools,
                        };
                        self.toggle_wheel_mode(mode)
                    }
                    "theme-wheel" | "themes-wheel" | "themewheel" => {
                        self.toggle_wheel_mode(WheelMode::Themes)
                    }
                    "scene-wheel" | "scenes-wheel" | "scenewheel" => {
                        self.toggle_wheel_mode(WheelMode::Scenes)
                    }
                    "wall-strip" | "wall-stage" | "wallstage" | "wallstrip" => {
                        self.toggle_wall_stage()
                    }
                    "display" | "displays" | "monitors" | "display-studio" => self.toggle_display(),
                    "wall-cine" => {
                        let name = title.as_deref().unwrap_or("Wallpaper");
                        let cine = self.trigger_wallpaper_cine(name);
                        let refresh = Task::perform(
                            async {
                                tokio::task::spawn_blocking(|| {
                                    let pal = match rpc(&Request::ThemePalette) {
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
                        Task::batch([cine, refresh])
                    }
                    "stash" | "scratchpad" => self.toggle_stash(),
                    "monitor" | "sysmon" | "task-manager" | "tasks" => self.toggle_sysmon(),
                    "welcome" | "tour" | "onboarding" => self.toggle_welcome(),
                    "transition" => self.trigger_transition(title.as_deref()),
                    "lock-curtain" => {
                        let sfx = Task::perform(
                            async {
                                let _ = tokio::task::spawn_blocking(|| {
                                    let _ = rpc(&Request::PlaySfx {
                                        event: "lock".into(),
                                    });
                                })
                                .await;
                            },
                            |_| DaemonMsg::Noop,
                        );
                        Task::batch([
                            sfx,
                            self.trigger_power_curtain(crate::PowerAction::Lock, title),
                        ])
                    }
                    "dock-files" => self.open_dock_files_popup(FilesTab::QuickFiles),
                    "dock-shelf" => self.open_dock_files_popup(FilesTab::Shelf),
                    "hud" => {
                        match title.as_deref() {
                            Some("move" | "edit" | "drag") => self.set_hud_edit_mode(true),
                            Some("reset") => {
                                self.hud_edit.reset();
                                let mut cfg = self.shell_cfg.clone();
                                cfg.hud_x = -1;
                                cfg.hud_y = -1;
                                self.apply_shell_config(cfg.clone());
                                Task::batch([Self::save_config_task(cfg), self.reposition_hud_surface()])
                            }
                            Some(p) if hud_preset_pos(p).is_some() => {
                                let (px, py) = hud_preset_pos(p).unwrap_or((1464, 1020));
                                let mut cfg = self.shell_cfg.clone();
                                cfg.hud_x = px;
                                cfg.hud_y = py;
                                self.apply_shell_config(cfg.clone());
                                Task::batch([Self::save_config_task(cfg), self.reposition_hud_surface()])
                            }
                            Some("on") | Some("true") | Some("1") => self.set_hud_visible(true),
                            Some("off") | Some("false") | Some("0") => self.set_hud_visible(false),
                            _ => {
                                let next = !self.hud_vis;
                                self.set_hud_visible(next)
                            }
                        }
                    }
                    "dock-timer" => {
                        let target = DockPopup::Timer;
                        let mut tasks = vec![self.close_competing_overlays("dock_popup")];
                        if !self.dock_vis {
                            self.dock_vis = true;
                            self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                            self.dock.set_popup(target);
                            let sz = self.dock.surface_size();
                            let ez = self.dock.exclusive_zone(true);
                            tasks.push(show_surface(
                                self.dock_id,
                                Layer::Top,
                                KeyboardInteractivity::OnDemand,
                                sz,
                                ez,
                                (0, 0, 0, 0),
                                false,
                            ));
                            tasks.push(self.sync_dock_input_region(true));
                        } else {
                            self.dock.set_popup(target);
                            tasks.push(self.sync_dock_popup_surface());
                        }
                        Task::batch(tasks)
                    }
                    "bar-media" | "bar-weather" | "bar-calendar" | "bar-battery"
                    | "bar-resources" | "bar-notifications" | "bar-workspaces"
                    | "bar-tray" | "bar-privacy" | "bar-updates" => {
                        let target = match panel.as_str() {
                            "bar-media" => {
                                if let Some(sub) = title.as_deref() {
                                    match sub {
                                        "eq" => {
                                            self.media_eq_open = true;
                                            self.media_lyrics_open = false;
                                            self.media_eq_tab = 0;
                                        }
                                        "presets" => {
                                            self.media_eq_open = true;
                                            self.media_lyrics_open = false;
                                            self.media_eq_tab = 1;
                                        }
                                        "lyrics" | "lirik" => {
                                            self.media_lyrics_open = true;
                                            self.media_eq_open = false;
                                        }
                                        "compact" => {
                                            self.media_eq_open = false;
                                            self.media_lyrics_open = false;
                                        }
                                        _ => {}
                                    }
                                }
                                BarPopup::Media
                            }
                            "bar-weather" => BarPopup::Weather,
                            "bar-calendar" => BarPopup::Calendar,
                            "bar-battery" => BarPopup::Battery,
                            "bar-resources" => BarPopup::Resources,
                            "bar-workspaces" => BarPopup::Workspaces,
                            "bar-tray" => BarPopup::Tray,
                            "bar-privacy" => BarPopup::Privacy,
                            "bar-updates" => BarPopup::Updates,
                            _ => BarPopup::Notifications,
                        };
                        let mut tasks = Vec::new();
                        if !self.bar_vis {
                            let top = self.bar_active_top();
                            self.bar_vis = true;
                            self.bar_closing = false;
                            self.bar_spring_ready = true;
                            self.bar_y_spring.stiffness = 290.0;
                            self.bar_y_spring.damping = 25.0;
                            self.bar_y_spring.snap(1.0);
                            self.bar_margin_top = top;
                            self.refresh_active_icon();
                            tasks.push(show_surface(
                                self.bar_id,
                                Layer::Top,
                                KeyboardInteractivity::None,
                                BAR_SZ,
                                52,
                                (top, 0, 0, 0),
                                true,
                            ));
                        }
                        tasks.push(self.handle_view_action(ViewAction::ToggleBarPopup(target)));
                        Task::batch(tasks)
                    }
                    "bar" => {
                        if self.bar_auto_hidden {
                            if self.bar_peek_hover || (!self.bar_closing && self.bar_y_spring.pos > 0.5) {
                                self.bar_peek_hover = false;
                                self.bar_peek_leave_at = None;
                                self.bar_closing = true;
                                self.bar_spring_ready = true;
                                self.bar_y_spring.stiffness = 380.0;
                                self.bar_y_spring.damping = 38.0;
                                self.bar_y_spring.set_target(0.0);
                                self.bar_popup_anim.close_instant();
                                return close_overlay(&mut self.bar_popup_id);
                            }
                            return self.expand_bar_peek();
                        }
                        if self.bar_vis && !self.bar_closing {
                            self.bar_closing = true;
                            self.bar_spring_ready = true;
                            self.bar_y_spring.stiffness = 380.0;
                            self.bar_y_spring.damping = 38.0;
                            self.bar_y_spring.set_target(0.0);
                            self.bar_popup_anim.close_instant();
                            return close_overlay(&mut self.bar_popup_id);
                        }
                        let was_vis = self.bar_vis;
                        let top = self.bar_active_top();
                        self.bar_vis = true;
                        self.bar_closing = false;
                        self.bar_y_spring.stiffness = 290.0;
                        self.bar_y_spring.damping = 25.0;
                        if was_vis {
                            // Mid-flight reversal: preserve current velocity & position!
                            self.bar_spring_ready = true;
                            self.bar_y_spring.set_target(1.0);
                            return Task::none();
                        }
                        self.bar_spring_ready = false;
                        self.bar_y_spring.snap(0.0);
                        self.bar_y_spring.set_target(1.0);
                        self.bar_margin_top = top;
                        self.refresh_active_icon();
                        let show = show_surface(
                            self.bar_id,
                            Layer::Top,
                            KeyboardInteractivity::None,
                            BAR_SZ,
                            52,
                            (top, 0, 0, 0),
                            true,
                        );
                        Task::batch([show, fetch_all_task(), self.refresh_extras_task()])
                    }
                    "osd" => {
                        let already_open = self.osd_vis && self.osd_id.is_some();
                        self.osd_vis = true;
                        self.osd_seq = self.osd_seq.wrapping_add(1);
                        let seq = self.osd_seq;
                        self.osd.trigger(
                            title.unwrap_or_else(|| "Volume".into()),
                            value,
                            already_open,
                            already_open,
                        );
                        self.osd_cache.clear();
                        let ms = self.ui_cfg.osd_timeout_ms;
                        let timer = Task::perform(tokio::time::sleep(Duration::from_millis(ms)), move |_| {
                            DaemonMsg::OsdTimeout(seq)
                        });
                        if already_open {
                            timer
                        } else {
                            let (id, show) = spawn_overlay(
                                OSD_SZ,
                                Anchor::Top,
                                (0, 0, 0, 0),
                                Layer::Overlay,
                                KeyboardInteractivity::None,
                                true,
                            );
                            self.osd_id = Some(id);
                            Task::batch([show, timer])
                        }
                    }
                    _ => Task::none(),
                },
                Request::UiClose { panel } => {
                    let mut tasks = Vec::new();
                    match panel.as_deref() {
                        None => {
                            if self.launcher_vis { tasks.push(self.hide_launcher()); }
                            if self.hub_vis { tasks.push(self.hide_hub()); }
                            if self.power_vis { tasks.push(self.hide_power()); }
                            if self.pocket_vis { tasks.push(self.hide_pocket()); }
                            if self.mc_vis { tasks.push(self.hide_mc()); }
                            if self.polkit_vis { tasks.push(self.hide_polkit()); }
                            if self.shot_vis { tasks.push(self.hide_shot()); }
                            if self.shot_preview_vis { tasks.push(self.hide_shot_preview()); }
                            if self.clip_vis { tasks.push(self.hide_clipboard()); }
                            if self.wall_vis { tasks.push(self.hide_wallpapers()); }
                            if self.wall_stage_vis { tasks.push(self.hide_wall_stage()); }
                            if self.display_vis { tasks.push(self.hide_display()); }
                            if self.settings_vis { tasks.push(self.hide_settings()); }
                            if self.keybinds_vis { tasks.push(self.hide_keybinds()); }
                            if self.emoji_vis { tasks.push(self.hide_emoji()); }
                            if self.eq_pad_vis { tasks.push(self.hide_eq_pad()); }
                            if self.picker_vis { tasks.push(self.hide_picker()); }
                            if self.switcher_vis { tasks.push(self.hide_switcher()); }
                            if self.wheel_vis { tasks.push(self.hide_wheel()); }
                            if self.stash_vis { tasks.push(self.hide_stash()); }
                            if self.sysmon_vis { tasks.push(self.hide_sysmon()); }
                            if self.welcome_vis { tasks.push(self.hide_welcome()); }
                            if self.osd_vis { tasks.push(self.hide_osd()); }
                            if self.desktop_widgets.edit_mode {
                                self.desktop_widgets.edit_mode = false;
                                self.desktop_widgets.save();
                                tasks.push(self.sync_desktop_widgets_surface());
                            }
                            if self.bar_popup_anim.is_active() {
                                tasks.push(self.handle_view_action(ViewAction::CloseBarPopup));
                            }
                        }
                        Some("launcher") if self.launcher_vis => tasks.push(self.hide_launcher()),
                        Some("control" | "hub" | "phone") if self.hub_vis => tasks.push(self.hide_hub()),
                        Some("powermenu") if self.power_vis => tasks.push(self.hide_power()),
                        Some("pocket" | "pocketphone" | "wibuphone") if self.pocket_vis => {
                            tasks.push(self.hide_pocket())
                        }
                        Some("mc" | "mctablet" | "tablet") if self.mc_vis => tasks.push(self.hide_mc()),
                        Some("dock") if self.dock_vis => tasks.push(self.hide_dock()),
                        Some("notify" | "notifications") if self.notify_vis => tasks.push(self.hide_notify()),
                        Some("polkit") if self.polkit_vis => tasks.push(self.hide_polkit()),
                        Some("screenshot" | "snip" | "region") if self.shot_vis => tasks.push(self.hide_shot()),
                        Some("screenshot-preview") if self.shot_preview_vis => tasks.push(self.hide_shot_preview()),
                        Some("clipboard" | "dock-clipboard") if self.clip_vis => tasks.push(self.hide_clipboard()),
                        Some("wallpapers" | "wallpaper") if self.wall_vis => tasks.push(self.hide_wallpapers()),
                        Some("wall-strip" | "wall-stage" | "wallstage" | "wallstrip") if self.wall_stage_vis => {
                            tasks.push(self.hide_wall_stage())
                        }
                        Some("display" | "displays" | "monitors" | "display-studio") if self.display_vis => {
                            tasks.push(self.hide_display())
                        }
                        Some("settings" | "config") if self.settings_vis => tasks.push(self.hide_settings()),
                        Some("keybinds" | "cheatsheet") if self.keybinds_vis => tasks.push(self.hide_keybinds()),
                        Some("emoji" | "kaomoji") if self.emoji_vis => tasks.push(self.hide_emoji()),
                        Some("eqpad" | "eq-pad") if self.eq_pad_vis => tasks.push(self.hide_eq_pad()),
                        Some("picker" | "color-picker") if self.picker_vis => tasks.push(self.hide_picker()),
                        Some("switcher" | "alt-tab") if self.switcher_vis => tasks.push(self.hide_switcher()),
                        Some("wheel" | "radial" | "quickwheel" | "theme-wheel" | "themes-wheel" | "themewheel") if self.wheel_vis => {
                            tasks.push(self.hide_wheel())
                        }
                        Some("stash" | "scratchpad") if self.stash_vis => {
                            tasks.push(self.hide_stash())
                        }
                        Some("monitor" | "sysmon") if self.sysmon_vis => tasks.push(self.hide_sysmon()),
                        Some("welcome" | "tour") if self.welcome_vis => tasks.push(self.hide_welcome()),
                        Some("hud") if self.hud_vis => tasks.push(self.set_hud_visible(false)),
                        Some("lyrics" | "lyric") if self.lyrics_hud_vis => {
                            tasks.push(self.set_lyrics_hud_visible(false))
                        }
                        Some("desktop" | "desktop-edit") => {
                            self.desktop_widgets.edit_mode = false;
                            self.desktop_widgets.save();
                            tasks.push(self.sync_desktop_widgets_surface());
                        }
                        Some("bar") if self.bar_vis => tasks.push(self.hide_bar()),
                        Some("osd") if self.osd_vis => tasks.push(self.hide_osd()),
                        _ => {}
                    }
                    Task::batch(tasks)
                }
                _ => Task::none(),
        }
    }

    pub(super) fn handle_update_misc(&mut self, message: DaemonMsg) -> Task<DaemonMsg> {
        match message {
            DaemonMsg::OsdTimeout(seq) => {
                if seq == self.osd_seq && self.osd_vis {
                    self.osd.start_close_animation();
                    self.osd_cache.clear();
                }
                Task::none()
            }
            DaemonMsg::FrameTick(now) => self.step_all_animations(now),
            DaemonMsg::FallbackTick => {
                if self.last_frame_step.elapsed() >= Duration::from_millis(65) {
                    self.step_all_animations(Instant::now())
                } else {
                    Task::none()
                }
            }
            DaemonMsg::DockGraceTick => {
                let mut tasks = Vec::new();
                if self.dock_vis && self.dock.has_pending_hide() {
                    let out = self.dock.step_animation(Instant::now());
                    if out.sank_to_hidden {
                        tasks.push(self.sync_dock_input_region(true));
                    }
                }
                if self.bar_has_pending_hide()
                    && let Some(t) = self.bar_peek_leave_at
                    && Instant::now() >= t
                {
                    self.bar_peek_leave_at = None;
                    self.bar_closing = true;
                    self.bar_spring_ready = true;
                    self.bar_y_spring.stiffness = 380.0;
                    self.bar_y_spring.damping = 38.0;
                    self.bar_y_spring.set_target(0.0);
                }
                Task::batch(tasks)
            }
            DaemonMsg::BarEdgeEnter => {
                if self.bar_auto_hidden {
                    self.expand_bar_peek()
                } else {
                    Task::none()
                }
            }
            DaemonMsg::BarEdgeExit => {
                if self.bar_auto_hidden {
                    self.bar_peek_hover = false;
                    if !self.bar_popup_anim.is_active() {
                        self.bar_peek_leave_at = Some(Instant::now() + Duration::from_millis(450));
                    }
                }
                Task::none()
            }
            DaemonMsg::PocketCallTick => {
                if self.pocket_vis && self.pocket.active_call.is_some() {
                    self.redraw_pocket();
                }
                Task::none()
            }
            DaemonMsg::ClickOutside => {
                let mut tasks = Vec::new();
                if self.launcher_vis && !self.launcher.is_closing() {
                    self.launcher.start_close_animation();
                    self.launcher_cache.clear();
                }
                if self.hub_vis && !self.hub.is_closing() {
                    self.hub.start_close_animation();
                    self.hub_cache.clear();
                }
                if self.power_vis && !self.power.is_closing() {
                    self.power.start_close_animation();
                    self.power_cache.clear();
                }
                if self.pocket_vis && !self.pocket.is_closing() {
                    self.pocket.start_close_animation();
                    self.pocket_cache.clear();
                }
                if self.mc_vis && !self.mc.is_closing() {
                    self.mc.start_close_animation(&self.palette);
                    self.mc_cache.clear();
                }
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                if self.dock.popup_anim.is_open_or_opening() {
                    self.dock.close_popup_smooth();
                }
                if self.wall_vis && !self.wall_studio.is_closing() {
                    self.wall_studio.start_close();
                }
                if self.wall_stage_vis && !self.wall_stage.is_closing() {
                    self.wall_stage.start_close();
                }
                if self.display_vis && !self.display_studio.is_closing() {
                    self.display_studio.start_close();
                }
                if self.settings_vis && !self.settings_studio.is_closing() {
                    self.settings_studio.start_close();
                }
                if self.keybinds_vis && !self.keybinds_studio.is_closing() {
                    self.keybinds_studio.start_close();
                }
                if self.emoji_vis && !self.emoji_picker.is_closing() {
                    self.emoji_picker.start_close();
                }
                if self.eq_pad_vis && !self.eq_pad.is_closing() {
                    self.eq_pad.start_close();
                }
                if self.switcher_vis && !self.switcher.is_closing() {
                    self.switcher.start_close();
                }
                if self.wheel_vis && !self.wheel.is_closing() {
                    self.wheel.start_close();
                }
                if self.stash_vis && !self.stash.is_closing() {
                    self.stash.start_close();
                }
                if self.sysmon_vis && !self.sys_monitor.is_closing() {
                    self.sys_monitor.start_close();
                }
                if self.welcome_vis && !self.welcome_tour.is_closing() {
                    self.welcome_tour.start_close();
                }
                tasks.push(self.sync_scrim());
                Task::batch(tasks)
            }
            DaemonMsg::DockClockTick(dt_ms) => {
                if let Some((summary, body)) = self.dock.timer.advance(dt_ms) {
                    Self::send_toast_bg(summary, body);
                }
                Task::none()
            }
            DaemonMsg::ClipLoaded(res) => {
                match res {
                    Ok(entries) => {
                        self.dock.clip_missing = false;
                        self.dock.clip_entries = entries;
                    }
                    Err(()) => {
                        self.dock.clip_missing = true;
                        self.dock.clip_entries.clear();
                    }
                }
                Task::none()
            }
            DaemonMsg::ClipSnapshotLoaded(snap) => {
                self.launcher.clips = snap.items.clone();
                self.clip_studio.set_snapshot(snap);
                if self.launcher_vis && self.launcher.omni_mode() {
                    if self.launcher.is_transitioning() {
                        self.launcher_dirty = true;
                    } else {
                        self.launcher.redraw_screen(&self.palette);
                    }
                }
                Task::none()
            }
            DaemonMsg::TranslateLoaded(q, res) => {
                if self.launcher.query.trim() == q {
                    self.launcher.tr_loading = false;
                    if let Some(translated) = res {
                        self.launcher.tr_cache = Some((q, translated));
                    }
                    if self.launcher_vis {
                        self.launcher.redraw_screen(&self.palette);
                    }
                }
                Task::none()
            }
            DaemonMsg::ClockTick => Task::none(),
            DaemonMsg::ConfigLoaded(cfg) => {
                let mut tasks = Vec::new();
                if self.apply_shell_config(cfg) {
                    tasks.push(self.reposition_dock_surface());
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                tasks.push(self.sync_bar_mode());
                tasks.push(self.reposition_hud_surface());
                tasks.push(self.sync_desktop_widgets_surface());
                Task::batch(tasks)
            }
            DaemonMsg::SmartModeLoaded(m) => {
                let want_hud = m.hud_visible;
                self.modes = m;
                self.set_hud_visible(want_hud)
            }
            DaemonMsg::WallpapersLoaded(snap) => {
                self.wall_studio.set_snapshot(snap.clone());
                self.wall_stage.set_snapshot(snap);
                Task::none()
            }
            DaemonMsg::WallhavenLoaded(res) => {
                self.wall_studio.set_wallhaven(res);
                Task::none()
            }
            DaemonMsg::LyricsLoaded(snap) => {
                self.lyrics = snap;
                Task::none()
            }
            DaemonMsg::LyricsTick => Task::none(),
            DaemonMsg::DesktopVizTick => {
                self.desktop_widgets.step_phase(0.016);
                Task::none()
            }
            _ => Task::none(),
        }
    }
}
