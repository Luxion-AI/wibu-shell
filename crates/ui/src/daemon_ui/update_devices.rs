use super::*;

impl WibuUiDaemon {
    pub(super) fn handle_update_devices(&mut self, message: DaemonMsg) -> Task<DaemonMsg> {
        match message {
            DaemonMsg::Dock(msg) => {
                match msg {
                    DockMsg::Noop => {}
                    DockMsg::PointerEnter => {
                        self.dock.on_pointer_enter();
                        return self.sync_dock_input_region(false);
                    }
                    DockMsg::PointerExit => {
                        self.dock.on_pointer_exit();
                    }
                    DockMsg::HoverKey(k) => {
                        self.dock.hovered_key = k;
                    }
                    DockMsg::ToolSearch => {
                        return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "launcher".into(),
                            title: None,
                            value: None,
                        }));
                    }
                    DockMsg::ToolFiles => {
                        return self.open_dock_files_popup(FilesTab::QuickFiles);
                    }
                    DockMsg::FilesSelectTab(tab) => {
                        self.dock.files_tab = tab;
                        if tab == FilesTab::QuickFiles {
                            self.dock.refresh_quick_files();
                        }
                    }
                    DockMsg::FilesSelectFolder(folder) => {
                        self.dock.files_folder = folder;
                        self.dock.refresh_quick_files();
                    }
                    DockMsg::FilesOpenPath(path) => {
                        let _ = Command::new("xdg-open").arg(&path).spawn();
                        self.dock.close_popup_smooth();
                    }
                    DockMsg::FilesCopyUri(path) => {
                        copy_file_uris(std::slice::from_ref(&path));
                        let name = std::path::Path::new(&path)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or(path);
                        Self::send_toast_bg("URI Disalin".into(), name);
                    }
                    DockMsg::FilesPinToShelf { name, path } => {
                        self.dock.add_shelf_entry("file", name.clone(), path);
                        Self::send_toast_bg("Wibu Shelf".into(), format!("Disimpan: {name}"));
                    }
                    DockMsg::FilesOpenThunar => {
                        let dir = self.dock.files_folder.dir_path();
                        let _ = Command::new("thunar").arg(dir).spawn();
                        self.dock.close_popup_smooth();
                    }
                    DockMsg::ShelfAddClipboard => {
                        if let Ok(out) = Command::new("wl-paste").arg("--no-newline").output() {
                            let raw = String::from_utf8_lossy(&out.stdout).to_string();
                            if let Some((kind, label, payload)) =
                                classify_clipboard_for_shelf(&raw)
                            {
                                self.dock.add_shelf_entry(kind, label.clone(), payload);
                                Self::send_toast_bg(
                                    "Wibu Shelf".into(),
                                    format!("Ditambahkan: {label}"),
                                );
                            }
                        }
                    }
                    DockMsg::ShelfCopyAllUri => {
                        let files: Vec<String> = self
                            .dock
                            .shelf_items
                            .iter()
                            .filter(|s| s.kind == "file")
                            .map(|s| s.payload.clone())
                            .collect();
                        if files.is_empty() {
                            Self::send_toast_bg(
                                "Wibu Shelf".into(),
                                "Belum ada item file di Shelf.".into(),
                            );
                        } else {
                            let n = files.len();
                            copy_file_uris(&files);
                            Self::send_toast_bg(
                                "Wibu Shelf".into(),
                                format!("{n} file URI disalin (siap paste ke Discord/Browser)"),
                            );
                        }
                    }
                    DockMsg::ShelfCopyItem(kind, payload) => {
                        if kind == "file" {
                            copy_file_uris(&[payload]);
                        } else {
                            copy_text_to_clipboard(&payload);
                        }
                        Self::send_toast_bg("Wibu Shelf".into(), "Item disalin ke clipboard.".into());
                    }
                    DockMsg::ShelfOpenItem(payload) => {
                        if payload.starts_with('/')
                            || payload.starts_with("http://")
                            || payload.starts_with("https://")
                        {
                            let _ = Command::new("xdg-open").arg(&payload).spawn();
                            self.dock.close_popup_smooth();
                        } else {
                            copy_text_to_clipboard(&payload);
                            Self::send_toast_bg("Wibu Shelf".into(), "Catatan disalin.".into());
                        }
                    }
                    DockMsg::ShelfRemove(id) => {
                        self.dock.remove_shelf_item(id);
                    }
                    DockMsg::ShelfClear => {
                        self.dock.clear_shelf();
                    }
                    DockMsg::ToolMcTablet => {
                        return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "mc".into(),
                            title: None,
                            value: None,
                        }));
                    }
                    DockMsg::ToolPocketPhone => {
                        return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                            panel: "pocket".into(),
                            title: None,
                            value: None,
                        }));
                    }
                    DockMsg::ToolClipboard => {
                        return self.toggle_clipboard_studio();
                    }
                    DockMsg::ToolTimer => {
                        let close_others = self.close_competing_overlays("dock_popup");
                        let was_active = self.dock.has_popup();
                        self.dock.set_popup(DockPopup::Timer);
                        let mut tasks = vec![close_others];
                        if !was_active && self.dock.has_popup() {
                            tasks.push(self.sync_dock_popup_surface());
                        }
                        return Task::batch(tasks);
                    }
                    DockMsg::ClosePopup => {
                        self.dock.close_popup_smooth();
                        return Task::none();
                    }
                    DockMsg::ClipRefresh => {
                        return Self::fetch_cliphist_task();
                    }
                    DockMsg::ClipCopy { id, is_image } => {
                        copy_cliphist_entry(&id, is_image);
                        self.dock.close_popup_smooth();
                        Self::send_toast_bg(
                            "Clipboard".into(),
                            if is_image {
                                "Gambar disalin kembali ke clipboard.".into()
                            } else {
                                "Teks disalin kembali ke clipboard.".into()
                            },
                        );
                        return Task::none();
                    }
                    DockMsg::ClipDelete(id) => {
                        delete_cliphist_entry(&id);
                        self.dock.clip_entries.retain(|e| e.id != id);
                    }
                    DockMsg::TimerSelectTab(tab) => {
                        self.dock.timer.tab = tab;
                    }
                    DockMsg::TimerSetPreset(mins) => {
                        self.dock.timer.timer_running = false;
                        self.dock.timer.timer_total_secs = mins * 60;
                        self.dock.timer.timer_left_ms = mins * 60 * 1000;
                    }
                    DockMsg::TimerToggle => {
                        if self.dock.timer.timer_left_ms == 0 {
                            self.dock.timer.timer_left_ms = self.dock.timer.timer_total_secs * 1000;
                        }
                        self.dock.timer.timer_running = !self.dock.timer.timer_running;
                    }
                    DockMsg::TimerReset => {
                        self.dock.timer.timer_running = false;
                        self.dock.timer.timer_left_ms = self.dock.timer.timer_total_secs * 1000;
                    }
                    DockMsg::SwToggle => {
                        self.dock.timer.sw_running = !self.dock.timer.sw_running;
                    }
                    DockMsg::SwLap => {
                        if self.dock.timer.sw_elapsed_ms > 0 {
                            self.dock.timer.sw_laps.push(self.dock.timer.sw_elapsed_ms);
                        }
                    }
                    DockMsg::SwReset => {
                        self.dock.timer.sw_running = false;
                        self.dock.timer.sw_elapsed_ms = 0;
                        self.dock.timer.sw_laps.clear();
                    }
                    DockMsg::PomoToggle => {
                        if self.dock.timer.pomo_left_ms == 0 {
                            self.dock.timer.pomo_left_ms = self.dock.timer.pomo_phase.secs() * 1000;
                        }
                        self.dock.timer.pomo_running = !self.dock.timer.pomo_running;
                    }
                    DockMsg::PomoSkip => {
                        self.dock.timer.pomo_running = false;
                        self.dock.timer.pomo_phase = match self.dock.timer.pomo_phase {
                            PomoPhase::Focus => PomoPhase::ShortBreak,
                            PomoPhase::ShortBreak | PomoPhase::LongBreak => PomoPhase::Focus,
                        };
                        self.dock.timer.pomo_left_ms = self.dock.timer.pomo_phase.secs() * 1000;
                    }
                    DockMsg::PomoReset => {
                        self.dock.timer.pomo_running = false;
                        self.dock.timer.pomo_phase = PomoPhase::Focus;
                        self.dock.timer.pomo_left_ms = PomoPhase::Focus.secs() * 1000;
                    }
                    DockMsg::ClickApp {
                        window_ids,
                        launch_id,
                        ..
                    } => {
                        if let Some(&wid) = window_ids.first() {
                            let focused = self
                                .niri
                                .windows
                                .iter()
                                .find(|w| w.is_focused)
                                .map(|w| w.id);
                            let target = if window_ids.len() > 1
                                && let Some(cur) = focused
                                && let Some(pos) = window_ids.iter().position(|&id| id == cur)
                            {
                                window_ids[(pos + 1) % window_ids.len()]
                            } else {
                                wid
                            };
                            return self.handle_view_action(ViewAction::FocusWindow(target));
                        }
                        if let Some(id) = launch_id {
                            return Self::launch_app_async(id);
                        }
                    }
                    DockMsg::TogglePin => {
                        self.dock.toggle_pin();
                        let ez = self.dock.exclusive_zone(self.dock_vis);
                        let region = self.sync_dock_input_region(true);
                        return Task::batch([
                            Task::done(DaemonMsg::ExclusiveZoneChange {
                                id: self.dock_id,
                                zone_size: ez,
                            }),
                            region,
                        ]);
                    }
                    DockMsg::MediaToggle => {
                        return self.handle_view_action(ViewAction::MediaToggle);
                    }
                    DockMsg::MediaPrev => {
                        return self.handle_view_action(ViewAction::MediaPrev);
                    }
                    DockMsg::MediaNext => {
                        return self.handle_view_action(ViewAction::MediaNext);
                    }
                }
                Task::none()
            }
            DaemonMsg::NotifyTick => {
                if self.notify_vis {
                    let (_changed, empty) = self.notify.tick(Instant::now());
                    if empty {
                        return self.hide_notify();
                    }
                    let h = self.notify.used_height();
                    if h != self.notify_region_h {
                        self.notify_region_h = h;
                        if let Some(nid) = self.notify_id {
                            return Task::done(DaemonMsg::SetInputRegion {
                                id: nid,
                                callback: top_region(NOTIFY_SZ.0 as i32, h),
                            });
                        }
                    }
                }
                Task::none()
            }
            DaemonMsg::NotificationsLoaded(snap) => {
                let has_toasts = self.notify.sync_snapshot(snap, &self.launcher.apps);
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                if has_toasts {
                    let h = self.notify.used_height();
                    self.notify_region_h = h;
                    if !self.notify_vis || self.notify_id.is_none() {
                        self.notify_vis = true;
                        let (id, show) = spawn_overlay(
                            NOTIFY_SZ,
                            Anchor::Top | Anchor::Right,
                            (64, 14, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::None,
                            false,
                        );
                        self.notify_id = Some(id);
                        return show;
                    }
                    if let Some(nid) = self.notify_id {
                        return Task::done(DaemonMsg::SetInputRegion {
                            id: nid,
                            callback: top_region(NOTIFY_SZ.0 as i32, h),
                        });
                    }
                } else if self.notify_vis && self.notify.is_empty() {
                    return self.hide_notify();
                }
                Task::none()
            }
            DaemonMsg::Notify(msg) => {
                match msg {
                    NotifyMsg::DismissToast(id) => {
                        self.notify.dismiss_toast(id);
                    }
                    NotifyMsg::HoverToast(id, hov) => {
                        self.notify.set_hover(id, hov);
                    }
                    NotifyMsg::InvokeAction { id, action_key } => {
                        self.notify.dismiss_toast(id);
                        return rpc_task(
                            Request::NotifyAction { id, action_key },
                            |r| match r {
                                Response::Notifications(n) => Ok(n),
                                _ => Err("action failed".into()),
                            },
                            |res| match res {
                                Ok(n) => DaemonMsg::NotificationsLoaded(n),
                                Err(_) => DaemonMsg::Noop,
                            },
                        );
                    }
                }
                Task::none()
            }
            DaemonMsg::PolkitLoaded(opt) => {
                if opt.is_some() {
                    self.polkit.set_prompt(opt);
                    if !self.polkit_vis || self.polkit_id.is_none() {
                        self.polkit_vis = true;
                        let (id, show) = spawn_overlay(
                            POLKIT_SZ,
                            Anchor::empty(),
                            (0, 0, 0, 0),
                            Layer::Overlay,
                            KeyboardInteractivity::Exclusive,
                            false,
                        );
                        self.polkit_id = Some(id);
                        return Task::batch([show, PolkitUiState::focus_input()]);
                    }
                    return PolkitUiState::focus_input();
                } else if self.polkit_vis && !self.polkit.is_closing() {
                    self.polkit.start_close_animation();
                }
                Task::none()
            }
            DaemonMsg::Polkit(msg) => match msg {
                PolkitMsg::InputChanged(v) => {
                    self.polkit.password = v;
                    Task::none()
                }
                PolkitMsg::Submit => {
                    let Some(cookie) = self.polkit.info.as_ref().map(|i| i.cookie.clone()) else {
                        return Task::none();
                    };
                    let response = std::mem::take(&mut self.polkit.password);
                    if let Some(info) = self.polkit.info.as_mut() {
                        info.busy = true;
                    }
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::PolkitRespond { cookie, response });
                                match rpc(&Request::PolkitStatus) {
                                    Ok(Response::PolkitStatus { prompt }) => prompt,
                                    _ => None,
                                }
                            })
                            .await
                            .ok()
                            .flatten()
                        },
                        DaemonMsg::PolkitLoaded,
                    )
                }
                PolkitMsg::Cancel => {
                    let cookie = self
                        .polkit
                        .info
                        .as_ref()
                        .map(|i| i.cookie.clone())
                        .unwrap_or_default();
                    self.polkit.start_close_animation();
                    Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = rpc(&Request::PolkitCancel { cookie });
                            })
                            .await;
                        },
                        |()| DaemonMsg::Noop,
                    )
                }
            },
            DaemonMsg::EqTick => {
                self.eq_phase += 0.125;
                self.dock.eq_phase = self.eq_phase;
                Task::none()
            }
            DaemonMsg::SpectrumSample(bars) => {
                // Fast-attack / slow-release audio envelope for music-reactive Media bloom.
                let sum: f32 = bars.iter().copied().sum();
                let level = (sum / (bars.len().max(1) as f32) * 2.2).clamp(0.0, 1.0);
                if level > self.audio_env {
                    self.audio_env += 0.28 * (level - self.audio_env);
                } else {
                    self.audio_env *= 0.90;
                    if self.audio_env < 0.01 {
                        self.audio_env = 0.0;
                    }
                }
                self.spectrum.apply_sample(bars);
                Task::none()
            }
            DaemonMsg::MetricsTick => {
                if self.launcher_vis {
                    self.launcher.tick_metrics(&self.palette);
                }
                Task::none()
            }
            DaemonMsg::RefreshHub => Task::batch([fetch_all_task(), Self::fetch_smart_modes_task()]),
            DaemonMsg::RefreshSysCtl => Self::fetch_sysctl_task(),
            DaemonMsg::RefreshExtras => self.refresh_extras_task(),
            DaemonMsg::RefreshWeather => Task::perform(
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
            DaemonMsg::RefreshWaveA => Self::fetch_wave_a_task(),
            DaemonMsg::DaemonEvent(topic) => match topic.as_str() {
                "theme" | "config" => Task::batch([
                    Task::done(DaemonMsg::ThemeChanged),
                    Self::fetch_config_task(),
                ]),
                "notify" => Self::fetch_notifications_task(),
                "tray" | "privacy" | "updates" => Self::fetch_wave_a_task(),
                "display" => {
                    let mut tasks = vec![fetch_all_task()];
                    if self.display_vis {
                        tasks.push(Self::fetch_display_state_task(None));
                    }
                    Task::batch(tasks)
                }
                "power" | "media" | "modes" => Task::batch([
                    fetch_all_task(),
                    Self::fetch_smart_modes_task(),
                    self.refresh_extras_task(),
                ]),
                _ => Task::none(),
            },
            DaemonMsg::WaveALoaded(t, p, u) => {
                self.tray = t;
                self.sync_tray_icon_cache();
                self.privacy = p;
                self.updates = u;
                Task::none()
            }
            DaemonMsg::TrayLoaded(t) => {
                self.tray = t;
                self.sync_tray_icon_cache();
                Task::none()
            }
            DaemonMsg::TrayMenuLoaded(svc, mpath, entries) => {
                if let Some((cur_s, cur_m, _)) = &self.tray_menu_target
                    && cur_s == &svc
                    && cur_m == &mpath
                {
                    self.tray_menu_entries = entries;
                }
                Task::none()
            }
            DaemonMsg::UpdatesLoaded(u) => {
                self.updates = u;
                Task::none()
            }
            DaemonMsg::ThemeChanged => Task::batch([
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| match rpc(&Request::ThemePalette) {
                            Ok(Response::ThemePalette(p)) => Some(p),
                            _ => None,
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
                Self::fetch_config_task(),
            ]),
            DaemonMsg::ThemeLoaded(p) => {
                let changed_visual = p.primary != self.palette.primary
                    || p.theme_mode != self.palette.theme_mode
                    || p.theme_preset != self.palette.theme_preset;
                if !p.theme_preset.is_empty() {
                    self.wall_studio.theme_preset = p.theme_preset.clone();
                    self.shell_cfg.theme_preset = p.theme_preset.clone();
                    self.settings_studio.config.theme_preset = p.theme_preset.clone();
                }
                if !p.theme_mode.is_empty() {
                    self.wall_studio.theme_mode = p.theme_mode.clone();
                    self.shell_cfg.theme_mode = p.theme_mode.clone();
                    self.settings_studio.config.theme_mode = p.theme_mode.clone();
                }
                self.wall_studio.busy = false;
                self.wall_stage.busy = false;
                if changed_visual {
                    // Smooth 420ms 144Hz palette crossfade across Bar, Dock, Widgets & Popups!
                    self.palette_lerp = Some((self.palette.clone(), p, Instant::now()));
                } else {
                    self.palette = p;
                    self.palette_lerp = None;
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
                // If WallpaperCine is already framing a GPU shader morph, keep it clean instead of covering it!
                if changed_visual && !self.transition_fx.is_active() {
                    return self.trigger_transition(None);
                }
                Task::none()
            }
            DaemonMsg::NiriEvent => {
                if !self.bar_vis
                    && !self.bar_auto_hidden
                    && !self.shell_cfg.bar_auto_hide
                    && !self.hub_vis
                    && !self.dock_vis
                    && !self.shell_cfg.desktop_widgets_enabled
                    && !self.desktop_vis
                {
                    return Task::none();
                }
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            match rpc(&Request::NiriSnapshot) {
                                Ok(Response::NiriSnapshot(n)) => Some(n),
                                _ => None,
                            }
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    |opt| match opt {
                        Some(n) => DaemonMsg::NiriLoaded(n),
                        None => DaemonMsg::Noop,
                    },
                )
            }
            DaemonMsg::NiriLoaded(n) => {
                self.niri = n;
                self.record_window_mru();
                if self.switcher_vis {
                    self.switcher.sync_windows(
                        &self.niri,
                        &self.window_mru,
                        &self.launcher.apps,
                        false,
                    );
                }
                self.launcher.niri = self.niri.clone();
                self.refresh_active_icon();
                self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                if self.launcher_vis {
                    if self.launcher.is_transitioning() {
                        self.launcher_dirty = true;
                    } else {
                        self.launcher.redraw_screen(&self.palette);
                    }
                }
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                let bar_t = self.sync_bar_mode();
                let dock_t = self.sync_dock_input_region(false);
                let desk_t = self.sync_desktop_widgets_surface();
                Task::batch([bar_t, dock_t, desk_t])
            }
            DaemonMsg::DataLoaded(p, l, n) => {
                self.palette = p;
                self.laptop = l;
                self.niri = n;
                self.launcher.niri = self.niri.clone();
                self.refresh_active_icon();
                self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                if self.launcher_vis {
                    if self.launcher.is_transitioning() {
                        self.launcher_dirty = true;
                    } else {
                        self.launcher.redraw_screen(&self.palette);
                    }
                }
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                if self.power_vis {
                    if self.power.is_transitioning() {
                        self.power_dirty = true;
                    } else {
                        self.power.redraw(&self.palette, &self.laptop);
                    }
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                if self.osd_vis {
                    self.osd_cache.clear();
                }
                let bar_t = self.sync_bar_mode();
                let dock_t = self.sync_dock_input_region(false);
                let desk_t = self.sync_desktop_widgets_surface();
                Task::batch([bar_t, dock_t, desk_t])
            }
            DaemonMsg::AudioLoaded(a) => {
                self.audio = a;
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                Task::none()
            }
            DaemonMsg::SysControlLoaded(s) => {
                self.sysctl = s;
                self.hub.busy_banner = None;
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                Task::none()
            }
            DaemonMsg::ExtrasLoaded(ex) => {
                if ex.media_art_path != self.album_art_key {
                    self.album_art_key = ex.media_art_path.clone();
                    self.album_art = ex.media_art_path.as_deref().and_then(|p| {
                        std::fs::read(p)
                            .ok()
                            .filter(|b| b.len() > 256)
                            .map(iced::widget::image::Handle::from_bytes)
                    });
                    self.album_accent = ex
                        .media_art_path
                        .as_deref()
                        .and_then(crate::album_accent::extract_album_accent_path);
                }
                if !ex.media_playing {
                    self.audio_env = 0.0;
                }
                self.extras = ex;
                self.media_pos_at = Instant::now();
                if self.hub_vis {
                    if self.hub.is_transitioning() {
                        self.hub_dirty = true;
                    } else {
                        self.redraw_hub();
                    }
                }
                if self.pocket_vis {
                    if self.pocket.is_transitioning() {
                        self.pocket_dirty = true;
                    } else {
                        self.redraw_pocket();
                    }
                }
                let dock_task = self.sync_dock_input_region(false);
                let want_lyrics = self.lyrics_hud_vis
                    || (self.desktop_vis && self.desktop_widgets.is_enabled(WidgetKind::Lyrics))
                    || (self.bar_popup_anim.is_active()
                        && self.bar_popup_anim.visible() == Some(BarPopup::Media)
                        && self.media_lyrics_open);
                if want_lyrics {
                    let lyr = self.maybe_fetch_lyrics(false);
                    return Task::batch([dock_task, lyr]);
                }
                dock_task
            }
            DaemonMsg::AppsRefreshed(apps) => {
                if self.launcher.is_transitioning() {
                    self.launcher.apps = apps;
                    self.launcher_dirty = true;
                } else {
                    self.launcher.set_apps(apps, &self.palette);
                    self.active_icon_cache.clear();
                    self.dock.clear_icon_cache();
                    self.switcher.clear_icon_cache();
                    self.refresh_active_icon();
                    self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                }
                Task::none()
            }
            DaemonMsg::Action(act) => self.handle_view_action(act),
            DaemonMsg::PhoneUi(ev) => {
                if !self.launcher_vis {
                    return Task::none();
                }
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.launcher.handle_hover(face, &self.palette);
                    }
                    PhoneUiEvent::ScrollWheel(dy) => {
                        self.launcher.handle_scroll(dy);
                    }
                    PhoneUiEvent::ClickOutside => {
                        if !self.launcher.is_closing() {
                            self.launcher.start_close_animation();
                            self.launcher_cache.clear();
                        }
                        return self.sync_scrim();
                    }
                    PhoneUiEvent::DragFace(_) | PhoneUiEvent::Release => {}
                    PhoneUiEvent::ClickFace(fx, fy) => match self.launcher.hit_test_face(fx, fy) {
                        PhoneHit::FilterWeb => {
                            self.launcher.filter = self.launcher.filter.toggle(LauncherFilter::Web);
                            self.launcher.selected_idx = 0;
                            self.launcher.target_scroll_y = 0.0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.clamp_selection();
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::FilterNiri => {
                            self.launcher.filter = self.launcher.filter.toggle(LauncherFilter::Panel);
                            self.launcher.selected_idx = 0;
                            self.launcher.target_scroll_y = 0.0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.clamp_selection();
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::ClearSearch => {
                            self.launcher.query.clear();
                            self.launcher.selected_idx = 0;
                            self.launcher.target_scroll_y = 0.0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.key_nav = false;
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::OmniBanner => {
                            if let Some(act) = self.launcher.omni_banner().and_then(|b| b.action) {
                                return self.execute_omni_action(act);
                            }
                            if parse_translate_query(&self.launcher.query).is_some() {
                                return self.maybe_trigger_translate();
                            }
                        }
                        PhoneHit::OmniRow(idx) => {
                            self.launcher.selected_idx = idx;
                            if let Some(act) = self.launcher.selected_omni_action() {
                                return self.execute_omni_action(act);
                            }
                        }
                        PhoneHit::AppTile(idx) => {
                            self.launcher.selected_idx = idx;
                            if let Some(id) = self.launcher.selected_entry().map(|e| e.id.clone()) {
                                self.launcher.start_close_animation();
                                self.launcher_cache.clear();
                                return Task::batch([self.sync_scrim(), Self::launch_app_async(id)]);
                            }
                        }
                        PhoneHit::SearchBox | PhoneHit::None => {}
                    },
                }
                Task::none()
            }
            DaemonMsg::HubUi(ev) => {
                if !self.hub_vis {
                    return Task::none();
                }
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.hub_last_hover_fx = face.map(|(fx, _)| fx);
                        self.hub.handle_hover(
                            face,
                            HubData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                niri: &self.niri,
                                extras: &self.extras,
                                audio: &self.audio,
                                sysctl: &self.sysctl,
                                notifs: &self.notify.snapshot,
                            },
                        );
                        Task::none()
                    }
                    PhoneUiEvent::ScrollWheel(dy) => {
                        let fx = self.hub_last_hover_fx;
                        self.hub.handle_scroll(
                            dy,
                            fx,
                            HubData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                niri: &self.niri,
                                extras: &self.extras,
                                audio: &self.audio,
                                sysctl: &self.sysctl,
                                notifs: &self.notify.snapshot,
                            },
                        );
                        Task::none()
                    }
                    PhoneUiEvent::ClickOutside => {
                        if !self.hub.is_closing() {
                            self.hub.start_close_animation();
                            self.hub_cache.clear();
                        }
                        self.sync_scrim()
                    }
                    PhoneUiEvent::Release => {
                        let commit_rapl = self.hub.is_dragging_rapl() && self.laptop.rapl.writable;
                        self.hub.end_drag();
                        if commit_rapl {
                            let pl1 = self.laptop.rapl.pl1_w.clamp(15, 65) as u8;
                            let pl2 = self.laptop.rapl.pl2_w.clamp(i64::from(pl1), 115) as u8;
                            return self.handle_view_action(ViewAction::SetRapl(pl1, pl2));
                        }
                        Task::none()
                    }
                    PhoneUiEvent::DragFace(fx) => {
                        let hit = self.hub.handle_drag(fx);
                        self.dispatch_hub_hit(hit, true)
                    }
                    PhoneUiEvent::ClickFace(fx, fy) => {
                        let hit = self.hub.begin_click(
                            HubData {
                                palette: &self.palette,
                                laptop: &self.laptop,
                                niri: &self.niri,
                                extras: &self.extras,
                                audio: &self.audio,
                                sysctl: &self.sysctl,
                                notifs: &self.notify.snapshot,
                            },
                            fx,
                            fy,
                        );
                        self.dispatch_hub_hit(hit, false)
                    }
                }
            }
            DaemonMsg::PowerUi(ev) => {
                if !self.power_vis {
                    return Task::none();
                }
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.power.handle_hover(face, &self.palette, &self.laptop);
                        Task::none()
                    }
                    PhoneUiEvent::ScrollWheel(_) => Task::none(),
                    PhoneUiEvent::ClickOutside => {
                        if !self.power.is_closing() {
                            self.power.start_close_animation();
                            self.power_cache.clear();
                        }
                        self.sync_scrim()
                    }
                    PhoneUiEvent::DragFace(_) | PhoneUiEvent::Release => Task::none(),
                    PhoneUiEvent::ClickFace(fx, fy) => {
                        if let Some(idx) = PowerPhoneState::tile_at(fx, fy)
                            && let Some(act) = self.power.trigger_index(idx, &self.palette, &self.laptop)
                        {
                            return self.handle_view_action(ViewAction::Power(act));
                        }
                        Task::none()
                    }
                }
            }
            DaemonMsg::PocketUi(ev) => {
                if !self.pocket_vis {
                    return Task::none();
                }
                let pdata = PocketData {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    extras: &self.extras,
                    sysctl: &self.sysctl,
                    audio: &self.audio,
                    notifs: &self.notify.snapshot,
                    shell_cfg: &self.shell_cfg,
                    niri: &self.niri,
                };
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.pocket.handle_hover(face, pdata);
                        Task::none()
                    }
                    PhoneUiEvent::ScrollWheel(dy) => {
                        self.pocket.handle_scroll(dy, pdata);
                        Task::none()
                    }
                    PhoneUiEvent::ClickOutside => {
                        if !self.pocket.is_closing() {
                            self.pocket.start_close_animation();
                            self.pocket_cache.clear();
                        }
                        self.sync_scrim()
                    }
                    PhoneUiEvent::DragFace(_) | PhoneUiEvent::Release => Task::none(),
                    PhoneUiEvent::ClickFace(fx, fy) => {
                        let act = self.pocket.handle_click(fx, fy, pdata);
                        self.handle_pocket_action(act)
                    }
                }
            }
            DaemonMsg::Mc(msg) => {
                if !self.mc_vis {
                    return Task::none();
                }
                let is_close = matches!(msg, McMsg::Close);
                let out = self.mc.handle_msg(msg, &self.palette);
                self.mc_cache.clear();
                let res = self.run_mc_outcome(out);
                if is_close {
                    Task::batch([self.sync_scrim(), res])
                } else {
                    res
                }
            }
            DaemonMsg::McStream(ev) => {
                if !self.mc_vis {
                    return Task::none();
                }
                let need_scroll = self.mc.apply_stream(ev, &self.palette);
                if need_scroll {
                    McTabletState::scroll_console_to_bottom()
                } else {
                    Task::none()
                }
            }
            DaemonMsg::McJobDone(res) => {
                if !self.mc_vis {
                    return Task::none();
                }
                let follow_up = self.mc.apply_job_result(res, &self.palette);
                Task::batch(follow_up.into_iter().map(Self::spawn_mc_job))
            }
            DaemonMsg::McTimerTick => {
                if self.mc_vis {
                    self.mc.expire_timers();
                }
                Task::none()
            }
            DaemonMsg::ShotCaptured(cap, default_act, preselect_full) => {
                let Some(cap) = cap else {
                    Self::send_toast_bg("Screenshot gagal".into(), "Gagal mengambil frame layar (grim)".into());
                    return Task::none();
                };
                self.shot.open_with(cap, default_act);
                if preselect_full {
                    self.shot.select_fullscreen();
                }
                self.shot_vis = true;
                let full_anchor = Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right;
                let (id, show) = spawn_overlay(
                    self.shot.surface_size(),
                    full_anchor,
                    (0, 0, 0, 0),
                    Layer::Overlay,
                    KeyboardInteractivity::Exclusive,
                    false,
                );
                self.shot_id = Some(id);
                show
            }
            DaemonMsg::Shot(msg) => {
                if !self.shot_vis {
                    return Task::none();
                }
                match msg {
                    ShotMsg::PressLeft(p) => {
                        self.shot.on_press_left(p);
                        Task::none()
                    }
                    ShotMsg::PressRight(p) => {
                        self.shot.on_press_right(p);
                        Task::none()
                    }
                    ShotMsg::Move(p) => {
                        self.shot.on_move(p);
                        Task::none()
                    }
                    ShotMsg::ReleaseLeft => {
                        self.shot.on_release_left();
                        Task::none()
                    }
                    ShotMsg::ReleaseRight => {
                        if let Some(act) = self.shot.on_release_right() {
                            self.run_shot_action(act)
                        } else {
                            self.hide_shot()
                        }
                    }
                    ShotMsg::SelectFullscreen => {
                        self.shot.select_fullscreen();
                        Task::none()
                    }
                    ShotMsg::RunAction(act) => {
                        self.shot.lit_action = act;
                        self.run_shot_action(act)
                    }
                    ShotMsg::Cancel => self.hide_shot(),
                }
            }
            DaemonMsg::ShotActionDone(res) => {
                if res.show_preview {
                    self.shot_preview.show(res);
                    self.shot_preview_vis = true;
                    let (id, show) = spawn_overlay(
                        SHOT_PREVIEW_SZ,
                        Anchor::Bottom | Anchor::Right,
                        (0, 18, 18, 0),
                        Layer::Overlay,
                        KeyboardInteractivity::None,
                        false,
                    );
                    self.shot_preview_id = Some(id);
                    show
                } else {
                    Task::none()
                }
            }
            DaemonMsg::ShotPreview(msg) => {
                if !self.shot_preview_vis {
                    return Task::none();
                }
                match msg {
                    PreviewMsg::Hover(h) => {
                        self.shot_preview.set_hover(h);
                        Task::none()
                    }
                    PreviewMsg::Annotate => {
                        if let Some(path) = self.shot_preview.path.clone() {
                            std::thread::spawn(move || reuse_preview_annotate(&path));
                        }
                        self.shot_preview.start_dismiss();
                        Task::none()
                    }
                    PreviewMsg::Copy => {
                        if let Some(path) = self.shot_preview.path.clone() {
                            std::thread::spawn(move || reuse_preview_copy(&path));
                        }
                        Task::none()
                    }
                    PreviewMsg::Save => {
                        if self.shot_preview.saved {
                            return Task::none();
                        }
                        if let Some(path) = self.shot_preview.path.clone() {
                            return Task::perform(
                                async move {
                                    tokio::task::spawn_blocking(move || reuse_preview_save(&path))
                                        .await
                                        .unwrap_or(false)
                                },
                                DaemonMsg::ShotPreviewSaved,
                            );
                        }
                        Task::none()
                    }
                    PreviewMsg::Close => {
                        self.shot_preview.start_dismiss();
                        Task::none()
                    }
                }
            }
            DaemonMsg::ShotPreviewSaved(ok) => {
                if ok {
                    self.shot_preview.saved = true;
                }
                Task::none()
            }
            DaemonMsg::ShotPreviewTick => {
                if self.shot_preview_vis && self.shot_preview.tick(Instant::now()) {
                    return self.hide_shot_preview();
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }
}
