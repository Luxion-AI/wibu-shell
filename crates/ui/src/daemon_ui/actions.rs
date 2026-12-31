use super::*;

impl WibuUiDaemon {
    pub(super) fn refresh_extras_task(&self) -> Task<DaemonMsg> {
        let pref = self.media_player_pref.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || gather_extras_for_player(pref.as_deref()))
                    .await
                    .unwrap_or_default()
            },
            DaemonMsg::ExtrasLoaded,
        )
    }

    pub(super) fn fetch_wave_a_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| {
                    let tray = match rpc(&Request::TrayList) {
                        Ok(Response::Tray(t)) => t,
                        _ => TraySnapshot::default(),
                    };
                    let priv_s = match rpc(&Request::PrivacyStatus) {
                        Ok(Response::Privacy(p)) => p,
                        _ => PrivacySnapshot::default(),
                    };
                    let upd = match rpc(&Request::UpdatesStatus) {
                        Ok(Response::Updates(u)) => u,
                        _ => UpdatesSnapshot::default(),
                    };
                    (tray, priv_s, upd)
                })
                .await
                .unwrap_or_default()
            },
            |(t, p, u)| DaemonMsg::WaveALoaded(t, p, u),
        )
    }

    pub(super) fn sync_tray_icon_cache(&mut self) {
        let active_paths: std::collections::HashSet<&str> = self
            .tray
            .items
            .iter()
            .filter_map(|it| it.icon_path.as_deref())
            .collect();
        self.tray_icons.retain(|k, _| active_paths.contains(k.as_str()));
        for it in &self.tray.items {
            if let Some(path) = &it.icon_path
                && !self.tray_icons.contains_key(path)
            {
                let handle = load_app_icon_handle(path);
                if !matches!(handle, ActiveAppIcon::None) {
                    self.tray_icons.insert(path.clone(), handle);
                }
            }
        }
    }

    pub(super) fn bar_active_top(&self) -> i32 {
        if self.shell_cfg.bar_style == "straight" {
            0
        } else {
            BAR_ACTIVE_TOP
        }
    }

    pub(super) fn fetch_audio_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::AudioStatus) {
                    Ok(Response::AudioStatus(a)) => a,
                    _ => AudioSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::AudioLoaded,
        )
    }

    pub(super) fn fetch_sysctl_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::SysControlStatus) {
                    Ok(Response::SysControlStatus(s)) => s,
                    _ => SystemControlSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::SysControlLoaded,
        )
    }

    pub(super) fn audio_rpc_task(req: Request) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&req) {
                    Ok(Response::AudioStatus(a)) => a,
                    _ => match rpc(&Request::AudioStatus) {
                        Ok(Response::AudioStatus(a)) => a,
                        _ => AudioSnapshot::default(),
                    },
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::AudioLoaded,
        )
    }

    pub(super) fn sysctl_rpc_task(req: Request) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&req) {
                    Ok(Response::SysControlStatus(s)) => s,
                    _ => match rpc(&Request::SysControlStatus) {
                        Ok(Response::SysControlStatus(s)) => s,
                        _ => SystemControlSnapshot::default(),
                    },
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::SysControlLoaded,
        )
    }

    pub(super) fn redraw_hub(&mut self) {
        self.hub.redraw(HubData {
            palette: &self.palette,
            laptop: &self.laptop,
            niri: &self.niri,
            extras: &self.extras,
            audio: &self.audio,
            sysctl: &self.sysctl,
            notifs: &self.notify.snapshot,
        });
    }

    pub(super) fn sync_scrim(&mut self) -> Task<DaemonMsg> {
        let need_scrim = (self.launcher_vis && !self.launcher.is_closing())
            || (self.hub_vis && !self.hub.is_closing())
            || (self.power_vis && !self.power.is_closing())
            || (self.pocket_vis && !self.pocket.is_closing())
            || (self.mc_vis && !self.mc.is_closing());
        self.scrim_anim.set_visible(need_scrim);
        Task::none()
    }

    pub(super) fn redraw_pocket(&mut self) {
        self.pocket.redraw(PocketData {
            palette: &self.palette,
            laptop: &self.laptop,
            extras: &self.extras,
            sysctl: &self.sysctl,
            audio: &self.audio,
            notifs: &self.notify.snapshot,
            shell_cfg: &self.shell_cfg,
            niri: &self.niri,
        });
    }

    pub(super) fn handle_pocket_action(&mut self, act: PocketAction) -> Task<DaemonMsg> {
        match act {
            PocketAction::None => Task::none(),
            PocketAction::ClosePhone => {
                if self.pocket_vis && !self.pocket.is_closing() {
                    self.pocket.start_close_animation();
                    self.pocket_cache.clear();
                }
                self.sync_scrim()
            }
            PocketAction::MediaToggle => self.handle_view_action(ViewAction::MediaToggle),
            PocketAction::MediaPrev => self.handle_view_action(ViewAction::MediaPrev),
            PocketAction::MediaNext => self.handle_view_action(ViewAction::MediaNext),
            PocketAction::SetWifi(enabled) => {
                self.sysctl.wifi_enabled = enabled;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::WifiSetEnabled { enabled })
            }
            PocketAction::WifiScan => Self::sysctl_rpc_task(Request::WifiScan),
            PocketAction::WifiConnect(ssid) => {
                self.sysctl.wifi_ssid = ssid.clone();
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::WifiConnect {
                    ssid,
                    password: None,
                })
            }
            PocketAction::WifiDisconnect => {
                self.sysctl.wifi_ssid.clear();
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::WifiDisconnect)
            }
            PocketAction::SetBt(enabled) => {
                self.sysctl.bt_enabled = enabled;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::BtSetEnabled { enabled })
            }
            PocketAction::BtScan(enabled) => {
                self.sysctl.bt_scanning = enabled;
                if enabled {
                    self.sysctl.bt_enabled = true;
                }
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::BtScan { enabled })
            }
            PocketAction::BtToggleDevice { mac, connect } => {
                if let Some(d) = self.sysctl.bt_devices.iter_mut().find(|d| d.mac == mac) {
                    d.connected = connect;
                }
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::BtToggleDevice { mac, connect })
            }
            PocketAction::SetAirplane(enabled) => {
                self.sysctl.airplane_on = enabled;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::AirplaneSet { enabled })
            }
            PocketAction::SetNightLight(enabled) => {
                let temp = if self.sysctl.night_light_temp >= 6500
                    || self.sysctl.night_light_temp == 0
                {
                    4200
                } else {
                    self.sysctl.night_light_temp
                };
                self.sysctl.night_light_on = enabled;
                self.sysctl.night_light_temp = temp;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::NightLightSet {
                    enabled,
                    temp_k: temp,
                })
            }
            PocketAction::SetCaffeine(enabled) => {
                self.sysctl.caffeine_on = enabled;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::sysctl_rpc_task(Request::CaffeineSet { enabled })
            }
            PocketAction::SetBrightness(pct) => {
                self.laptop.backlight.percent = i64::from(pct);
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetBrightness { percent: pct });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            PocketAction::SetVolume(pct) => {
                self.extras.volume_pct = pct;
                self.extras.volume_muted = pct == 0;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                let pct_str = format!("{pct}%");
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let _ = Command::new("wpctl")
                                .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &pct_str])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            PocketAction::ToggleMute => {
                self.extras.volume_muted = !self.extras.volume_muted;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("wpctl")
                                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            PocketAction::ToggleMicMute => {
                let t = self.handle_view_action(ViewAction::ToggleMic);
                self.audio.source_muted = self.extras.mic_muted;
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                t
            }
            PocketAction::SetPowerMode(mode) => {
                let t = self.handle_view_action(ViewAction::SetPowerMode(mode));
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                t
            }
            PocketAction::SetFanMode(mode) => {
                let t = self.handle_view_action(ViewAction::SetFanMode(mode));
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                t
            }
            PocketAction::ToggleFnLock => {
                let t = self.handle_view_action(ViewAction::ToggleFnLock);
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                t
            }
            PocketAction::ToggleDnd => self.handle_view_action(ViewAction::NotifyToggleDnd),
            PocketAction::DismissNotif(id) => {
                self.handle_view_action(ViewAction::NotifyDismiss(id))
            }
            PocketAction::ClearNotifs => self.handle_view_action(ViewAction::NotifyClear),
            PocketAction::SetThemeMode(mode) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.theme_mode = mode.clone();
                self.apply_shell_config(cfg.clone());
                let preset = self.shell_cfg.theme_preset.clone();
                let custom_colors = if preset == "custom" {
                    Some(self.shell_cfg.custom_palette.clone())
                } else {
                    None
                };
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Task::batch([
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
            PocketAction::SetBarStyle(style) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.bar_style = style;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::SetDockPosition(pos) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.dock_position = pos;
                let moved = self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                let save = Self::save_config_task(cfg);
                if moved {
                    Task::batch([save, self.reposition_dock_surface()])
                } else {
                    save
                }
            }
            PocketAction::ToggleAutoBar => {
                let mut cfg = self.shell_cfg.clone();
                cfg.auto_show_bar = !cfg.auto_show_bar;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::ToggleAutoDock => {
                let mut cfg = self.shell_cfg.clone();
                cfg.auto_show_dock = !cfg.auto_show_dock;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::ToggleClock24h => {
                let mut cfg = self.shell_cfg.clone();
                cfg.clock_24h = !cfg.clock_24h;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::ToggleClockSec => {
                let mut cfg = self.shell_cfg.clone();
                cfg.clock_seconds = !cfg.clock_seconds;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::SetLockStyle(style) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.lock_style = style;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::ToggleDesktopWidgets => {
                let mut cfg = self.shell_cfg.clone();
                cfg.desktop_widgets_enabled = !cfg.desktop_widgets_enabled;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Task::batch([
                    Self::save_config_task(cfg),
                    self.sync_desktop_widgets_surface(),
                ])
            }
            PocketAction::ToggleUpdatesAur => {
                let mut cfg = self.shell_cfg.clone();
                cfg.updates_check_aur = !cfg.updates_check_aur;
                self.apply_shell_config(cfg.clone());
                if self.pocket_vis {
                    self.redraw_pocket();
                }
                Self::save_config_task(cfg)
            }
            PocketAction::TakeScreenshot => {
                let hide = self.hide_pocket();
                let trigger = Task::perform(
                    async {
                        tokio::time::sleep(Duration::from_millis(120)).await;
                    },
                    |()| {
                        DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "screenshot".into(),
                            title: None,
                            value: None,
                        })
                    },
                );
                Task::batch([hide, trigger])
            }
            PocketAction::OpenPanel(panel) => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: panel.into(),
                title: None,
                value: None,
            })),
            PocketAction::ReloadNiri => Task::perform(
                async {
                    let _ = tokio::task::spawn_blocking(|| {
                        let _ = Command::new("niri")
                            .args(["msg", "action", "load-config-file"])
                            .status();
                    })
                    .await;
                },
                |()| DaemonMsg::Noop,
            ),
            PocketAction::LockDesktop => {
                let hide = self.hide_pocket();
                let curtain = self.trigger_power_curtain(crate::PowerAction::Lock, None);
                Task::batch([hide, curtain])
            }
        }
    }

    /// Smoothly closes any competing overlay/popup so two panels never overlap awkwardly.
    pub(super) fn close_competing_overlays(&mut self, keep: &'static str) -> Task<DaemonMsg> {
        let now = Instant::now();
        if keep != "launcher" && self.launcher_vis && !self.launcher.is_closing() {
            self.launcher.start_close_animation();
            self.launcher_cache.clear();
        }
        if keep != "hub" && self.hub_vis && !self.hub.is_closing() {
            self.hub.start_close_animation();
            self.hub_cache.clear();
        }
        if keep != "power" && self.power_vis && !self.power.is_closing() {
            self.power.start_close_animation();
            self.power_cache.clear();
        }
        if keep != "pocket" && self.pocket_vis && !self.pocket.is_closing() {
            self.pocket.start_close_animation();
            self.pocket_cache.clear();
        }
        if keep != "mc" && self.mc_vis && !self.mc.is_closing() {
            self.mc.start_close_animation(&self.palette);
            self.mc_cache.clear();
        }
        if keep != "bar_popup" && self.bar_popup_anim.is_open_or_opening() {
            self.bar_popup_anim.close(now);
        }
        if keep != "dock_popup" && self.dock.popup_anim.is_open_or_opening() {
            self.dock.close_popup_smooth();
        }
        if keep != "clipboard" && self.clip_vis && !self.clip_studio.is_closing() {
            self.clip_studio.start_close();
        }
        if keep != "wallpapers" && self.wall_vis && !self.wall_studio.is_closing() {
            self.wall_studio.start_close();
        }
        if keep != "wall_stage" && self.wall_stage_vis && !self.wall_stage.is_closing() {
            self.wall_stage.start_close();
        }
        if keep != "display" && self.display_vis && !self.display_studio.is_closing() {
            self.display_studio.start_close();
        }
        if keep != "settings" && self.settings_vis && !self.settings_studio.is_closing() {
            self.settings_studio.start_close();
        }
        if keep != "keybinds" && self.keybinds_vis && !self.keybinds_studio.is_closing() {
            self.keybinds_studio.start_close();
        }
        if keep != "emoji" && self.emoji_vis && !self.emoji_picker.is_closing() {
            self.emoji_picker.start_close();
        }
        if keep != "eqpad" && self.eq_pad_vis && !self.eq_pad.is_closing() {
            self.eq_pad.start_close();
        }
        if keep != "switcher" && self.switcher_vis && !self.switcher.is_closing() {
            self.switcher.start_close();
        }
        if keep != "wheel" && self.wheel_vis && !self.wheel.is_closing() {
            self.wheel.start_close();
        }
        if keep != "stash" && self.stash_vis && !self.stash.is_closing() {
            self.stash.start_close();
        }
        if keep != "monitor" && self.sysmon_vis && !self.sys_monitor.is_closing() {
            self.sys_monitor.start_close();
        }
        if keep != "welcome" && self.welcome_vis && !self.welcome_tour.is_closing() {
            self.welcome_tour.start_close();
        }
        if keep != "picker" && self.picker_vis {
            let _ = self.hide_picker();
        }
        self.sync_scrim()
    }

    pub(super) fn fetch_bar_popup_data(&self, target: BarPopup) -> Task<DaemonMsg> {
        match target {
            BarPopup::Notifications => Self::fetch_notifications_task(),
            BarPopup::Media => Task::batch([self.refresh_extras_task(), Self::fetch_audio_task()]),
            BarPopup::Workspaces => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| match rpc(&Request::NiriSnapshot) {
                        Ok(Response::NiriSnapshot(n)) => Some(n),
                        _ => None,
                    })
                    .await
                    .ok()
                    .flatten()
                },
                |opt| match opt {
                    Some(n) => DaemonMsg::NiriLoaded(n),
                    None => DaemonMsg::Noop,
                },
            ),
            BarPopup::Weather => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        refresh_weather_cache_if_stale();
                        gather_extras()
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::ExtrasLoaded,
            ),
            BarPopup::Tray | BarPopup::Privacy | BarPopup::Updates => Self::fetch_wave_a_task(),
            BarPopup::None => Task::none(),
            _ => self.refresh_extras_task(),
        }
    }

    pub(super) fn shrink_bar_to_strip(&mut self) -> Task<DaemonMsg> {
        if self.bar_auto_hidden && !self.bar_peek_hover {
            self.bar_peek_leave_at = Some(Instant::now() + Duration::from_millis(350));
        }
        close_overlay(&mut self.bar_popup_id)
    }

    pub(super) fn expand_bar_for_popup(&mut self) -> Task<DaemonMsg> {
        if self.bar_popup_id.is_some() {
            return Task::none();
        }
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, task) = spawn_overlay(
            (BAR_SZ.0, BAR_POPUP_H.saturating_sub(56)),
            full_anchor,
            (60, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::OnDemand,
            false,
        );
        self.bar_popup_id = Some(id);
        task
    }

    pub(super) fn hide_launcher(&mut self) -> Task<DaemonMsg> {
        self.launcher_vis = false;
        self.launcher_dirty = false;
        self.launcher.frame_pixels = std::sync::Arc::new(Vec::new());
        self.launcher_cache.clear();
        Task::batch([close_overlay(&mut self.launcher_id), self.sync_scrim()])
    }

    pub(super) fn hide_hub(&mut self) -> Task<DaemonMsg> {
        self.hub_vis = false;
        self.hub_dirty = false;
        self.hub.frame_pixels = std::sync::Arc::new(Vec::new());
        self.hub_cache.clear();
        Task::batch([close_overlay(&mut self.hub_id), self.sync_scrim()])
    }

    pub(super) fn hide_power(&mut self) -> Task<DaemonMsg> {
        self.power_vis = false;
        self.power_dirty = false;
        self.power_opened_at = None;
        self.power.frame_pixels = std::sync::Arc::new(Vec::new());
        self.power_cache.clear();
        Task::batch([close_overlay(&mut self.power_id), self.sync_scrim()])
    }

    pub(super) fn hide_pocket(&mut self) -> Task<DaemonMsg> {
        self.pocket_vis = false;
        self.pocket_dirty = false;
        self.pocket.frame_pixels = std::sync::Arc::new(Vec::new());
        self.pocket_cache.clear();
        Task::batch([close_overlay(&mut self.pocket_id), self.sync_scrim()])
    }

    pub(super) fn hide_mc(&mut self) -> Task<DaemonMsg> {
        self.mc_vis = false;
        self.mc.ws_connected = false;
        self.mc_cache.clear();
        Task::batch([close_overlay(&mut self.mc_id), self.sync_scrim()])
    }

    pub(super) fn dock_has_media(&self) -> bool {
        !self.extras.media_title.trim().is_empty()
    }

    pub(super) fn sync_dock_input_region(&mut self, force: bool) -> Task<DaemonMsg> {
        if !self.dock_vis {
            if force || self.dock_last_region != Some((0, 0, 0, 0)) {
                self.dock_last_region = Some((0, 0, 0, 0));
                return Task::done(DaemonMsg::SetInputRegion {
                    id: self.dock_id,
                    callback: empty_region(),
                });
            }
            return Task::none();
        }
        let rect = self.dock.desired_input_rect(self.dock_has_media());
        if !force && self.dock_last_region == Some(rect) {
            return Task::none();
        }
        self.dock_last_region = Some(rect);
        Task::done(DaemonMsg::SetInputRegion {
            id: self.dock_id,
            callback: rect_region(rect.0, rect.1, rect.2, rect.3),
        })
    }

    pub(super) fn hide_dock(&mut self) -> Task<DaemonMsg> {
        self.dock_vis = false;
        self.dock_last_region = Some((0, 0, 0, 0));
        self.dock.close_popup();
        Task::batch([
            Task::done(DaemonMsg::SizeChange {
                id: self.dock_id,
                size: self.dock.position.base_size(),
            }),
            park_surface(self.dock_id, 0, Some((0, 0, 0, 0)), true),
        ])
    }

    pub(super) fn sync_dock_popup_surface(&mut self) -> Task<DaemonMsg> {
        let sz = self.dock.surface_size();
        let has_popup = self.dock.has_popup();
        let kbd = if has_popup {
            KeyboardInteractivity::OnDemand
        } else {
            KeyboardInteractivity::None
        };
        let region_task = self.sync_dock_input_region(true);
        Task::batch([
            Task::done(DaemonMsg::KeyboardInteractivityChange {
                id: self.dock_id,
                keyboard_interactivity: kbd,
            }),
            Task::done(DaemonMsg::SizeChange {
                id: self.dock_id,
                size: sz,
            }),
            region_task,
        ])
    }

    pub(super) fn reposition_dock_surface(&mut self) -> Task<DaemonMsg> {
        let sz = self.dock.surface_size();
        let ez = self.dock.exclusive_zone(self.dock_vis);
        let region_task = self.sync_dock_input_region(true);
        Task::batch([
            Task::done(DaemonMsg::AnchorChange {
                id: self.dock_id,
                anchor: dock_anchor(self.dock.position),
            }),
            Task::done(DaemonMsg::SizeChange {
                id: self.dock_id,
                size: sz,
            }),
            Task::done(DaemonMsg::ExclusiveZoneChange {
                id: self.dock_id,
                zone_size: ez,
            }),
            Task::done(DaemonMsg::MarginChange {
                id: self.dock_id,
                margin: (0, 0, 0, 0),
            }),
            region_task,
        ])
    }

    pub(super) fn fetch_cliphist_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(load_cliphist_sync)
                    .await
                    .unwrap_or(Err(()))
            },
            DaemonMsg::ClipLoaded,
        )
    }

    pub(super) fn send_toast_bg(summary: String, body: String) {
        std::thread::spawn(move || {
            let _ = rpc(&Request::NotifySend {
                app_name: "Wibu-Shell".into(),
                summary,
                body,
                urgency: 1,
                expire_ms: 4200,
            });
        });
    }

    pub(super) fn hide_notify(&mut self) -> Task<DaemonMsg> {
        self.notify_vis = false;
        self.notify_region_h = 0;
        close_overlay(&mut self.notify_id)
    }

    pub(super) fn hide_polkit(&mut self) -> Task<DaemonMsg> {
        self.polkit_vis = false;
        self.polkit.set_prompt(None);
        close_overlay(&mut self.polkit_id)
    }

    pub(super) fn hide_shot(&mut self) -> Task<DaemonMsg> {
        self.shot_vis = false;
        self.shot.clear();
        close_overlay(&mut self.shot_id)
    }

    pub(super) fn hide_clipboard(&mut self) -> Task<DaemonMsg> {
        self.clip_vis = false;
        self.clip_studio.free_thumbs();
        close_overlay(&mut self.clip_id)
    }

    pub(super) fn fetch_clipboard_studio_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::ClipList) {
                    Ok(Response::Clipboard(snap)) => snap,
                    _ => ClipboardSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::ClipSnapshotLoaded,
        )
    }

    pub(super) fn toggle_clipboard_studio(&mut self) -> Task<DaemonMsg> {
        if self.clip_vis {
            if !self.clip_studio.is_closing() {
                self.clip_studio.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("clipboard");
        self.clip_vis = true;
        self.clip_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.clip_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([
            close_others,
            show,
            focus(WidgetId::new(CLIP_SEARCH_ID)),
            Self::fetch_clipboard_studio_task(),
        ])
    }

    pub(super) fn hide_wallpapers(&mut self) -> Task<DaemonMsg> {
        self.wall_vis = false;
        self.wall_studio.free_thumbs();
        close_overlay(&mut self.wall_id)
    }

    pub(super) fn hide_wall_stage(&mut self) -> Task<DaemonMsg> {
        self.wall_stage_vis = false;
        self.wall_stage.free_thumbs();
        close_overlay(&mut self.wall_stage_id)
    }

    pub(super) fn hide_display(&mut self) -> Task<DaemonMsg> {
        self.display_vis = false;
        close_overlay(&mut self.display_id)
    }

    pub(super) fn fetch_display_state_task(ok_msg: Option<String>) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                let res = tokio::task::spawn_blocking(|| match rpc(&Request::DisplayState) {
                    Ok(Response::DisplayState(s)) => Ok(s),
                    Ok(Response::Error { message }) => Err(message),
                    Err(e) => Err(e),
                    _ => Err("Gagal memuat status display".into()),
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
                (res, ok_msg)
            },
            |(res, msg)| DaemonMsg::DisplayStateLoaded(res, msg),
        )
    }

    pub(super) fn toggle_display(&mut self) -> Task<DaemonMsg> {
        if self.display_vis && !self.display_studio.is_closing() {
            self.display_studio.start_close();
            return Task::none();
        }
        let close_others = self.close_competing_overlays("display");
        self.display_vis = true;
        self.display_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.display_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([close_others, show, Self::fetch_display_state_task(None)])
    }

    pub(super) fn toggle_wall_stage(&mut self) -> Task<DaemonMsg> {
        if self.wall_stage_vis && !self.wall_stage.is_closing() {
            self.wall_stage.start_close();
            return Task::none();
        }
        let close_others = self.close_competing_overlays("wall_stage");
        self.wall_stage_vis = true;
        let mut outs: Vec<String> = Vec::new();
        for ws in &self.niri.workspaces {
            if let Some(o) = ws.output.as_deref()
                && !o.is_empty()
                && !outs.iter().any(|x| x == o)
            {
                outs.push(o.to_string());
            }
        }
        self.wall_stage.available_outputs = outs;
        self.wall_stage.start_open(
            &self.shell_cfg.wallpaper_shader,
            self.shell_cfg.wallpaper_duration_ms,
        );
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.wall_stage_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([close_others, show, Self::fetch_wallpapers_task()])
    }

    pub(super) fn fetch_wallpapers_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::WallpaperList) {
                    Ok(Response::Wallpapers(w)) => w,
                    _ => WallpaperStudioSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::WallpapersLoaded,
        )
    }

    pub(super) fn toggle_wallpapers(&mut self) -> Task<DaemonMsg> {
        self.toggle_wallpapers_tab(None)
    }

    pub(super) fn fetch_wallhaven_task(&mut self) -> Task<DaemonMsg> {
        self.wall_studio.wallhaven_busy = true;
        let query = self.wall_studio.wallhaven_query.clone();
        let sort = self.wall_studio.wallhaven_sort.clone();
        let category = self.wall_studio.wallhaven_category.clone();
        let page = self.wall_studio.wallhaven_page.max(1);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&Request::WallhavenSearch {
                    query,
                    sort,
                    category,
                    page,
                }) {
                    Ok(Response::Wallhaven(res)) => res,
                    Ok(Response::Error { message }) => WallhavenSearchResult {
                        error: message,
                        ..Default::default()
                    },
                    _ => WallhavenSearchResult {
                        error: "Daemon tidak merespons Wallhaven".into(),
                        ..Default::default()
                    },
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::WallhavenLoaded,
        )
    }

    pub(super) fn toggle_wallpapers_tab(&mut self, initial_tab: Option<WallStudioTab>) -> Task<DaemonMsg> {
        self.wall_studio.sync_from_config(
            &self.shell_cfg.theme_preset,
            &self.shell_cfg.theme_mode,
            &self.shell_cfg.custom_palette,
        );
        if self.wall_vis {
            if let Some(tab) = initial_tab
                && tab != self.wall_studio.tab
            {
                self.wall_studio.tab = tab;
                self.wall_studio.status_override = None;
                let mut tasks = Vec::new();
                if tab == WallStudioTab::Wallhaven {
                    tasks.push(focus(WidgetId::new(WALLHAVEN_SEARCH_ID)));
                    if self.wall_studio.wallhaven.items.is_empty() {
                        tasks.push(self.fetch_wallhaven_task());
                    }
                }
                return Task::batch(tasks);
            }
            if !self.wall_studio.is_closing() {
                self.wall_studio.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("wallpapers");
        self.wall_vis = true;
        if let Some(tab) = initial_tab {
            self.wall_studio.tab = tab;
        }
        self.wall_studio.status_override = None;
        self.wall_studio.busy = true;
        self.wall_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.wall_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::OnDemand,
            false,
        );
        let mut tasks = vec![close_others, show, Self::fetch_wallpapers_task()];
        if self.wall_studio.tab == WallStudioTab::Wallhaven {
            tasks.push(focus(WidgetId::new(WALLHAVEN_SEARCH_ID)));
            if self.wall_studio.wallhaven.items.is_empty() {
                tasks.push(self.fetch_wallhaven_task());
            }
        }
        Task::batch(tasks)
    }

    pub(super) fn current_media_pos_ms(&self) -> i64 {
        let base = (self.extras.media_pos_secs as i64) * 1000;
        let drift = if self.extras.media_playing {
            self.media_pos_at.elapsed().as_millis().min(4500) as i64
        } else {
            0
        };
        (base + drift + i64::from(self.lyrics.offset_ms)).max(0)
    }

    pub(super) fn maybe_fetch_lyrics(&mut self, force: bool) -> Task<DaemonMsg> {
        let title = self.extras.media_title.trim().to_string();
        let artist = self.extras.media_artist.trim().to_string();
        if title.is_empty() {
            self.lyrics_track_key.clear();
            self.lyrics = LyricsSnapshot::default();
            return Task::none();
        }
        let key = format!("{artist}||{title}");
        if !force && key == self.lyrics_track_key {
            return Task::none();
        }
        self.lyrics_track_key = key;
        self.lyrics.artist = artist.clone();
        self.lyrics.title = title.clone();
        self.lyrics.state = "loading".into();
        let duration_secs = self.extras.media_len_secs;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&Request::LyricsFetch {
                    artist,
                    title,
                    album: String::new(),
                    duration_secs,
                    force,
                }) {
                    Ok(Response::Lyrics(snap)) => snap,
                    _ => LyricsSnapshot {
                        state: "not_found".into(),
                        ..Default::default()
                    },
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::LyricsLoaded,
        )
    }

    pub(super) fn set_lyrics_hud_visible(&mut self, visible: bool) -> Task<DaemonMsg> {
        if visible == self.lyrics_hud_vis {
            return Task::none();
        }
        self.lyrics_hud_vis = visible;
        if visible {
            let (id, show) = spawn_overlay(
                LYRICS_HUD_SZ,
                Anchor::Bottom,
                (0, 0, 24, 0),
                Layer::Top,
                KeyboardInteractivity::None,
                true,
            );
            self.lyrics_hud_id = Some(id);
            let lyr = self.maybe_fetch_lyrics(false);
            Task::batch([show, self.refresh_extras_task(), lyr])
        } else {
            close_overlay(&mut self.lyrics_hud_id)
        }
    }

    pub(super) fn active_workspace_has_windows(&self) -> bool {
        let active_ws_id = self
            .niri
            .workspaces
            .iter()
            .find(|w| w.is_focused || w.is_active)
            .map(|w| w.id);
        match active_ws_id {
            Some(ws_id) => self
                .niri
                .windows
                .iter()
                .any(|win| win.workspace_id == Some(ws_id)),
            None => !self.niri.windows.is_empty(),
        }
    }

    pub(super) fn sync_desktop_widgets_surface(&mut self) -> Task<DaemonMsg> {
        let want_edit = self.desktop_widgets.edit_mode;
        let want_vis = want_edit
            || (self.shell_cfg.desktop_widgets_enabled
                && (!self.shell_cfg.desktop_auto_suspend || !self.active_workspace_has_windows()));

        if !want_vis {
            self.desktop_vis = false;
            self.desktop_edit_layer = false;
            return close_overlay(&mut self.desktop_id);
        }

        let target_layer = if want_edit {
            Layer::Overlay
        } else {
            Layer::Bottom
        };
        let target_kbd = if want_edit {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::OnDemand
        };

        if !self.desktop_vis || self.desktop_id.is_none() {
            self.desktop_vis = true;
            self.desktop_edit_layer = want_edit;
            let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
            let (id, spawn) = spawn_overlay(
                DESKTOP_SZ,
                full_anchor,
                (0, 0, 0, 0),
                target_layer,
                target_kbd,
                false,
            );
            self.desktop_id = Some(id);
            let mut tasks = vec![spawn];
            if self.desktop_widgets.is_enabled(WidgetKind::Lyrics) {
                tasks.push(self.maybe_fetch_lyrics(false));
            }
            return Task::batch(tasks);
        }

        if self.desktop_edit_layer != want_edit {
            self.desktop_edit_layer = want_edit;
            if let Some(id) = self.desktop_id {
                return Task::batch([
                    Task::done(DaemonMsg::LayerChange {
                        id,
                        layer: target_layer,
                    }),
                    Task::done(DaemonMsg::KeyboardInteractivityChange {
                        id,
                        keyboard_interactivity: target_kbd,
                    }),
                ]);
            }
        }
        Task::none()
    }

    pub(super) fn hide_settings(&mut self) -> Task<DaemonMsg> {
        self.settings_vis = false;
        close_overlay(&mut self.settings_id)
    }

    pub(super) fn hide_keybinds(&mut self) -> Task<DaemonMsg> {
        self.keybinds_vis = false;
        close_overlay(&mut self.keybinds_id)
    }

    pub(super) fn toggle_keybinds(&mut self) -> Task<DaemonMsg> {
        if self.keybinds_vis {
            if !self.keybinds_studio.is_closing() {
                self.keybinds_studio.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("keybinds");
        self.keybinds_vis = true;
        self.keybinds_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.keybinds_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([close_others, show, focus(WidgetId::new(KEYBINDS_SEARCH_ID))])
    }

    pub(super) fn hide_emoji(&mut self) -> Task<DaemonMsg> {
        self.emoji_vis = false;
        close_overlay(&mut self.emoji_id)
    }

    pub(super) fn hide_eq_pad(&mut self) -> Task<DaemonMsg> {
        self.eq_pad_vis = false;
        self.eq_pad.gamepad_connected = false;
        self.gamepad.disconnect();
        close_overlay(&mut self.eq_pad_id)
    }

    pub(super) fn hide_picker(&mut self) -> Task<DaemonMsg> {
        self.picker_vis = false;
        self.color_picker = None;
        close_overlay(&mut self.picker_id)
    }

    pub(super) fn open_picker(&mut self) -> Task<DaemonMsg> {
        if self.picker_vis {
            return self.hide_picker();
        }
        let close_others = self.close_competing_overlays("picker");
        Task::batch([
            close_others,
            Task::perform(
                async {
                    tokio::task::spawn_blocking(capture_focused_monitor)
                        .await
                        .ok()
                        .flatten()
                },
                DaemonMsg::PickerCaptured,
            ),
        ])
    }

    pub(super) fn hide_stash(&mut self) -> Task<DaemonMsg> {
        self.stash_vis = false;
        close_overlay(&mut self.stash_id)
    }

    pub(super) fn toggle_stash(&mut self) -> Task<DaemonMsg> {
        if self.stash_vis && !self.stash.is_closing() {
            self.stash.start_close();
            return Task::none();
        }
        let close_others = self.close_competing_overlays("stash");
        self.stash.prune_closed_windows(&self.niri);
        self.stash_vis = true;
        self.stash.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.stash_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        let refresh = Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::NiriSnapshot) {
                    Ok(Response::NiriSnapshot(n)) => Some(n),
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            },
            |opt| match opt {
                Some(n) => DaemonMsg::NiriLoaded(n),
                None => DaemonMsg::Noop,
            },
        );
        Task::batch([close_others, show, refresh])
    }

    pub(super) fn hide_wheel(&mut self) -> Task<DaemonMsg> {
        self.wheel_vis = false;
        close_overlay(&mut self.wheel_id)
    }

    pub(super) fn toggle_wheel_mode(&mut self, mode: WheelMode) -> Task<DaemonMsg> {
        if self.wheel_vis && !self.wheel.is_closing() {
            if self.wheel.mode == mode {
                self.wheel.start_close();
            } else {
                self.wheel.set_mode(mode, &self.palette.theme_preset);
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("wheel");
        self.wheel_vis = true;
        self.wheel.start_open_mode(mode, &self.palette.theme_preset);
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.wheel_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([close_others, show])
    }

    pub(super) fn hide_switcher(&mut self) -> Task<DaemonMsg> {
        self.switcher_vis = false;
        close_overlay(&mut self.switcher_id)
    }

    pub(super) fn toggle_switcher(&mut self, prev: bool) -> Task<DaemonMsg> {
        if self.switcher_vis && !self.switcher.is_closing() {
            self.switcher.step(if prev { -1 } else { 1 });
            return Task::none();
        }
        let close_others = self.close_competing_overlays("switcher");
        self.switcher
            .sync_windows(&self.niri, &self.window_mru, &self.launcher.apps, true);
        if prev && self.switcher.entries.len() > 1 {
            self.switcher.selected = self.switcher.entries.len() - 1;
        }
        self.switcher_vis = true;
        self.switcher.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.switcher_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        let refresh_niri = Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::NiriSnapshot) {
                    Ok(Response::NiriSnapshot(n)) => Some(n),
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            },
            |opt| match opt {
                Some(n) => DaemonMsg::NiriLoaded(n),
                None => DaemonMsg::Noop,
            },
        );
        Task::batch([close_others, show, refresh_niri])
    }

    pub(super) fn hide_sysmon(&mut self) -> Task<DaemonMsg> {
        self.sysmon_vis = false;
        close_overlay(&mut self.sysmon_id)
    }

    pub(super) fn hide_welcome(&mut self) -> Task<DaemonMsg> {
        self.welcome_vis = false;
        close_overlay(&mut self.welcome_id)
    }

    pub(super) fn toggle_welcome(&mut self) -> Task<DaemonMsg> {
        if self.welcome_vis {
            if !self.welcome_tour.is_closing() {
                self.welcome_tour.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("welcome");
        self.welcome_vis = true;
        self.welcome_tour.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.welcome_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([close_others, show])
    }

    pub(super) fn toggle_sysmon(&mut self) -> Task<DaemonMsg> {
        if self.sysmon_vis {
            if !self.sys_monitor.is_closing() {
                self.sys_monitor.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("monitor");
        self.sysmon_vis = true;
        self.sys_monitor.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.sysmon_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([close_others, show, Self::fetch_sysmon_task()])
    }

    pub(super) fn fetch_sysmon_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::SysMonitorStatus) {
                    Ok(Response::SysMonitor(s)) => Some(s),
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            },
            |opt| match opt {
                Some(s) => DaemonMsg::SysMonLoaded(s),
                None => DaemonMsg::Noop,
            },
        )
    }

    pub(super) fn fetch_outputs_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::NiriOutputs) {
                    Ok(Response::NiriOutputs { outputs }) => Ok(outputs),
                    Ok(Response::Error { message }) => Err(message),
                    Err(e) => Err(e),
                    _ => Err("Respons Niri outputs tidak valid".into()),
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            },
            |res| DaemonMsg::OutputsLoaded(res, None),
        )
    }

    pub(super) fn record_window_mru(&mut self) {
        self.window_mru
            .retain(|id| self.niri.windows.iter().any(|w| w.id == *id));
        if let Some(foc) = self.niri.windows.iter().find(|w| w.is_focused) {
            self.window_mru.retain(|&id| id != foc.id);
            self.window_mru.insert(0, foc.id);
        }
    }

    pub(super) fn toggle_eq_pad(&mut self) -> Task<DaemonMsg> {
        if self.eq_pad_vis {
            if !self.eq_pad.is_closing() {
                self.eq_pad.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("eqpad");
        self.eq_pad_vis = true;
        self.eq_pad.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.eq_pad_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([close_others, show, Self::fetch_audio_task(), self.refresh_extras_task()])
    }

    pub(super) fn hide_transition(&mut self) -> Task<DaemonMsg> {
        self.transition_vis = false;
        close_overlay(&mut self.transition_id)
    }

    pub(super) fn trigger_wallpaper_cine(&mut self, wall_label: &str) -> Task<DaemonMsg> {
        if self.transition_fx.is_power_curtain() {
            return Task::none();
        }
        let clean_name = std::path::Path::new(wall_label)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if wall_label.is_empty() {
                    "Wallpaper".into()
                } else {
                    wall_label.to_string()
                }
            });
        let shader_lbl = shader_cinema_label(&self.shell_cfg.wallpaper_shader).to_string();
        if !self.transition_fx.trigger_wallpaper_cine(
            clean_name,
            shader_lbl,
            self.shell_cfg.wallpaper_duration_ms,
        ) {
            return Task::none();
        }
        if self.transition_vis && self.transition_id.is_some() {
            return Task::none();
        }
        self.transition_vis = true;
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            TRANSITION_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::None,
            true,
        );
        self.transition_id = Some(id);
        show
    }

    pub(super) fn trigger_transition(&mut self, style_override: Option<&str>) -> Task<DaemonMsg> {
        if self.transition_fx.is_power_curtain() {
            return Task::none();
        }
        let style_str = style_override.unwrap_or(&self.shell_cfg.transition_style);
        let style = TransitionStyle::from_str_lossy(style_str);
        if !self.transition_fx.trigger(style) {
            return Task::none();
        }
        if self.transition_vis && self.transition_id.is_some() {
            return Task::none();
        }
        self.transition_vis = true;
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let (id, show) = spawn_overlay(
            TRANSITION_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::None,
            true,
        );
        self.transition_id = Some(id);
        show
    }

    pub(super) fn trigger_session_reveal(&mut self) -> Task<DaemonMsg> {
        let style = TransitionStyle::from_str_lossy(&self.shell_cfg.transition_style);
        if !self.transition_fx.trigger_session_reveal(style) {
            return Task::none();
        }
        self.transition_vis = true;
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        replace_overlay(
            &mut self.transition_id,
            TRANSITION_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::None,
            true,
        )
    }

    pub(super) fn trigger_power_curtain(
        &mut self,
        action: crate::PowerAction,
        lock_style: Option<String>,
    ) -> Task<DaemonMsg> {
        if matches!(action, crate::PowerAction::Monitor) {
            run_power_action(action);
            return Task::none();
        }
        let kind = match action {
            crate::PowerAction::Shutdown => PowerCurtainKind::Shutdown,
            crate::PowerAction::Reboot => PowerCurtainKind::Reboot,
            crate::PowerAction::Firmware => PowerCurtainKind::Firmware,
            crate::PowerAction::Sleep => PowerCurtainKind::Sleep,
            crate::PowerAction::Hibernate => PowerCurtainKind::Hibernate,
            crate::PowerAction::Lock => PowerCurtainKind::Lock,
            crate::PowerAction::Logout => PowerCurtainKind::Logout,
            crate::PowerAction::Monitor => return Task::none(),
        };
        let style = TransitionStyle::from_str_lossy(&self.shell_cfg.transition_style);
        let close_others = self.close_competing_overlays("transition");
        self.transition_fx
            .trigger_power_curtain(kind, style, lock_style);
        self.transition_vis = true;
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.transition_id,
            TRANSITION_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::None,
            false,
        );
        Task::batch([close_others, show])
    }

    pub(super) fn toggle_emoji(&mut self) -> Task<DaemonMsg> {
        if self.emoji_vis {
            if !self.emoji_picker.is_closing() {
                self.emoji_picker.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("emoji");
        self.emoji_vis = true;
        self.emoji_picker.auto_paste = self.shell_cfg.clip_auto_paste;
        self.emoji_picker.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.emoji_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::Exclusive,
            false,
        );
        Task::batch([close_others, show, focus(WidgetId::new(EMOJI_SEARCH_ID))])
    }

    pub(super) fn open_dock_files_popup(&mut self, tab: FilesTab) -> Task<DaemonMsg> {
        self.dock.files_tab = tab;
        self.dock.refresh_quick_files();
        let mut tasks = vec![self.close_competing_overlays("dock_popup")];
        if !self.dock_vis {
            self.dock_vis = true;
            self.dock.rebuild_items(&self.launcher.apps, &self.niri);
            self.dock.set_popup(DockPopup::Files);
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
            self.dock.set_popup(DockPopup::Files);
            tasks.push(self.sync_dock_popup_surface());
        }
        Task::batch(tasks)
    }

    pub(super) fn fetch_config_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::ConfigGet) {
                    Ok(Response::Config(c)) => c,
                    _ => ShellConfig::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::ConfigLoaded,
        )
    }

    pub(super) fn save_config_task(cfg: ShellConfig) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || match rpc(&Request::ConfigSave(cfg.clone())) {
                    Ok(Response::Config(saved)) => saved,
                    _ => cfg,
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::ConfigLoaded,
        )
    }

    pub(super) fn fetch_smart_modes_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::SmartModeStatus) {
                    Ok(Response::SmartMode(m)) => m,
                    _ => SmartModeSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::SmartModeLoaded,
        )
    }

    pub(super) fn set_smart_mode_task(
        cinema: Option<bool>,
        game: Option<bool>,
        hud: Option<bool>,
    ) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    match rpc(&Request::SmartModeSet { cinema, game, hud }) {
                        Ok(Response::SmartMode(m)) => m,
                        _ => SmartModeSnapshot::default(),
                    }
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::SmartModeLoaded,
        )
    }

    pub(super) fn toggle_settings(&mut self) -> Task<DaemonMsg> {
        if self.settings_vis {
            if !self.settings_studio.is_closing() {
                self.settings_studio.start_close();
            }
            return Task::none();
        }
        let close_others = self.close_competing_overlays("settings");
        self.settings_vis = true;
        self.settings_studio.config = self.shell_cfg.clone();
        self.settings_studio.start_open();
        let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
        let show = replace_overlay(
            &mut self.settings_id,
            SCRIM_SZ,
            full_anchor,
            (0, 0, 0, 0),
            Layer::Overlay,
            KeyboardInteractivity::OnDemand,
            false,
        );
        Task::batch([
            close_others,
            show,
            Self::fetch_config_task(),
            Self::fetch_smart_modes_task(),
        ])
    }

    pub(super) fn set_hud_visible(&mut self, visible: bool) -> Task<DaemonMsg> {
        if visible == self.hud_vis && !self.hud_edit.edit_mode {
            return Task::none();
        }
        self.hud_vis = visible;
        if visible {
            self.hud_edit.edit_mode = false;
            self.hud_edit.end_drag();
            let (hx, hy) = resolve_hud_pos(self.shell_cfg.hud_x, self.shell_cfg.hud_y);
            self.hud_edit.x = hx;
            self.hud_edit.y = hy;
            let close_old = close_overlay(&mut self.hud_id);
            let (id, show) = spawn_overlay(
                HUD_SZ,
                Anchor::Top | Anchor::Left,
                (hy, 0, 0, hx),
                Layer::Overlay,
                KeyboardInteractivity::None,
                true,
            );
            self.hud_id = Some(id);
            Task::batch([close_old, show, self.refresh_extras_task(), Self::fetch_smart_modes_task()])
        } else {
            self.hud_edit.edit_mode = false;
            self.hud_edit.end_drag();
            close_overlay(&mut self.hud_id)
        }
    }

    pub(super) fn reposition_hud_surface(&mut self) -> Task<DaemonMsg> {
        if !self.hud_vis || self.hud_edit.edit_mode {
            return Task::none();
        }
        let Some(id) = self.hud_id else {
            return Task::none();
        };
        let (hx, hy) = resolve_hud_pos(self.shell_cfg.hud_x, self.shell_cfg.hud_y);
        self.hud_edit.x = hx;
        self.hud_edit.y = hy;
        Task::done(DaemonMsg::MarginChange {
            id,
            margin: (hy, 0, 0, hx),
        })
    }

    pub(super) fn set_hud_edit_mode(&mut self, enable: bool) -> Task<DaemonMsg> {
        if enable {
            let close_others = self.close_competing_overlays("hud_move");
            let close_old = close_overlay(&mut self.hud_id);
            let (hx, hy) = resolve_hud_pos(self.shell_cfg.hud_x, self.shell_cfg.hud_y);
            self.hud_edit.x = hx;
            self.hud_edit.y = hy;
            self.hud_edit.edit_mode = true;
            self.hud_edit.end_drag();
            self.hud_vis = true;
            let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
            let show = replace_overlay(
                &mut self.hud_id,
                SCRIM_SZ,
                full_anchor,
                (0, 0, 0, 0),
                Layer::Overlay,
                KeyboardInteractivity::OnDemand,
                false,
            );
            Task::batch([close_others, close_old, show, self.refresh_extras_task()])
        } else {
            self.hud_edit.edit_mode = false;
            self.hud_edit.end_drag();
            let mut cfg = self.shell_cfg.clone();
            cfg.hud_x = self.hud_edit.x;
            cfg.hud_y = self.hud_edit.y;
            self.apply_shell_config(cfg.clone());
            let save = Self::save_config_task(cfg);
            let show_ct = self.set_hud_visible(true);
            Task::batch([save, show_ct])
        }
    }

    pub(super) fn apply_shell_config(&mut self, cfg: ShellConfig) -> bool {
        self.ui_cfg.depth_effect = cfg.depth_effect.clone();
        self.ui_cfg.osd_timeout_ms = cfg.osd_timeout_ms;
        self.ui_cfg.auto_show_bar = cfg.auto_show_bar;
        self.ui_cfg.auto_show_dock = cfg.auto_show_dock;
        self.ui_cfg.dock_position = cfg.dock_position.clone();
        self.ui_cfg.bar_style = cfg.bar_style.clone();
        self.ui_cfg.bar_show_updates = cfg.bar_show_updates;
        self.ui_cfg.bar_show_kb_layout = cfg.bar_show_kb_layout;
        self.ui_cfg.updates_check_aur = cfg.updates_check_aur;
        let pos_changed = self
            .dock
            .set_position(DockPosition::from_str_lossy(&cfg.dock_position));
        self.clip_studio.auto_paste = cfg.clip_auto_paste;
        self.wall_studio.sync_from_config(
            &cfg.theme_preset,
            &cfg.theme_mode,
            &cfg.custom_palette,
        );
        self.wall_studio
            .sync_transition(&cfg.wallpaper_shader, cfg.wallpaper_duration_ms);
        self.wall_stage
            .sync_transition(&cfg.wallpaper_shader, cfg.wallpaper_duration_ms);
        self.bar_popup_anim.set_reduced_motion(cfg.reduced_motion);
        self.dock.popup_anim.set_reduced_motion(cfg.reduced_motion);
        self.transition_fx.reduced_motion = cfg.reduced_motion;
        self.wall_stage.reduced_motion = cfg.reduced_motion;
        self.settings_studio.config = cfg.clone();
        self.hud_edit.sync_from_config(cfg.hud_x, cfg.hud_y);
        self.shell_cfg = cfg;
        pos_changed
    }

    pub(super) fn hide_shot_preview(&mut self) -> Task<DaemonMsg> {
        self.shot_preview_vis = false;
        self.shot_preview.hide_instant();
        close_overlay(&mut self.shot_preview_id)
    }

    pub(super) fn run_shot_action(&mut self, action: ShotAction) -> Task<DaemonMsg> {
        let Some((cap, px, py, pw, ph, geom)) = self.shot.selection_crop_args() else {
            return Task::none();
        };
        let hide = self.hide_shot();
        let exec = Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    execute_shot_action(action, cap, px, py, pw, ph, geom)
                })
                .await
                .unwrap_or(ShotExecResult {
                    show_preview: false,
                    saved: false,
                    preview_path: None,
                    preview_handle: None,
                    width: pw,
                    height: ph,
                })
            },
            DaemonMsg::ShotActionDone,
        );
        Task::batch([hide, exec])
    }

    pub(super) fn fetch_notifications_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::NotifyList) {
                    Ok(Response::Notifications(s)) => s,
                    _ => NotificationSnapshot::default(),
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::NotificationsLoaded,
        )
    }

    pub(super) fn fetch_polkit_task() -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| match rpc(&Request::PolkitStatus) {
                    Ok(Response::PolkitStatus { prompt }) => prompt,
                    _ => None,
                })
                .await
                .ok()
                .flatten()
            },
            DaemonMsg::PolkitLoaded,
        )
    }

    pub(super) fn spawn_mc_job(job: Job) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job.run())
                    .await
                    .unwrap_or_else(|e| JobResult::Done(Err(e.to_string()), crate::ptero::Refresh::None))
            },
            DaemonMsg::McJobDone,
        )
    }

    pub(super) fn run_mc_outcome(&mut self, out: McOutcome) -> Task<DaemonMsg> {
        match out {
            McOutcome::None => Task::none(),
            McOutcome::RunJob(j) => Self::spawn_mc_job(j),
            McOutcome::RunJobs(js) => Task::batch(js.into_iter().map(Self::spawn_mc_job)),
            McOutcome::ScrollConsoleBottom => McTabletState::scroll_console_to_bottom(),
        }
    }

    pub(super) fn hide_osd(&mut self) -> Task<DaemonMsg> {
        self.osd_vis = false;
        self.osd_cache.clear();
        close_overlay(&mut self.osd_id)
    }

    pub(super) fn refresh_active_icon(&mut self) {
        let Some(app_id) = self
            .niri
            .windows
            .iter()
            .find(|w| w.is_focused)
            .and_then(|w| w.app_id.as_deref())
            .map(str::to_string)
        else {
            self.active_icon = ActiveAppIcon::None;
            return;
        };
        if let Some(cached) = self.active_icon_cache.get(&app_id) {
            self.active_icon = cached.clone();
            return;
        }
        let icon = match_app_icon_path(&self.launcher.apps, &app_id)
            .map(|p| load_app_icon_handle(&p))
            .unwrap_or(ActiveAppIcon::None);
        if !matches!(icon, ActiveAppIcon::None) {
            if self.active_icon_cache.len() >= 64 {
                self.active_icon_cache.clear();
            }
            self.active_icon_cache.insert(app_id, icon.clone());
        }
        self.active_icon = icon;
    }

    pub(super) fn hide_bar(&mut self) -> Task<DaemonMsg> {
        self.bar_vis = false;
        self.bar_popup_anim.close_instant();
        self.bar_closing = false;
        self.bar_spring_ready = false;
        self.bar_peek_hover = false;
        self.bar_peek_leave_at = None;
        self.bar_y_spring.snap(0.0);
        self.bar_margin_top = BAR_HIDDEN_TOP;
        Task::batch([
            close_overlay(&mut self.bar_popup_id),
            park_surface(self.bar_id, 0, Some((BAR_HIDDEN_TOP, 0, 0, 0)), true),
        ])
    }

    pub(super) fn bar_has_pending_hide(&self) -> bool {
        self.bar_auto_hidden
            && !self.bar_peek_hover
            && !self.bar_popup_anim.is_active()
            && self.bar_peek_leave_at.is_some()
    }

    pub(super) fn focused_wants_bar_hide(&self) -> bool {
        self.niri
            .windows
            .iter()
            .find(|w| w.is_focused)
            .is_some_and(|w| w.should_auto_hide_bar())
    }

    /// Shrinks the hidden top bar into a 3px invisible top-edge hover sensor on `Layer::Overlay`
    /// with `exclusive_zone = 0` so fullscreen games get 100% of the monitor without resizing on peek.
    pub(super) fn park_bar_edge_sensor(&mut self) -> Task<DaemonMsg> {
        self.bar_closing = false;
        self.bar_spring_ready = true;
        self.bar_y_spring.snap(0.0);
        self.bar_margin_top = 0;
        Task::batch([
            Task::done(DaemonMsg::LayerChange {
                id: self.bar_id,
                layer: Layer::Overlay,
            }),
            Task::done(DaemonMsg::ExclusiveZoneChange {
                id: self.bar_id,
                zone_size: 0,
            }),
            Task::done(DaemonMsg::MarginChange {
                id: self.bar_id,
                margin: (0, 0, 0, 0),
            }),
            Task::done(DaemonMsg::SetInputRegion {
                id: self.bar_id,
                callback: top_region(BAR_SZ.0 as i32, 3),
            }),
        ])
    }

    pub(super) fn expand_bar_peek(&mut self) -> Task<DaemonMsg> {
        self.bar_peek_hover = true;
        self.bar_peek_leave_at = None;
        self.bar_closing = false;
        self.bar_spring_ready = true;
        self.bar_y_spring.stiffness = 320.0;
        self.bar_y_spring.damping = 28.0;
        self.bar_y_spring.set_target(1.0);
        self.bar_margin_top = 0;
        Task::batch([
            Task::done(DaemonMsg::LayerChange {
                id: self.bar_id,
                layer: Layer::Overlay,
            }),
            Task::done(DaemonMsg::SizeChange {
                id: self.bar_id,
                size: BAR_SZ,
            }),
            Task::done(DaemonMsg::ExclusiveZoneChange {
                id: self.bar_id,
                zone_size: 0,
            }),
            Task::done(DaemonMsg::MarginChange {
                id: self.bar_id,
                margin: (0, 0, 0, 0),
            }),
            Task::done(DaemonMsg::SetInputRegion {
                id: self.bar_id,
                callback: full_region(BAR_SZ.0 as i32, BAR_SZ.1 as i32),
            }),
        ])
    }

    /// Automatically hides the top bar (yielding `exclusive_zone = 0`) when a game or video
    /// fills the screen — or when `bar_auto_hide` is enabled — and restores it seamlessly on exit.
    pub(super) fn sync_bar_mode(&mut self) -> Task<DaemonMsg> {
        let want_auto_hide = self.shell_cfg.bar_auto_hide || self.focused_wants_bar_hide();
        if want_auto_hide && !self.bar_auto_hidden {
            if !self.bar_vis {
                return Task::none();
            }
            self.bar_auto_hidden = true;
            self.bar_peek_hover = false;
            self.bar_peek_leave_at = None;
            self.bar_popup_anim.close_instant();
            self.bar_closing = true;
            self.bar_spring_ready = true;
            self.bar_y_spring.stiffness = 380.0;
            self.bar_y_spring.damping = 38.0;
            self.bar_y_spring.set_target(0.0);
            self.bar_margin_top = 0;
            return Task::batch([
                close_overlay(&mut self.bar_popup_id),
                Task::done(DaemonMsg::LayerChange {
                    id: self.bar_id,
                    layer: Layer::Overlay,
                }),
                Task::done(DaemonMsg::ExclusiveZoneChange {
                    id: self.bar_id,
                    zone_size: 0,
                }),
                Task::done(DaemonMsg::MarginChange {
                    id: self.bar_id,
                    margin: (0, 0, 0, 0),
                }),
            ]);
        }
        if !want_auto_hide && self.bar_auto_hidden {
            self.bar_auto_hidden = false;
            self.bar_peek_hover = false;
            self.bar_peek_leave_at = None;
            self.bar_closing = false;
            self.bar_spring_ready = true;
            self.bar_y_spring.stiffness = 290.0;
            self.bar_y_spring.damping = 25.0;
            self.bar_y_spring.set_target(1.0);
            let top = self.bar_active_top();
            self.bar_margin_top = top;
            self.bar_vis = true;
            self.refresh_active_icon();
            return show_surface(
                self.bar_id,
                Layer::Top,
                KeyboardInteractivity::None,
                BAR_SZ,
                52,
                (top, 0, 0, 0),
                true,
            );
        }
        Task::none()
    }

    pub(super) fn launch_app_async(id: String) -> Task<DaemonMsg> {
        Task::perform(
            async move {
                let _ = tokio::task::spawn_blocking(move || rpc(&Request::LauncherLaunch { id })).await;
            },
            |()| DaemonMsg::Noop,
        )
    }

    pub(super) fn execute_omni_action(&mut self, act: OmniAction) -> Task<DaemonMsg> {
        self.launcher.start_close_animation();
        self.launcher_cache.clear();
        let scrim = self.sync_scrim();
        let extra = match act {
            OmniAction::CopyAndPaste(txt) => Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        copy_text_to_clipboard(&txt);
                        spawn_delayed_auto_paste();
                    })
                    .await;
                },
                |()| DaemonMsg::Noop,
            ),
            OmniAction::CopyOnly(txt) => Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        copy_text_to_clipboard(&txt);
                    })
                    .await;
                },
                |()| DaemonMsg::Noop,
            ),
            OmniAction::CopyClipId(id) => Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = rpc(&Request::ClipCopy { id });
                        spawn_delayed_auto_paste();
                    })
                    .await;
                },
                |()| DaemonMsg::Noop,
            ),
            OmniAction::FocusWindow(id) => self.handle_view_action(ViewAction::FocusWindow(id)),
            OmniAction::OpenUrl(url) => {
                let _ = Command::new("xdg-open").arg(url).spawn();
                Task::none()
            }
            OmniAction::SetTheme(preset, mode_opt) => {
                let mode = mode_opt.unwrap_or_else(|| self.shell_cfg.theme_mode.clone());
                let custom_colors = (preset == "custom").then(|| self.shell_cfg.custom_palette.clone());
                rpc_task(
                    Request::ThemeSetPreset {
                        preset,
                        mode,
                        custom_colors,
                    },
                    |r| match r {
                        Response::ThemePalette(p) => Ok(p),
                        _ => Err("theme failed".into()),
                    },
                    |res| match res {
                        Ok(p) => DaemonMsg::ThemeLoaded(p),
                        Err(_) => DaemonMsg::Noop,
                    },
                )
            }
            OmniAction::SetDisplayBrightness(target, pct) => rpc_fire(Request::DisplaySetColor {
                name: target,
                brightness: Some(pct),
                delta_brightness: None,
                temp_k: None,
            }),
            OmniAction::SetDisplayWarmth(temp_k) => {
                let mut tasks = Vec::new();
                for ws in &self.niri.workspaces {
                    if let Some(out) = ws.output.clone() {
                        tasks.push(rpc_fire(Request::DisplaySetColor {
                            name: out,
                            brightness: None,
                            delta_brightness: None,
                            temp_k: Some(temp_k),
                        }));
                    }
                }
                if tasks.is_empty() {
                    rpc_fire(Request::DisplaySetColor {
                        name: "eDP-1".into(),
                        brightness: None,
                        delta_brightness: None,
                        temp_k: Some(temp_k),
                    })
                } else {
                    Task::batch(tasks)
                }
            }
            OmniAction::SetWindowShader(shader) => {
                let mut cfg = self.shell_cfg.clone();
                cfg.window_shader = shader;
                self.apply_shell_config(cfg.clone());
                Self::save_config_task(cfg)
            }
            OmniAction::WallpaperStep(act) => {
                let req = match act.as_str() {
                    "prev" => Request::WallpaperStep {
                        delta: -1,
                        output: None,
                    },
                    "random" => Request::WallpaperRandom { output: None },
                    _ => Request::WallpaperStep {
                        delta: 1,
                        output: None,
                    },
                };
                rpc_task(
                    req,
                    |r| match r {
                        Response::ThemePalette(p) => Ok(p),
                        _ => Err("wall failed".into()),
                    },
                    |res| match res {
                        Ok(p) => DaemonMsg::ThemeLoaded(p),
                        Err(_) => DaemonMsg::Noop,
                    },
                )
            }
            OmniAction::SyncBoot => {
                let _ = Command::new("wibu-ctl")
                    .args(["theme", "sync-boot"])
                    .spawn();
                Task::none()
            }
            OmniAction::ApplyScene(id) => rpc_task(
                Request::SceneApply { id },
                |r| match r {
                    Response::Ok { message } => Ok(message),
                    _ => Err("scene failed".into()),
                },
                |_| DaemonMsg::ThemeChanged,
            ),
            OmniAction::ZapQuery(term) => {
                crate::spawn_zap_terminal(&term);
                Task::none()
            }
            OmniAction::ZapAppQuery(term) => {
                crate::spawn_zap_app_terminal(&term);
                Task::none()
            }
            OmniAction::QuickCmd(cmd) => match cmd {
                "scenes" => self.toggle_wheel_mode(WheelMode::Scenes),
                "clipboard" => self.toggle_clipboard_studio(),
                "wibuphone" => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "pocket".into(),
                    title: None,
                    value: None,
                })),
                "wallpaper" => self.toggle_wallpapers(),
                "desktop_edit" => {
                    self.desktop_widgets.edit_mode = true;
                    let close_others = self.close_competing_overlays("desktop");
                    Task::batch([close_others, self.sync_desktop_widgets_surface()])
                }
                "lyrics" => {
                    let next = !self.lyrics_hud_vis;
                    self.set_lyrics_hud_visible(next)
                }
                "keybinds" => self.toggle_keybinds(),
                "emoji" => self.toggle_emoji(),
                "shelf" => self.open_dock_files_popup(FilesTab::Shelf),
                "eqpad" => self.toggle_eq_pad(),
                "transition" => self.trigger_transition(None),
                "qr" => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "screenshot".into(),
                    title: Some("qr".into()),
                    value: None,
                })),
                "settings" => self.toggle_settings(),
                "updates" => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "bar-updates".into(),
                    title: None,
                    value: None,
                })),
                "upgrade" => self.handle_view_action(ViewAction::UpdatesUpgrade),
                "game_mode" => {
                    let next = !self.modes.game_active;
                    Self::set_smart_mode_task(None, Some(next), None)
                }
                "cinema_mode" => {
                    let next = !self.modes.cinema_active;
                    Self::set_smart_mode_task(Some(next), None, None)
                }
                "hud" => {
                    let next = !self.hud_vis;
                    Self::set_smart_mode_task(None, None, Some(next))
                }
                "hub" => self.handle_view_action(ViewAction::OpenHub),
                "power" => self.handle_view_action(ViewAction::OpenPowerMenu),
                "mc" => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "mc".into(),
                    title: None,
                    value: None,
                })),
                "caffeine" => {
                    let next = !self.extras.caffeine_on;
                    Self::sysctl_rpc_task(Request::CaffeineSet { enabled: next })
                }
                "night_light" => {
                    let next = !self.extras.night_light_on;
                    Self::sysctl_rpc_task(Request::NightLightSet {
                        enabled: next,
                        temp_k: 4200,
                    })
                }
                "reload_niri" => {
                    let _ = Command::new("niri")
                        .args(["msg", "action", "load-config-file"])
                        .spawn();
                    Self::send_toast_bg("Niri".into(), "Konfigurasi Niri dimuat ulang.".into());
                    Task::none()
                }
                "restart_audio" => {
                    let _ = Command::new("systemctl")
                        .args(["--user", "restart", "pipewire", "wireplumber"])
                        .spawn();
                    Self::send_toast_bg(
                        "Audio Stack".into(),
                        "PipeWire & WirePlumber di-restart.".into(),
                    );
                    Task::none()
                }
                "clear_clipboard" => Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| match rpc(&Request::ClipClearUnpinned) {
                            Ok(Response::Clipboard(s)) => s,
                            _ => ClipboardSnapshot::default(),
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ClipSnapshotLoaded,
                ),
                other => {
                    run_desktop_cmd(other);
                    Task::none()
                }
            },
        };
        Task::batch([scrim, extra])
    }

    pub(super) fn maybe_trigger_translate(&mut self) -> Task<DaemonMsg> {
        let q_trim = self.launcher.query.trim().to_string();
        if let Some((lang, body)) = parse_translate_query(&q_trim) {
            if body.chars().count() < 2 {
                self.launcher.tr_loading = false;
                return Task::none();
            }
            if self
                .launcher
                .tr_cache
                .as_ref()
                .map(|(cq, _)| cq == &q_trim)
                .unwrap_or(false)
            {
                return Task::none();
            }
            self.launcher.tr_loading = true;
            self.launcher.redraw_screen(&self.palette);
            let q_key = q_trim.clone();
            return Task::perform(
                async move {
                    let res = tokio::task::spawn_blocking(move || fetch_translation_sync(lang, &body))
                        .await
                        .ok()
                        .flatten();
                    (q_key, res)
                },
                |(q, res)| DaemonMsg::TranslateLoaded(q, res),
            );
        }
        self.launcher.tr_loading = false;
        Task::none()
    }

}
