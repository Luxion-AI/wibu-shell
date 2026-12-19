use crate::config::{UiConfig, load_ui_config};
use crate::desktop_info::{DesktopExtras, gather_extras, refresh_weather_cache_if_stale};
use crate::hub_screen::{HubHit, HubPhoneState};
use crate::ipc::{fetch_all_sync, fetch_apps_sync, rpc};
use crate::launcher::{LauncherFilter, LauncherState};
use crate::phone_renderer::PhoneUiEvent;
use crate::phone_screen::PhoneHit;
use crate::power_screen::PowerPhoneState;
use crate::sticker_ui::{OsdState, ViewAction, view_bar, view_osd};
use crate::{handle_hub_key, handle_launcher_key, handle_power_key, run_desktop_cmd, run_power_action};
use iced::futures::SinkExt;
use iced::keyboard;
use iced::widget::{Space, canvas};
use iced::window::Id;
use iced::{Color, Element, Subscription, Task};
use iced_layershell::build_pattern::daemon;
use iced_layershell::reexport::{
    Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption,
};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use iced_runtime::Action as RuntimeAction;
use iced_runtime::window::Action as WindowAction;
use std::collections::HashMap;
use std::process::Command;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use wibu_proto::{
    AppEntry, LaptopStatus, NiriSnapshot, Request, Response, ThemePalette, ui_socket_path,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum WindowKind {
    Warmup,
    Launcher,
    Hub,
    PowerMenu,
    Bar,
    Osd,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum DaemonMsg {
    WarmupDone(Id),
    WindowOpened(Id),
    IpcRequest(Request),
    AnimTick(std::time::Instant),
    EqTick,
    MetricsTick,
    RefreshHub,
    RefreshExtras,
    RefreshWeather,
    DataLoaded(ThemePalette, LaptopStatus, NiriSnapshot),
    ExtrasLoaded(DesktopExtras),
    AppsRefreshed(Vec<AppEntry>),
    Action(ViewAction),
    PhoneUi(PhoneUiEvent),
    HubUi(PhoneUiEvent),
    PowerUi(PhoneUiEvent),
    IcedEvent(iced::Event),
    OsdTimeout(u64),
    WindowClosed(Id),
}

struct WibuUiDaemon {
    ui_cfg: UiConfig,
    palette: ThemePalette,
    laptop: LaptopStatus,
    niri: NiriSnapshot,
    extras: DesktopExtras,
    launcher: LauncherState,
    hub: HubPhoneState,
    power: PowerPhoneState,
    osd: OsdState,
    windows: HashMap<Id, WindowKind>,
    osd_seq: u64,
    eq_phase: f32,
    launcher_cache: canvas::Cache,
    hub_cache: canvas::Cache,
    power_cache: canvas::Cache,
    osd_cache: canvas::Cache,
}

impl WibuUiDaemon {
    fn new() -> (Self, Task<DaemonMsg>) {
        let ui_cfg = load_ui_config();
        let (palette, laptop, niri) = fetch_all_sync();
        let apps = fetch_apps_sync();
        let extras = DesktopExtras::default();
        let flat = ui_cfg.depth_effect == "flat";
        let launcher = LauncherState::new(apps, &palette, flat);
        let hub = HubPhoneState::new(&palette, &laptop, &niri, &extras, flat);
        let power = PowerPhoneState::new(&palette, &laptop, flat);
        let osd = OsdState::new();

        let warm_id = Id::unique();
        let mut windows = HashMap::new();
        windows.insert(warm_id, WindowKind::Warmup);
        let warm_open = Task::done(DaemonMsg::NewLayerShell {
            settings: NewLayerShellSettings {
                size: Some((1, 1)),
                exclusive_zone: None,
                anchor: Anchor::Top | Anchor::Left,
                layer: Layer::Background,
                margin: None,
                keyboard_interactivity: KeyboardInteractivity::None,
                output_option: OutputOption::Active,
                events_transparent: true,
                ..Default::default()
            },
            id: warm_id,
        });
        let warm_close = Task::perform(tokio::time::sleep(Duration::from_millis(350)), move |_| {
            DaemonMsg::WarmupDone(warm_id)
        });
        let init_extras = Task::perform(
            async {
                tokio::task::spawn_blocking(|| {
                    refresh_weather_cache_if_stale();
                    gather_extras()
                })
                .await
                .unwrap_or_default()
            },
            DaemonMsg::ExtrasLoaded,
        );

        (
            Self {
                ui_cfg,
                palette,
                laptop,
                niri,
                extras,
                launcher,
                hub,
                power,
                osd,
                windows,
                osd_seq: 0,
                eq_phase: 0.0,
                launcher_cache: canvas::Cache::default(),
                hub_cache: canvas::Cache::default(),
                power_cache: canvas::Cache::default(),
                osd_cache: canvas::Cache::default(),
            },
            Task::batch([warm_open, warm_close, init_extras]),
        )
    }

    fn namespace() -> String {
        String::from("wibu-shell")
    }

    fn find_window(&self, pred: impl Fn(&WindowKind) -> bool) -> Option<Id> {
        self.windows.iter().find_map(|(&id, k)| pred(k).then_some(id))
    }

    fn close_window(&mut self, id: Id) -> Task<DaemonMsg> {
        self.windows.remove(&id);
        iced_runtime::task::effect(RuntimeAction::Window(WindowAction::Close(id)))
    }

    fn subscription(&self) -> Subscription<DaemonMsg> {
        let mut subs = vec![
            Subscription::run(ui_ipc_stream),
            iced::time::every(Duration::from_secs(900)).map(|_| DaemonMsg::RefreshWeather),
        ];

        let has_interactive = self
            .windows
            .values()
            .any(|k| !matches!(k, WindowKind::Warmup | WindowKind::Osd));
        if has_interactive {
            subs.push(iced::event::listen().map(DaemonMsg::IcedEvent));
        }

        let launcher_open = self.find_window(|k| matches!(k, WindowKind::Launcher)).is_some();
        let hub_open = self.find_window(|k| matches!(k, WindowKind::Hub)).is_some();
        let power_open = self.find_window(|k| matches!(k, WindowKind::PowerMenu)).is_some();
        let osd_open = self.find_window(|k| matches!(k, WindowKind::Osd)).is_some();
        let bar_open = self.find_window(|k| matches!(k, WindowKind::Bar)).is_some();

        if launcher_open || hub_open || power_open || osd_open {
            subs.push(iced::window::open_events().map(DaemonMsg::WindowOpened));
        }

        let any_anim = (launcher_open && self.launcher.has_active_animation())
            || (hub_open && self.hub.has_active_animation())
            || (power_open && self.power.has_active_animation())
            || (osd_open && self.osd.has_active_animation());
        if any_anim {
            subs.push(iced::window::frames().map(DaemonMsg::AnimTick));
        } else if launcher_open {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| DaemonMsg::MetricsTick));
        }

        if hub_open || bar_open {
            subs.push(iced::time::every(Duration::from_secs(2)).map(|_| DaemonMsg::RefreshHub));
            subs.push(iced::time::every(Duration::from_secs(3)).map(|_| DaemonMsg::RefreshExtras));
        }
        if bar_open && self.extras.media_playing {
            subs.push(iced::time::every(Duration::from_millis(125)).map(|_| DaemonMsg::EqTick));
        }

        Subscription::batch(subs)
    }

    fn refresh_extras_task(&self) -> Task<DaemonMsg> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(gather_extras)
                    .await
                    .unwrap_or_default()
            },
            DaemonMsg::ExtrasLoaded,
        )
    }

    fn update(&mut self, message: DaemonMsg) -> Task<DaemonMsg> {
        match message {
            DaemonMsg::WarmupDone(id) => self.close_window(id),
            DaemonMsg::WindowOpened(id) => {
                let now = std::time::Instant::now();
                match self.windows.get(&id) {
                    Some(WindowKind::Launcher) => self.launcher.notify_surface_ready(now),
                    Some(WindowKind::Hub) => self.hub.notify_surface_ready(now),
                    Some(WindowKind::PowerMenu) => self.power.notify_surface_ready(now),
                    Some(WindowKind::Osd) => self.osd.notify_surface_ready(now),
                    _ => {}
                }
                Task::none()
            }
            DaemonMsg::WindowClosed(id) => {
                self.windows.remove(&id);
                Task::none()
            }
            DaemonMsg::IpcRequest(req) => match req {
                Request::UiShow { panel, title, value } => match panel.as_str() {
                    "launcher" => {
                        if self.find_window(|k| matches!(k, WindowKind::Launcher)).is_some() {
                            if !self.launcher.is_closing() {
                                self.launcher.start_close_animation();
                                self.launcher_cache.clear();
                            }
                            return Task::none();
                        }
                        let id = Id::unique();
                        self.windows.insert(id, WindowKind::Launcher);
                        self.launcher.start_open_animation(&self.palette);
                        self.launcher_cache.clear();
                        let open = Task::done(DaemonMsg::NewLayerShell {
                            settings: NewLayerShellSettings {
                                size: Some((740, 840)),
                                exclusive_zone: Some(-1),
                                anchor: Anchor::Bottom,
                                layer: Layer::Overlay,
                                margin: Some((0, 0, 0, 0)),
                                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                                output_option: OutputOption::Active,
                                events_transparent: false,
                                ..Default::default()
                            },
                            id,
                        });
                        let refresh_data = Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                            DaemonMsg::DataLoaded(p, l, n)
                        });
                        let refresh_apps =
                            Task::perform(async { fetch_apps_sync() }, DaemonMsg::AppsRefreshed);
                        Task::batch([open, refresh_data, refresh_apps])
                    }
                    "control" | "hub" | "phone" => {
                        if self.find_window(|k| matches!(k, WindowKind::Hub)).is_some() {
                            if !self.hub.is_closing() {
                                self.hub.start_close_animation();
                                self.hub_cache.clear();
                            }
                            return Task::none();
                        }
                        let id = Id::unique();
                        self.windows.insert(id, WindowKind::Hub);
                        self.hub
                            .start_open_animation(&self.palette, &self.laptop, &self.niri, &self.extras);
                        self.hub_cache.clear();
                        let open = Task::done(DaemonMsg::NewLayerShell {
                            settings: NewLayerShellSettings {
                                size: Some((920, 560)),
                                exclusive_zone: Some(-1),
                                anchor: Anchor::Bottom | Anchor::Right,
                                layer: Layer::Overlay,
                                margin: Some((0, 12, 0, 0)),
                                keyboard_interactivity: KeyboardInteractivity::OnDemand,
                                output_option: OutputOption::Active,
                                events_transparent: false,
                                ..Default::default()
                            },
                            id,
                        });
                        let refresh = Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                            DaemonMsg::DataLoaded(p, l, n)
                        });
                        Task::batch([open, refresh, self.refresh_extras_task()])
                    }
                    "powermenu" => {
                        if self.find_window(|k| matches!(k, WindowKind::PowerMenu)).is_some() {
                            if !self.power.is_closing() {
                                self.power.start_close_animation();
                                self.power_cache.clear();
                            }
                            return Task::none();
                        }
                        let id = Id::unique();
                        self.windows.insert(id, WindowKind::PowerMenu);
                        self.power.start_open_animation(&self.palette, &self.laptop);
                        self.power_cache.clear();
                        let open = Task::done(DaemonMsg::NewLayerShell {
                            settings: NewLayerShellSettings {
                                size: Some((1360, 1080)),
                                exclusive_zone: Some(-1),
                                anchor: Anchor::empty(),
                                layer: Layer::Overlay,
                                margin: Some((0, 0, 0, 0)),
                                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                                output_option: OutputOption::Active,
                                events_transparent: false,
                                ..Default::default()
                            },
                            id,
                        });
                        let refresh = Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                            DaemonMsg::DataLoaded(p, l, n)
                        });
                        Task::batch([open, refresh])
                    }
                    "bar" => {
                        if let Some(id) = self.find_window(|k| matches!(k, WindowKind::Bar)) {
                            return self.close_window(id);
                        }
                        let id = Id::unique();
                        self.windows.insert(id, WindowKind::Bar);
                        let open = Task::done(DaemonMsg::NewLayerShell {
                            settings: NewLayerShellSettings {
                                size: Some((1896, 52)),
                                exclusive_zone: Some(50),
                                anchor: Anchor::Top | Anchor::Left | Anchor::Right,
                                layer: Layer::Top,
                                margin: Some((6, 12, 0, 12)),
                                keyboard_interactivity: KeyboardInteractivity::None,
                                output_option: OutputOption::Active,
                                events_transparent: false,
                                ..Default::default()
                            },
                            id,
                        });
                        let refresh = Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                            DaemonMsg::DataLoaded(p, l, n)
                        });
                        Task::batch([open, refresh, self.refresh_extras_task()])
                    }
                    "osd" => {
                        // Reuse existing OSD layer-shell window for instant, race-free updates.
                        let existing = self.find_window(|k| matches!(k, WindowKind::Osd));
                        self.osd_seq = self.osd_seq.wrapping_add(1);
                        let seq = self.osd_seq;
                        self.osd.trigger(
                            title.unwrap_or_else(|| "Volume".into()),
                            value,
                            existing.is_some(),
                        );
                        self.osd_cache.clear();

                        let ms = self.ui_cfg.osd_timeout_ms;
                        let timer = Task::perform(tokio::time::sleep(Duration::from_millis(ms)), move |_| {
                            DaemonMsg::OsdTimeout(seq)
                        });
                        if existing.is_some() {
                            timer
                        } else {
                            let id = Id::unique();
                            self.windows.insert(id, WindowKind::Osd);
                            let open = Task::done(DaemonMsg::NewLayerShell {
                                settings: NewLayerShellSettings {
                                    size: Some((400, 176)),
                                    exclusive_zone: Some(-1),
                                    anchor: Anchor::Top,
                                    layer: Layer::Overlay,
                                    margin: Some((0, 0, 0, 0)),
                                    keyboard_interactivity: KeyboardInteractivity::None,
                                    output_option: OutputOption::Active,
                                    events_transparent: true,
                                    ..Default::default()
                                },
                                id,
                            });
                            Task::batch([open, timer])
                        }
                    }
                    _ => Task::none(),
                },
                Request::UiClose { panel } => {
                    let targets: Vec<Id> = self
                        .windows
                        .iter()
                        .filter_map(|(&id, k)| match (panel.as_deref(), k) {
                            (_, WindowKind::Warmup) => None,
                            (None, _) => Some(id),
                            (Some("launcher"), WindowKind::Launcher)
                            | (Some("control" | "hub" | "phone"), WindowKind::Hub)
                            | (Some("powermenu"), WindowKind::PowerMenu)
                            | (Some("bar"), WindowKind::Bar)
                            | (Some("osd"), WindowKind::Osd) => Some(id),
                            _ => None,
                        })
                        .collect();
                    let tasks: Vec<Task<DaemonMsg>> =
                        targets.into_iter().map(|id| self.close_window(id)).collect();
                    Task::batch(tasks)
                }
                _ => Task::none(),
            },
            DaemonMsg::OsdTimeout(seq) => {
                if seq == self.osd_seq && self.find_window(|k| matches!(k, WindowKind::Osd)).is_some() {
                    self.osd.start_close_animation();
                    self.osd_cache.clear();
                }
                Task::none()
            }
            DaemonMsg::AnimTick(now) => {
                let mut tasks = Vec::new();
                if self.find_window(|k| matches!(k, WindowKind::Launcher)).is_some() {
                    let res = self.launcher.step_animations(now, &self.palette);
                    if res.changed_chassis {
                        self.launcher_cache.clear();
                    }
                    if res.finished_close
                        && let Some(id) = self.find_window(|k| matches!(k, WindowKind::Launcher))
                    {
                        tasks.push(self.close_window(id));
                    }
                }
                if self.find_window(|k| matches!(k, WindowKind::Hub)).is_some() {
                    let (changed, finished) = self.hub.step_animations(now);
                    if changed {
                        self.hub_cache.clear();
                    }
                    if finished
                        && let Some(id) = self.find_window(|k| matches!(k, WindowKind::Hub))
                    {
                        tasks.push(self.close_window(id));
                    }
                }
                if self.find_window(|k| matches!(k, WindowKind::PowerMenu)).is_some() {
                    let (changed, finished) = self.power.step_animations(now);
                    if changed {
                        self.power_cache.clear();
                    }
                    if finished
                        && let Some(id) = self.find_window(|k| matches!(k, WindowKind::PowerMenu))
                    {
                        tasks.push(self.close_window(id));
                    }
                }
                if self.find_window(|k| matches!(k, WindowKind::Osd)).is_some() {
                    let (changed, finished) = self.osd.step_animations(now);
                    if changed {
                        self.osd_cache.clear();
                    }
                    if finished
                        && let Some(id) = self.find_window(|k| matches!(k, WindowKind::Osd))
                    {
                        tasks.push(self.close_window(id));
                    }
                }
                Task::batch(tasks)
            }
            DaemonMsg::EqTick => {
                self.eq_phase += 0.125;
                Task::none()
            }
            DaemonMsg::MetricsTick => {
                if self.find_window(|k| matches!(k, WindowKind::Launcher)).is_some() {
                    self.launcher.tick_metrics(&self.palette);
                }
                Task::none()
            }
            DaemonMsg::RefreshHub => Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                DaemonMsg::DataLoaded(p, l, n)
            }),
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
            DaemonMsg::DataLoaded(p, l, n) => {
                self.palette = p;
                self.laptop = l;
                self.niri = n;
                if self.find_window(|k| matches!(k, WindowKind::Launcher)).is_some() {
                    self.launcher.redraw_screen(&self.palette);
                }
                if self.find_window(|k| matches!(k, WindowKind::Hub)).is_some() {
                    self.hub
                        .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
                }
                if self.find_window(|k| matches!(k, WindowKind::PowerMenu)).is_some() {
                    self.power.redraw(&self.palette, &self.laptop);
                }
                if self.find_window(|k| matches!(k, WindowKind::Osd)).is_some() {
                    self.osd_cache.clear();
                }
                Task::none()
            }
            DaemonMsg::ExtrasLoaded(ex) => {
                self.extras = ex;
                if self.find_window(|k| matches!(k, WindowKind::Hub)).is_some() {
                    self.hub
                        .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
                }
                Task::none()
            }
            DaemonMsg::AppsRefreshed(apps) => {
                self.launcher.set_apps(apps, &self.palette);
                Task::none()
            }
            DaemonMsg::Action(act) => self.handle_view_action(act),
            DaemonMsg::PhoneUi(ev) => {
                match ev {
                    PhoneUiEvent::HoverFace(face) => {
                        self.launcher.handle_hover(face, &self.palette);
                    }
                    PhoneUiEvent::ScrollWheel(dy) => {
                        self.launcher.handle_scroll(dy);
                    }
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
                        PhoneHit::CalcCard(res) => {
                            let _ = Command::new("wl-copy").arg(&res).spawn();
                            self.launcher.start_close_animation();
                            self.launcher_cache.clear();
                        }
                        PhoneHit::AppTile(idx) => {
                            self.launcher.selected_idx = idx;
                            if let Some(id) = self.launcher.selected_entry().map(|e| e.id.clone()) {
                                let _ = rpc(&Request::LauncherLaunch { id });
                                self.launcher.start_close_animation();
                                self.launcher_cache.clear();
                            }
                        }
                        PhoneHit::SearchBox | PhoneHit::None => {}
                    },
                }
                Task::none()
            }
            DaemonMsg::HubUi(ev) => match ev {
                PhoneUiEvent::HoverFace(face) => {
                    self.hub.handle_hover(
                        face,
                        &self.palette,
                        &self.laptop,
                        &self.niri,
                        &self.extras,
                    );
                    Task::none()
                }
                PhoneUiEvent::ScrollWheel(_) => Task::none(),
                PhoneUiEvent::ClickFace(fx, fy) => {
                    match HubPhoneState::hit_test(&self.palette, &self.niri, fx, fy) {
                        HubHit::OpenLauncher => self.handle_view_action(ViewAction::OpenLauncher),
                        HubHit::OpenPowerMenu => self.handle_view_action(ViewAction::OpenPowerMenu),
                        HubHit::PowerMode(m) => self.handle_view_action(ViewAction::SetPowerMode(m)),
                        HubHit::FanMode(f) => self.handle_view_action(ViewAction::SetFanMode(f)),
                        HubHit::SetBrightness(pct) => {
                            self.laptop.backlight.percent = pct as i64;
                            self.hub
                                .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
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
                            self.hub
                                .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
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
                            self.hub
                                .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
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
                        HubHit::MediaToggle => self.handle_view_action(ViewAction::MediaToggle),
                        HubHit::RunCommand(cmd) => {
                            self.handle_view_action(ViewAction::RunCommand(cmd))
                        }
                        HubHit::KbdRgb(br, r, g, b) => {
                            self.handle_view_action(ViewAction::SetKbdRgb(br, r, g, b))
                        }
                        HubHit::ToggleFnLock => self.handle_view_action(ViewAction::ToggleFnLock),
                        HubHit::SetCharge(s, e) => {
                            self.handle_view_action(ViewAction::SetCharge(s, e))
                        }
                        HubHit::FocusWorkspace(id) => {
                            self.handle_view_action(ViewAction::FocusWorkspace(id))
                        }
                        HubHit::FocusWindow(id) => {
                            self.handle_view_action(ViewAction::FocusWindow(id))
                        }
                        HubHit::None => Task::none(),
                    }
                }
            },
            DaemonMsg::PowerUi(ev) => match ev {
                PhoneUiEvent::HoverFace(face) => {
                    self.power.handle_hover(face, &self.palette, &self.laptop);
                    Task::none()
                }
                PhoneUiEvent::ScrollWheel(_) => Task::none(),
                PhoneUiEvent::ClickFace(fx, fy) => {
                    if let Some(idx) = PowerPhoneState::tile_at(fx, fy)
                        && let Some(act) =
                            self.power.trigger_index(idx, &self.palette, &self.laptop)
                    {
                        return self.handle_view_action(ViewAction::Power(act));
                    }
                    Task::none()
                }
            },
            DaemonMsg::IcedEvent(ev) => {
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) = ev
                {
                    if self.find_window(|k| matches!(k, WindowKind::PowerMenu)).is_some() {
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
                    if self.find_window(|k| matches!(k, WindowKind::Launcher)).is_some() {
                        if let Some(true) = handle_launcher_key(
                            &mut self.launcher,
                            &self.palette,
                            key.as_ref(),
                            modifiers,
                            text.as_deref(),
                        ) {
                            self.launcher.start_close_animation();
                            self.launcher_cache.clear();
                        }
                        return Task::none();
                    }
                    if self.find_window(|k| matches!(k, WindowKind::Hub)).is_some()
                        && let Some(true) = handle_hub_key(&mut self.hub, key.as_ref(), modifiers)
                    {
                        self.hub.start_close_animation();
                        self.hub_cache.clear();
                    }
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn handle_view_action(&mut self, act: ViewAction) -> Task<DaemonMsg> {
        match act {
            ViewAction::SetPowerMode(m) => {
                self.laptop.mode = m.clone();
                self.hub
                    .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetMode { mode: m });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetFanMode(f) => {
                self.laptop.fan_mode = f.clone();
                self.hub
                    .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetFan { fan_mode: f });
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
                self.hub
                    .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetKbd { brightness, r, g, b });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::ToggleFnLock => {
                let next = !self.laptop.keyboard.fn_lock;
                self.laptop.keyboard.fn_lock = next;
                self.hub
                    .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetFnLock { enabled: next });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::SetCharge(start, end) => {
                self.laptop.battery.charge_start = start as i64;
                self.laptop.battery.charge_end = end as i64;
                self.hub
                    .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetCharge { start, end });
                        fetch_all_sync()
                    },
                    |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                )
            }
            ViewAction::FocusWorkspace(id) => Task::perform(
                async move {
                    let _ = rpc(&Request::NiriFocusWorkspace { id });
                    fetch_all_sync()
                },
                |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
            ),
            ViewAction::FocusWindow(id) => Task::perform(
                async move {
                    let _ = rpc(&Request::NiriFocusWindow { id });
                    fetch_all_sync()
                },
                |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
            ),
            ViewAction::MediaToggle => {
                self.extras.media_playing = !self.extras.media_playing;
                self.hub
                    .redraw(&self.palette, &self.laptop, &self.niri, &self.extras);
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("playerctl").arg("play-pause").status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    DaemonMsg::ExtrasLoaded,
                )
            }
            ViewAction::RunCommand(cmd) => {
                run_desktop_cmd(cmd);
                Task::none()
            }
            ViewAction::Power(p) => {
                run_power_action(p);
                if self.find_window(|k| matches!(k, WindowKind::PowerMenu)).is_some() {
                    self.power.start_close_animation();
                    self.power_cache.clear();
                }
                Task::none()
            }
            ViewAction::OpenLauncher => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "launcher".into(),
                title: None,
                value: None,
            })),
            ViewAction::OpenHub => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "control".into(),
                title: None,
                value: None,
            })),
            ViewAction::OpenPowerMenu => self.update(DaemonMsg::IpcRequest(Request::UiShow {
                panel: "powermenu".into(),
                title: None,
                value: None,
            })),
            ViewAction::Close => {
                if self.find_window(|k| matches!(k, WindowKind::PowerMenu)).is_some() {
                    self.power.start_close_animation();
                    self.power_cache.clear();
                }
                if self.find_window(|k| matches!(k, WindowKind::Hub)).is_some() {
                    self.hub.start_close_animation();
                    self.hub_cache.clear();
                }
                Task::none()
            }
        }
    }

    fn view(&self, id: Id) -> Element<'_, DaemonMsg> {
        match self.windows.get(&id) {
            Some(WindowKind::Warmup) => Space::new().width(1).height(1).into(),
            Some(WindowKind::Launcher) => self
                .launcher
                .view(&self.palette, &self.launcher_cache)
                .map(DaemonMsg::PhoneUi),
            Some(WindowKind::Hub) => self
                .hub
                .view(&self.palette, &self.hub_cache)
                .map(DaemonMsg::HubUi),
            Some(WindowKind::PowerMenu) => self
                .power
                .view(&self.palette, &self.power_cache)
                .map(DaemonMsg::PowerUi),
            Some(WindowKind::Bar) => view_bar(
                &self.palette,
                &self.laptop,
                &self.niri,
                &self.extras,
                self.eq_phase,
                DaemonMsg::Action,
            ),
            Some(WindowKind::Osd) => view_osd(&self.palette, &self.osd, &self.osd_cache),
            None => Space::new().into(),
        }
    }
}

fn ui_ipc_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        64,
        |tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
            let sock = ui_socket_path();
            if let Some(parent) = sock.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::remove_file(&sock);
            let Ok(listener) = UnixListener::bind(&sock) else {
                return;
            };
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let mut tx_client = tx.clone();
                tokio::spawn(async move {
                    let (rx_half, mut tx_half) = stream.into_split();
                    let mut reader = BufReader::new(rx_half);
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.is_ok()
                        && let Ok(req) = serde_json::from_str::<Request>(line.trim())
                    {
                        let _ = tx_client.send(DaemonMsg::IpcRequest(req)).await;
                        if let Ok(ok_json) = serde_json::to_string(&Response::Ok {
                            message: "ok".into(),
                        }) {
                            let _ = tx_half.write_all(ok_json.as_bytes()).await;
                            let _ = tx_half.write_all(b"\n").await;
                            let _ = tx_half.flush().await;
                        }
                    }
                });
            }
        },
    )
}

pub fn run_serve() -> Result<(), iced_layershell::Error> {
    let sock = ui_socket_path();
    if std::os::unix::net::UnixStream::connect(&sock).is_ok() {
        eprintln!("wibu-ui: resident UI service already running at {}", sock.display());
        return Ok(());
    }
    iced_layershell::disable_clipboard();
    daemon(
        WibuUiDaemon::new,
        WibuUiDaemon::namespace,
        WibuUiDaemon::update,
        WibuUiDaemon::view,
    )
    .style(|_app, _theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .subscription(WibuUiDaemon::subscription)
    .settings(Settings {
        id: Some("wibu-ui".into()),
        layer_settings: LayerShellSettings {
            start_mode: StartMode::Background,
            ..Default::default()
        },
        default_font: iced::Font {
            family: iced::font::Family::Name("Google Sans Flex"),
            weight: iced::font::Weight::Bold,
            ..Default::default()
        },
        antialiasing: true,
        ..Default::default()
    })
    .run()
}
