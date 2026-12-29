use super::*;

impl WibuUiDaemon {
    pub(super) fn dispatch_hub_hit(&mut self, hit: HubHit, dragging: bool) -> Task<DaemonMsg> {
        match hit {
            HubHit::None => Task::none(),
            HubHit::SelectTab(tab) => {
                self.hub.set_tab(
                    tab,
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
                match tab {
                    HubTab::Audio => Self::fetch_audio_task(),
                    HubTab::Net => Self::fetch_sysctl_task(),
                    HubTab::Quick => Task::batch([Self::fetch_audio_task(), Self::fetch_sysctl_task()]),
                    HubTab::Power => Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                        DaemonMsg::DataLoaded(p, l, n)
                    }),
                }
            }
            HubHit::OpenLauncher => self.handle_view_action(ViewAction::OpenLauncher),
            HubHit::OpenPowerMenu => self.handle_view_action(ViewAction::OpenPowerMenu),
            HubHit::OpenMcTablet => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "mc".into(),
                title: None,
                value: None,
            })),
            HubHit::OpenDockClipboard => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "dock-clipboard".into(),
                title: None,
                value: None,
            })),
            HubHit::OpenMediaEq => {
                self.media_eq_open = true;
                self.media_eq_tab = 0;
                self.handle_view_action(ViewAction::ToggleBarPopup(BarPopup::Media))
            }
            HubHit::OpenEasyEffects => {
                let _ = Command::new("easyeffects").spawn();
                self.hub.start_close_animation();
                self.hub_cache.clear();
                self.sync_scrim()
            }
            HubHit::ToggleWifi => {
                let next = !self.sysctl.wifi_enabled;
                self.sysctl.wifi_enabled = next;
                self.hub.busy_banner = Some(if next { "Mengaktifkan Wi-Fi..." } else { "Mematikan Wi-Fi..." }.into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::WifiSetEnabled { enabled: next })
            }
            HubHit::WifiScan => {
                self.hub.busy_banner = Some("Memindai Wi-Fi sekitar...".into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::WifiScan)
            }
            HubHit::WifiSelect(ssid, secured, saved) => {
                if !secured || saved {
                    self.hub.busy_banner = Some(format!("Menghubungkan {ssid}..."));
                    self.redraw_hub();
                    Self::sysctl_rpc_task(Request::WifiConnect {
                        ssid,
                        password: None,
                    })
                } else {
                    self.hub.open_wifi_pw(
                        ssid,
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
                    if let Some(hid) = self.hub_id {
                        Task::done(DaemonMsg::KeyboardInteractivityChange {
                            id: hid,
                            keyboard_interactivity: KeyboardInteractivity::Exclusive,
                        })
                    } else {
                        Task::none()
                    }
                }
            }
            HubHit::WifiPwToggleShow => {
                self.hub.wifi_pw_show = !self.hub.wifi_pw_show;
                self.redraw_hub();
                Task::none()
            }
            HubHit::WifiPwCancel => {
                self.hub.cancel_wifi_pw(HubData {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    niri: &self.niri,
                    extras: &self.extras,
                    audio: &self.audio,
                    sysctl: &self.sysctl,
                    notifs: &self.notify.snapshot,
                });
                if let Some(hid) = self.hub_id {
                    Task::done(DaemonMsg::KeyboardInteractivityChange {
                        id: hid,
                        keyboard_interactivity: KeyboardInteractivity::OnDemand,
                    })
                } else {
                    Task::none()
                }
            }
            HubHit::WifiPwSubmit => {
                let Some(ssid) = self.hub.wifi_pw_ssid.take() else {
                    return Task::none();
                };
                let pw = std::mem::take(&mut self.hub.wifi_pw_input);
                self.hub.wifi_pw_show = false;
                self.hub.busy_banner = Some(format!("Menghubungkan {ssid}..."));
                self.redraw_hub();
                let mut tasks = vec![Self::sysctl_rpc_task(Request::WifiConnect {
                    ssid,
                    password: Some(pw),
                })];
                if let Some(hid) = self.hub_id {
                    tasks.push(Task::done(DaemonMsg::KeyboardInteractivityChange {
                        id: hid,
                        keyboard_interactivity: KeyboardInteractivity::OnDemand,
                    }));
                }
                Task::batch(tasks)
            }
            HubHit::WifiDisconnect => {
                self.hub.busy_banner = Some("Memutus Wi-Fi...".into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::WifiDisconnect)
            }
            HubHit::WifiForget(ssid) => {
                self.hub.busy_banner = Some(format!("Menghapus profil {ssid}..."));
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::WifiForget { ssid })
            }
            HubHit::ToggleBt => {
                let next = !self.sysctl.bt_enabled;
                self.sysctl.bt_enabled = next;
                self.hub.busy_banner = Some(if next { "Mengaktifkan Bluetooth..." } else { "Mematikan Bluetooth..." }.into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::BtSetEnabled { enabled: next })
            }
            HubHit::BtScanToggle => {
                let next = !self.sysctl.bt_scanning;
                self.sysctl.bt_scanning = next;
                if next {
                    self.sysctl.bt_enabled = true;
                }
                self.hub.busy_banner = Some(if next { "Memindai Bluetooth sekitar..." } else { "Menghentikan scan..." }.into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::BtScan { enabled: next })
            }
            HubHit::BtToggleDevice(mac, connect) => {
                self.hub.busy_banner = Some(if connect { "Menghubungkan Bluetooth..." } else { "Memutus Bluetooth..." }.into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::BtToggleDevice { mac, connect })
            }
            HubHit::BtRemoveDevice(mac) => {
                self.hub.busy_banner = Some("Menghapus perangkat BT...".into());
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::BtRemoveDevice { mac })
            }
            HubHit::ToggleNightLight => {
                let next = !self.sysctl.night_light_on;
                let temp = if self.sysctl.night_light_temp >= 6500 || self.sysctl.night_light_temp == 0 {
                    4200
                } else {
                    self.sysctl.night_light_temp
                };
                self.sysctl.night_light_on = next;
                self.sysctl.night_light_temp = temp;
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::NightLightSet {
                    enabled: next,
                    temp_k: temp,
                })
            }
            HubHit::SetNightLight(enabled, temp_k) => {
                self.sysctl.night_light_on = enabled;
                self.sysctl.night_light_temp = temp_k;
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::NightLightSet { enabled, temp_k })
            }
            HubHit::ToggleCaffeine => {
                let next = !self.sysctl.caffeine_on;
                self.sysctl.caffeine_on = next;
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::CaffeineSet { enabled: next })
            }
            HubHit::ToggleAirplane => {
                let next = !self.sysctl.airplane_on;
                self.sysctl.airplane_on = next;
                self.redraw_hub();
                Self::sysctl_rpc_task(Request::AirplaneSet { enabled: next })
            }
            HubHit::ToggleDnd => {
                self.notify.snapshot.dnd = !self.notify.snapshot.dnd;
                self.redraw_hub();
                self.handle_view_action(ViewAction::NotifyToggleDnd)
            }
            HubHit::ToggleDspBypass => {
                let next = !self.audio.easyeffects.bypassed;
                self.audio.easyeffects.bypassed = next;
                self.redraw_hub();
                Self::audio_rpc_task(Request::AudioSetEasyEffectsBypass { bypassed: next })
            }
            HubHit::ToggleMic => {
                self.extras.mic_muted = !self.extras.mic_muted;
                self.audio.source_muted = self.extras.mic_muted;
                self.redraw_hub();
                self.handle_view_action(ViewAction::ToggleMic)
            }
            HubHit::ToggleWebcam => {
                let next = !self.laptop.webcam.enabled;
                self.laptop.webcam.enabled = next;
                self.redraw_hub();
                Task::perform(
                    async move {
                        if let Err(e) = rpc(&Request::LaptopSetWebcam { enabled: next }) {
                            eprintln!("[wibu-ui] set_webcam failed: {e}");
                        }
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            HubHit::ToggleDock => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "dock".into(),
                title: None,
                value: None,
            })),
            HubHit::ThemeSync => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| match rpc(&Request::ThemeSync) {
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
            HubHit::PowerMode(m) => self.handle_view_action(ViewAction::SetPowerMode(m)),
            HubHit::FanMode(f) => self.handle_view_action(ViewAction::SetFanMode(f)),
            HubHit::SetCharge(s, e) => self.handle_view_action(ViewAction::SetCharge(s, e)),
            HubHit::SetRapl(pl1, pl2) => {
                if self.laptop.rapl.writable {
                    self.laptop.rapl.pl1_w = i64::from(pl1);
                    self.laptop.rapl.pl2_w = i64::from(pl2);
                    self.redraw_hub();
                }
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(65)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                self.handle_view_action(ViewAction::SetRapl(pl1, pl2))
            }
            HubHit::KbdRgb(br, r, g, b) => {
                self.handle_view_action(ViewAction::SetKbdRgb(br, r, g, b))
            }
            HubHit::SetKbdBrightness(br) => {
                let r = self.laptop.keyboard.red.clamp(0, 255) as u8;
                let g = self.laptop.keyboard.green.clamp(0, 255) as u8;
                let b = self.laptop.keyboard.blue.clamp(0, 255) as u8;
                self.laptop.keyboard.brightness = i64::from(br);
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(60)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                self.handle_view_action(ViewAction::SetKbdRgb(br, r, g, b))
            }
            HubHit::ToggleFnLock => self.handle_view_action(ViewAction::ToggleFnLock),
            HubHit::SetBrightness(pct) => {
                self.laptop.backlight.percent = i64::from(pct);
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(55)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetBrightness { percent: pct });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            HubHit::SetVolume(pct) => {
                self.extras.volume_pct = pct;
                self.extras.volume_muted = pct == 0;
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(55)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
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
            HubHit::ToggleMute => {
                self.extras.volume_muted = !self.extras.volume_muted;
                self.redraw_hub();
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
            HubHit::SetMicVolume(pct) => {
                self.audio.source_vol_pct = pct;
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(65)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                Self::audio_rpc_task(Request::AudioSetSourceVolume { percent: pct })
            }
            HubHit::SetStreamVolume(id, pct) => {
                if let Some(st) = self.audio.streams.iter_mut().find(|s| s.id == id) {
                    st.volume_pct = pct;
                }
                self.redraw_hub();
                if dragging
                    && Instant::now().saturating_duration_since(self.eq_last_push)
                        < Duration::from_millis(65)
                {
                    return Task::none();
                }
                self.eq_last_push = Instant::now();
                Self::audio_rpc_task(Request::AudioSetStreamVolume { id, percent: pct })
            }
            HubHit::ToggleStreamMute(id) => {
                if let Some(st) = self.audio.streams.iter_mut().find(|s| s.id == id) {
                    st.muted = !st.muted;
                }
                self.redraw_hub();
                Self::audio_rpc_task(Request::AudioToggleStreamMute { id })
            }
            HubHit::SelectSink(name) => {
                Self::audio_rpc_task(Request::AudioSetDefaultSink { name })
            }
            HubHit::SelectSource(name) => {
                Self::audio_rpc_task(Request::AudioSetDefaultSource { name })
            }
            HubHit::LoadPreset(name) => {
                self.audio.easyeffects.active_preset = name.clone();
                self.audio.easyeffects.bypassed = false;
                self.redraw_hub();
                Self::audio_rpc_task(Request::AudioLoadEasyEffectsPreset { name })
            }
            HubHit::ApplyCurve(curve) => self.handle_view_action(ViewAction::MediaApplyCurve(curve)),
            HubHit::MediaToggle => self.handle_view_action(ViewAction::MediaToggle),
            HubHit::MediaPrev => self.handle_view_action(ViewAction::MediaPrev),
            HubHit::MediaNext => self.handle_view_action(ViewAction::MediaNext),
            HubHit::RunCommand(cmd) => {
                if cmd == "ocr" {
                    return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                        panel: "screenshot".into(),
                        title: Some("ocr".into()),
                        value: None,
                    }));
                }
                self.handle_view_action(ViewAction::RunCommand(cmd))
            }
            HubHit::FocusWorkspace(id) => self.handle_view_action(ViewAction::FocusWorkspace(id)),
            HubHit::FocusWindow(id) => self.handle_view_action(ViewAction::FocusWindow(id)),
        }
    }

    pub(super) fn handle_view_action(&mut self, act: ViewAction) -> Task<DaemonMsg> {
        match act {
            ViewAction::Noop => Task::none(),
            ViewAction::CloseBarPopup => {
                self.tray_menu_target = None;
                self.tray_menu_entries.clear();
                self.bar_popup_anim.close(Instant::now());
                Task::none()
            }
            ViewAction::SetPowerMode(m) => {
                self.laptop.mode = m.clone();
                self.redraw_hub();
                Task::perform(
                    async move {
                        if let Err(e) = rpc(&Request::LaptopSetMode { mode: m }) {
                            eprintln!("[wibu-ui] set_mode failed: {e}");
                        }
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetFanMode(f) => {
                self.laptop.fan_mode = f.clone();
                self.redraw_hub();
                Task::perform(
                    async move {
                        if let Err(e) = rpc(&Request::LaptopSetFan { fan_mode: f }) {
                            eprintln!("[wibu-ui] set_fan failed: {e}");
                        }
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetKbdRgb(brightness, r, g, b) => {
                self.laptop.keyboard.brightness = brightness as i64;
                self.laptop.keyboard.red = r as i64;
                self.laptop.keyboard.green = g as i64;
                self.laptop.keyboard.blue = b as i64;
                self.redraw_hub();
                Task::perform(
                    async move {
                        if let Err(e) = rpc(&Request::LaptopSetKbd { brightness, r, g, b }) {
                            eprintln!("[wibu-ui] set_kbd failed: {e}");
                        }
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::ToggleFnLock => {
                let next = !self.laptop.keyboard.fn_lock;
                self.laptop.keyboard.fn_lock = next;
                self.redraw_hub();
                Task::perform(
                    async move {
                        if let Err(e) = rpc(&Request::LaptopSetFnLock { enabled: next }) {
                            eprintln!("[wibu-ui] set_fn_lock failed: {e}");
                        }
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetCharge(start, end) => {
                self.laptop.battery.charge_start = start as i64;
                self.laptop.battery.charge_end = end as i64;
                self.redraw_hub();
                Task::perform(
                    async move {
                        if let Err(e) = rpc(&Request::LaptopSetCharge { start, end }) {
                            eprintln!("[wibu-ui] set_charge failed: {e}");
                        }
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetRapl(pl1_w, pl2_w) => {
                if self.laptop.rapl.writable {
                    self.laptop.rapl.pl1_w = i64::from(pl1_w);
                    self.laptop.rapl.pl2_w = i64::from(pl2_w);
                    self.redraw_hub();
                }
                Task::perform(
                    async move {
                        match rpc(&Request::LaptopSetPowerLimit { pl1_w, pl2_w }) {
                            Ok(wibu_proto::Response::Error { message }) => {
                                eprintln!("[wibu-ui] set_rapl error: {message}");
                                let _ = std::process::Command::new("notify-send")
                                    .args(["-a", "Wibu-Shell", "CPU Cap", &message])
                                    .status();
                            }
                            Err(e) => eprintln!("[wibu-ui] set_rapl failed: {e}"),
                            _ => {}
                        }
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::FocusWorkspace(id) => {
                // Optimistic instant highlight before RPC completes
                for ws in &mut self.niri.workspaces {
                    ws.is_focused = ws.id == id;
                    ws.is_active = ws.id == id;
                }
                self.refresh_active_icon();
                if self.hub_vis {
                    self.redraw_hub();
                }
                Task::perform(
                    async move {
                        let _ = rpc(&Request::NiriFocusWorkspace { id });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::FocusWindow(id) => {
                for w in &mut self.niri.windows {
                    w.is_focused = w.id == id;
                }
                self.refresh_active_icon();
                if self.hub_vis {
                    self.redraw_hub();
                }
                Task::perform(
                    async move {
                        let _ = rpc(&Request::NiriFocusWindow { id });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::CloseWindow(id) => {
                self.niri.windows.retain(|w| w.id != id);
                self.dock.rebuild_items(&self.launcher.apps, &self.niri);
                self.refresh_active_icon();
                Task::perform(
                    async move {
                        let _ = rpc(&Request::NiriCloseWindow { id });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::MediaToggle => {
                self.extras.media_playing = !self.extras.media_playing;
                self.redraw_hub();
                let pref = self.media_player_pref.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut cmd = Command::new("playerctl");
                            if let Some(p) = pref.as_deref().filter(|s| !s.is_empty()) {
                                cmd.args(["-p", p]);
                            }
                            let _ = cmd.arg("play-pause").status();
                            gather_extras_for_player(pref.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::MediaPrev => {
                let pref = self.media_player_pref.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut cmd = Command::new("playerctl");
                            if let Some(p) = pref.as_deref().filter(|s| !s.is_empty()) {
                                cmd.args(["-p", p]);
                            }
                            let _ = cmd.arg("previous").status();
                            std::thread::sleep(Duration::from_millis(80));
                            gather_extras_for_player(pref.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::MediaNext => {
                let pref = self.media_player_pref.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut cmd = Command::new("playerctl");
                            if let Some(p) = pref.as_deref().filter(|s| !s.is_empty()) {
                                cmd.args(["-p", p]);
                            }
                            let _ = cmd.arg("next").status();
                            std::thread::sleep(Duration::from_millis(80));
                            gather_extras_for_player(pref.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::MediaSeek(frac) => {
                if self.extras.media_len_secs == 0 {
                    return Task::none();
                }
                let target_secs = ((self.extras.media_len_secs as f32) * frac.clamp(0.0, 1.0))
                    .round() as u64;
                self.extras.media_pos_secs = target_secs;
                let pref = self.media_player_pref.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut cmd = Command::new("playerctl");
                            if let Some(p) = pref.as_deref().filter(|s| !s.is_empty()) {
                                cmd.args(["-p", p]);
                            }
                            let _ = cmd
                                .args(["position", &target_secs.to_string()])
                                .status();
                            gather_extras_for_player(pref.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::MediaCyclePlayer => {
                if self.extras.media_players.len() > 1 {
                    let cur = self
                        .media_player_pref
                        .as_deref()
                        .unwrap_or(&self.extras.media_player);
                    let idx = self
                        .extras
                        .media_players
                        .iter()
                        .position(|p| p == cur || p.starts_with(cur))
                        .unwrap_or(0);
                    let next = self.extras.media_players[(idx + 1) % self.extras.media_players.len()].clone();
                    self.media_player_pref = Some(next);
                    return self.refresh_extras_task();
                }
                Task::none()
            }
            ViewAction::MediaSelectPlayer(p) => {
                self.media_player_pref = Some(p);
                self.refresh_extras_task()
            }
            ViewAction::MediaToggleEq => {
                self.media_eq_open = !self.media_eq_open;
                if self.media_eq_open {
                    self.media_lyrics_open = false;
                    return Self::fetch_audio_task();
                }
                Task::none()
            }
            ViewAction::MediaToggleLyrics => {
                self.media_lyrics_open = !self.media_lyrics_open;
                if self.media_lyrics_open {
                    self.media_eq_open = false;
                    return self.maybe_fetch_lyrics(false);
                }
                Task::none()
            }
            ViewAction::MediaLyricsRefresh => self.maybe_fetch_lyrics(true),
            ViewAction::MediaLyricsNudge(delta_ms) => {
                let track_key = self.lyrics.track_key.clone();
                if track_key.is_empty() {
                    return Task::none();
                }
                self.lyrics.offset_ms = (self.lyrics.offset_ms + delta_ms).clamp(-15_000, 15_000);
                Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = rpc(&Request::LyricsNudge {
                                track_key,
                                delta_ms,
                            });
                        })
                        .await;
                    },
                    |()| DaemonMsg::Noop,
                )
            }
            ViewAction::MediaToggleFloatingLyrics => {
                let next = !self.lyrics_hud_vis;
                self.set_lyrics_hud_visible(next)
            }
            ViewAction::MediaRecognizeSong => {
                if self.shazam_busy {
                    return Task::none();
                }
                self.shazam_busy = true;
                Self::send_toast_bg(
                    "Music Recognition".into(),
                    "Mendengarkan audio desktop selama 7 detik...".into(),
                );
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| match rpc(&Request::MusicRecognize) {
                            Ok(Response::Ok { message }) => Ok(message),
                            Ok(Response::Error { message }) => Err(message),
                            _ => Err("Gagal menghubungi daemon audio".into()),
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    DaemonMsg::ShazamDone,
                )
            }
            ViewAction::MediaSetEqTab(tab) => {
                self.media_eq_tab = tab;
                Self::fetch_audio_task()
            }
            ViewAction::MediaToggleBypass => {
                let next = !self.audio.easyeffects.bypassed;
                self.audio.easyeffects.bypassed = next;
                Self::audio_rpc_task(Request::AudioSetEasyEffectsBypass { bypassed: next })
            }
            ViewAction::MediaLoadPreset(name) => {
                self.audio.easyeffects.active_preset = name.clone();
                self.audio.easyeffects.bypassed = false;
                Self::audio_rpc_task(Request::AudioLoadEasyEffectsPreset { name })
            }
            ViewAction::MediaSetBand(idx, gain, commit) => {
                if self.audio.easyeffects.bands.len() < 10 {
                    let defs = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
                    self.audio.easyeffects.bands = defs
                        .into_iter()
                        .map(|freq| wibu_proto::EqBand { freq, gain: 0.0, q: 1.414 })
                        .collect();
                }
                if let Some(b) = self.audio.easyeffects.bands.get_mut(idx) {
                    b.gain = gain.clamp(-12.0, 12.0);
                }
                let now = Instant::now();
                if commit || now.saturating_duration_since(self.eq_last_push) >= Duration::from_millis(180) {
                    self.eq_last_push = now;
                    return Self::audio_rpc_task(Request::AudioApplyEq {
                        input_gain: self.audio.easyeffects.input_gain,
                        bands: self.audio.easyeffects.bands.clone(),
                        save_as: None,
                    });
                }
                Task::none()
            }
            ViewAction::MediaSetPreamp(db, commit) => {
                self.audio.easyeffects.input_gain = db.clamp(-6.0, 6.0);
                let now = Instant::now();
                if commit || now.saturating_duration_since(self.eq_last_push) >= Duration::from_millis(180) {
                    self.eq_last_push = now;
                    return Self::audio_rpc_task(Request::AudioApplyEq {
                        input_gain: self.audio.easyeffects.input_gain,
                        bands: self.audio.easyeffects.bands.clone(),
                        save_as: None,
                    });
                }
                Task::none()
            }
            ViewAction::MediaApplyCurve(curve) => {
                let (gains, preamp) = curve.gains_and_preamp();
                let defs = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
                let bands: Vec<wibu_proto::EqBand> = defs
                    .into_iter()
                    .enumerate()
                    .map(|(i, freq)| wibu_proto::EqBand {
                        freq,
                        gain: gains[i],
                        q: 1.414,
                    })
                    .collect();
                self.audio.easyeffects.active_preset = "Wibu Live EQ".into();
                self.audio.easyeffects.input_gain = preamp;
                self.audio.easyeffects.bands = bands.clone();
                self.audio.easyeffects.bypassed = false;
                if self.hub_vis {
                    self.redraw_hub();
                }
                Self::audio_rpc_task(Request::AudioApplyEq {
                    input_gain: preamp,
                    bands,
                    save_as: None,
                })
            }
            ViewAction::MediaPresetSearch(q) => {
                self.media_preset_query = q;
                Task::none()
            }
            ViewAction::MediaPresetCategory(cat) => {
                self.media_preset_cat = cat;
                Task::none()
            }
            ViewAction::MediaOpenEasyEffects => {
                let _ = Command::new("easyeffects").spawn();
                self.bar_popup_anim.close(Instant::now());
                self.spectrum.clear();
                Task::none()
            }
            ViewAction::MediaToggleAutoEq => {
                let next_enabled = !self.audio.auto_eq.enabled;
                self.audio.auto_eq.enabled = next_enabled;
                let rules = self.audio.auto_eq.rules.clone();
                Self::audio_rpc_task(Request::AudioSetAutoEq {
                    enabled: next_enabled,
                    rules,
                })
            }
            ViewAction::MediaBindAutoEqCurrent => {
                let active_key = self.audio.auto_eq.active_device_key.clone();
                let active_label = self.audio.auto_eq.active_device_label.clone();
                let cur_preset = self.audio.easyeffects.active_preset.clone();
                if !active_key.is_empty() && !cur_preset.trim().is_empty() {
                    let mut rules = self.audio.auto_eq.rules.clone();
                    if let Some(slot) = rules.iter_mut().find(|r| r.match_key == active_key) {
                        slot.preset = cur_preset.clone();
                    } else {
                        rules.push(wibu_proto::AutoEqRule {
                            match_key: active_key,
                            label: active_label,
                            preset: cur_preset.clone(),
                        });
                    }
                    self.audio.auto_eq.enabled = true;
                    self.audio.auto_eq.rules = rules.clone();
                    return Self::audio_rpc_task(Request::AudioSetAutoEq {
                        enabled: true,
                        rules,
                    });
                }
                Task::none()
            }
            ViewAction::ToggleMic => {
                self.extras.mic_muted = !self.extras.mic_muted;
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("wpctl")
                                .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::CyclePowerMode => {
                let next = match self.laptop.mode.as_str() {
                    "battery" => "balanced",
                    "balanced" => "performance",
                    _ => "battery",
                }
                .to_string();
                self.handle_view_action(ViewAction::SetPowerMode(next))
            }
            ViewAction::ToggleBarPopup(next) => {
                let now = Instant::now();
                if next == BarPopup::None {
                    self.bar_popup_anim.close(now);
                    return Task::none();
                }
                let close_others = self.close_competing_overlays("bar_popup");
                let was_active = self.bar_popup_anim.is_active();
                let opened = self.bar_popup_anim.toggle(next, now);
                let mut tasks = vec![close_others];
                if !was_active && self.bar_popup_anim.is_active() {
                    tasks.push(self.expand_bar_for_popup());
                }
                if let Some(target) = opened {
                    tasks.push(self.fetch_bar_popup_data(target));
                }
                Task::batch(tasks)
            }
            ViewAction::NotifyToggleDnd => {
                let next = !self.notify.snapshot.dnd;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            match rpc(&Request::NotifySetDnd { enabled: next }) {
                                Ok(Response::Notifications(s)) => s,
                                _ => NotificationSnapshot::default(),
                            }
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::NotificationsLoaded,
                )
            }
            ViewAction::NotifyClear => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| match rpc(&Request::NotifyClear) {
                        Ok(Response::Notifications(s)) => s,
                        _ => NotificationSnapshot::default(),
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::NotificationsLoaded,
            ),
            ViewAction::NotifyDismiss(id) => Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || match rpc(&Request::NotifyDismiss { id }) {
                        Ok(Response::Notifications(s)) => s,
                        _ => NotificationSnapshot::default(),
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::NotificationsLoaded,
            ),
            ViewAction::WeatherSetTab(t) => {
                self.weather_tab = t;
                Task::none()
            }
            ViewAction::WeatherSetHourly(h) => {
                self.weather_hourly = h;
                Task::none()
            }
            ViewAction::WeatherRefresh => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        refresh_weather_cache(true);
                        gather_extras()
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::ExtrasLoaded,
            ),
            ViewAction::CalMonthDelta(delta) => {
                self.cal_month_offset = (self.cal_month_offset + delta).clamp(-60, 60);
                Task::none()
            }
            ViewAction::CalMonthReset => {
                self.cal_month_offset = 0;
                Task::none()
            }
            ViewAction::TrayActivate {
                service,
                path,
                secondary,
            } => {
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = rpc(&Request::TrayActivate {
                                service,
                                path,
                                secondary,
                            });
                        })
                        .await;
                    },
                    |()| DaemonMsg::Noop,
                )
            }
            ViewAction::TrayOpenMenu {
                service,
                menu_path,
                title,
            } => {
                self.tray_menu_target = Some((service.clone(), menu_path.clone(), title));
                self.tray_menu_entries.clear();
                let mut tasks = Vec::new();
                if self.bar_popup_anim.highlighted() != Some(BarPopup::Tray) {
                    tasks.push(self.handle_view_action(ViewAction::ToggleBarPopup(BarPopup::Tray)));
                }
                let s2 = service.clone();
                let m2 = menu_path.clone();
                tasks.push(Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || match rpc(&Request::TrayGetMenu {
                            service: s2.clone(),
                            menu_path: m2.clone(),
                        }) {
                            Ok(Response::TrayMenu {
                                service,
                                menu_path,
                                entries,
                            }) => (service, menu_path, entries),
                            _ => (s2, m2, Vec::new()),
                        })
                        .await
                        .unwrap_or_else(|_| (service, menu_path, Vec::new()))
                    },
                    |(s, m, e)| DaemonMsg::TrayMenuLoaded(s, m, e),
                ));
                Task::batch(tasks)
            }
            ViewAction::TrayMenuClick {
                service,
                menu_path,
                id,
            } => {
                self.tray_menu_target = None;
                self.tray_menu_entries.clear();
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            let _ = rpc(&Request::TrayMenuClick {
                                service,
                                menu_path,
                                id,
                            });
                        })
                        .await;
                    },
                    |()| DaemonMsg::Noop,
                )
            }
            ViewAction::TrayMenuBack => {
                self.tray_menu_target = None;
                self.tray_menu_entries.clear();
                Task::none()
            }
            ViewAction::TrayTogglePin(id) => Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || match rpc(&Request::TrayTogglePin { id }) {
                        Ok(Response::Tray(t)) => t,
                        _ => TraySnapshot::default(),
                    })
                    .await
                    .unwrap_or_default()
                },
                DaemonMsg::TrayLoaded,
            ),
            ViewAction::UpdatesRefresh => {
                self.updates.check_state = "checking".into();
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| match rpc(&Request::UpdatesRefresh) {
                            Ok(Response::Updates(u)) => u,
                            _ => UpdatesSnapshot::default(),
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::UpdatesLoaded,
                )
            }
            ViewAction::UpdatesUpgrade => {
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                let setup_bin = std::env::var_os("HOME")
                    .map(|h| std::path::PathBuf::from(h).join(".local/bin/wibu-setup"))
                    .filter(|p| p.is_file())
                    .unwrap_or_else(|| std::path::PathBuf::from("wibu-setup"));
                let _ = Command::new("alacritty")
                    .args(["-T", "Wibu-Shell · System Upgrade", "-e"])
                    .arg(setup_bin)
                    .args(["upgrade-system", "--pause"])
                    .spawn();
                Task::none()
            }
            ViewAction::UpdatesSelfUpdate => {
                if self.bar_popup_anim.is_open_or_opening() {
                    self.bar_popup_anim.close(Instant::now());
                }
                let setup_bin = std::env::var_os("HOME")
                    .map(|h| std::path::PathBuf::from(h).join(".local/bin/wibu-setup"))
                    .filter(|p| p.is_file())
                    .unwrap_or_else(|| std::path::PathBuf::from("wibu-setup"));
                let _ = Command::new("alacritty")
                    .args(["-T", "Wibu-Shell · Self Update", "-e"])
                    .arg(setup_bin)
                    .args(["update", "--pause"])
                    .spawn();
                Task::none()
            }
            ViewAction::SwitchKbLayout => Task::perform(
                async {
                    let _ = tokio::task::spawn_blocking(|| {
                        let _ = rpc(&Request::NiriSwitchLayout {
                            next: true,
                            index: None,
                        });
                    })
                    .await;
                },
                |()| DaemonMsg::NiriEvent,
            ),
            ViewAction::OpenEqPad => self.toggle_eq_pad(),
            ViewAction::RunCommand(cmd) => {
                if cmd == "screenshot" {
                    return self.update(DaemonMsg::IpcRequest(Request::UiShow {
                        panel: "screenshot".into(),
                        title: None,
                        value: None,
                    }));
                }
                run_desktop_cmd(cmd);
                Task::none()
            }
            ViewAction::Power(p) => {
                if self.power_vis {
                    self.power.start_close_animation();
                    self.power_cache.clear();
                }
                let scrim = self.sync_scrim();
                let curtain = self.trigger_power_curtain(p, None);
                Task::batch([scrim, curtain])
            }
            ViewAction::OpenLauncher => {
                self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "launcher".into(),
                    title: None,
                    value: None,
                }))
            }
            ViewAction::OpenHub => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "control".into(),
                title: None,
                value: None,
            })),
            ViewAction::OpenHubNet => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "control".into(),
                title: Some("net".into()),
                value: None,
            })),
            ViewAction::OpenWallpaperStudio => self.toggle_wallpapers(),
            ViewAction::OpenSettings => self.toggle_settings(),
            ViewAction::AdjustVolume(delta) => {
                let next = (self.extras.volume_pct as i16 + i16::from(delta)).clamp(0, 150) as u8;
                self.extras.volume_pct = next;
                self.extras.volume_muted = next == 0;
                let pct_str = format!("{next}%");
                let osd = self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "osd".into(),
                    title: Some("Volume".into()),
                    value: Some(next),
                }));
                let set = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let _ = Command::new("wpctl")
                                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
                                .status();
                            let _ = Command::new("wpctl")
                                .args(["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", &pct_str])
                                .status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                );
                Task::batch([osd, set])
            }
            ViewAction::ToggleSpeakerMute => {
                let next_muted = !self.extras.volume_muted;
                self.extras.volume_muted = next_muted;
                let osd = self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "osd".into(),
                    title: Some(if next_muted { "Mute".into() } else { "Volume".into() }),
                    value: Some(if next_muted { 0 } else { self.extras.volume_pct }),
                }));
                let set = Task::perform(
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
                );
                Task::batch([osd, set])
            }
            ViewAction::AdjustBrightness(delta) => {
                let cur = self.laptop.backlight.percent;
                let step = if delta > 0 {
                    if cur < 10 { 1 } else { i64::from(delta) }
                } else if cur <= 10 {
                    -1
                } else {
                    i64::from(delta)
                };
                let next = (cur + step).clamp(1, 100) as u8;
                self.laptop.backlight.percent = i64::from(next);
                let osd = self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "osd".into(),
                    title: Some("Brightness".into()),
                    value: Some(next),
                }));
                let set = Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetBrightness { percent: next });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                );
                Task::batch([osd, set])
            }
            ViewAction::StepWorkspace(delta) => {
                if self.niri.workspaces.is_empty() {
                    return Task::none();
                }
                let cur = self
                    .niri
                    .workspaces
                    .iter()
                    .position(|w| w.is_focused || w.is_active)
                    .unwrap_or(0);
                let len = self.niri.workspaces.len() as isize;
                let next_idx = ((cur as isize + isize::from(delta)).rem_euclid(len)) as usize;
                let target_id = self.niri.workspaces[next_idx].id;
                self.handle_view_action(ViewAction::FocusWorkspace(target_id))
            }
            ViewAction::OpenPowerMenu => {
                self.update(DaemonMsg::IpcRequest(Request::UiShow {
                    panel: "powermenu".into(),
                    title: None,
                    value: None,
                }))
            }
            ViewAction::Close => {
                if self.power_vis {
                    self.power.start_close_animation();
                    self.power_cache.clear();
                }
                if self.hub_vis {
                    self.hub.start_close_animation();
                    self.hub_cache.clear();
                }
                self.sync_scrim()
            }
        }
    }
}
