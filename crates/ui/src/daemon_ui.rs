use crate::config::{UiConfig, load_ui_config};
use crate::hub_screen::{HubHit, HubPhoneState};
use crate::ipc::{fetch_all_sync, fetch_apps_sync, rpc};
use crate::launcher::{LauncherFilter, LauncherState};
use crate::phone_renderer::PhoneUiEvent;
use crate::phone_screen::PhoneHit;
use crate::sticker_ui::{ViewAction, view_bar, view_osd, view_powermenu};
use crate::{handle_hub_key, handle_launcher_key, handle_power_key, run_power_action};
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
    Osd { title: String, value: Option<u8>, seq: u64 },
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum DaemonMsg {
    WarmupDone(Id),
    WindowOpened(Id),
    IpcRequest(Request),
    AnimTick(std::time::Instant),
    MetricsTick,
    RefreshHub,
    DataLoaded(ThemePalette, LaptopStatus, NiriSnapshot),
    AppsRefreshed(Vec<AppEntry>),
    Action(ViewAction),
    PhoneUi(PhoneUiEvent),
    HubUi(PhoneUiEvent),
    IcedEvent(iced::Event),
    OsdTimeout(Id, u64),
    WindowClosed(Id),
}

struct WibuUiDaemon {
    ui_cfg: UiConfig,
    palette: ThemePalette,
    laptop: LaptopStatus,
    niri: NiriSnapshot,
    launcher: LauncherState,
    hub: HubPhoneState,
    windows: HashMap<Id, WindowKind>,
    osd_seq: u64,
    launcher_cache: canvas::Cache,
    hub_cache: canvas::Cache,
    ui_cache: canvas::Cache,
}

impl WibuUiDaemon {
    fn new() -> (Self, Task<DaemonMsg>) {
        let ui_cfg = load_ui_config();
        let (palette, laptop, niri) = fetch_all_sync();
        let apps = fetch_apps_sync();
        let flat = ui_cfg.depth_effect == "flat";
        let launcher = LauncherState::new(apps, &palette, flat);
        let hub = HubPhoneState::new(&palette, &laptop, &niri, flat);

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

        (
            Self {
                ui_cfg,
                palette,
                laptop,
                niri,
                launcher,
                hub,
                windows,
                osd_seq: 0,
                launcher_cache: canvas::Cache::default(),
                hub_cache: canvas::Cache::default(),
                ui_cache: canvas::Cache::default(),
            },
            Task::batch([warm_open, warm_close]),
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
        let mut subs = vec![Subscription::run(ui_ipc_stream)];

        let has_interactive = self
            .windows
            .values()
            .any(|k| !matches!(k, WindowKind::Warmup));
        if has_interactive {
            subs.push(iced::event::listen().map(DaemonMsg::IcedEvent));
        }

        let launcher_open = self.find_window(|k| matches!(k, WindowKind::Launcher)).is_some();
        let hub_open = self.find_window(|k| matches!(k, WindowKind::Hub)).is_some();
        let bar_open = self.find_window(|k| matches!(k, WindowKind::Bar)).is_some();

        if launcher_open || hub_open {
            subs.push(iced::window::open_events().map(DaemonMsg::WindowOpened));
        }
        if (launcher_open && self.launcher.has_active_animation())
            || (hub_open && self.hub.has_active_animation())
        {
            subs.push(iced::window::frames().map(DaemonMsg::AnimTick));
        } else if launcher_open {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| DaemonMsg::MetricsTick));
        }

        if hub_open || bar_open {
            subs.push(iced::time::every(Duration::from_secs(2)).map(|_| DaemonMsg::RefreshHub));
        }

        Subscription::batch(subs)
    }

    fn update(&mut self, message: DaemonMsg) -> Task<DaemonMsg> {
        match message {
            DaemonMsg::WarmupDone(id) => self.close_window(id),
            DaemonMsg::WindowOpened(id) => {
                let now = std::time::Instant::now();
                match self.windows.get(&id) {
                    Some(WindowKind::Launcher) => self.launcher.notify_surface_ready(now),
                    Some(WindowKind::Hub) => self.hub.notify_surface_ready(now),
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
                        self.hub.start_open_animation(&self.palette, &self.laptop, &self.niri);
                        self.hub_cache.clear();
                        let open = Task::done(DaemonMsg::NewLayerShell {
                            settings: NewLayerShellSettings {
                                size: Some((740, 840)),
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
                        Task::batch([open, refresh])
                    }
                    "powermenu" => {
                        if let Some(id) = self.find_window(|k| matches!(k, WindowKind::PowerMenu)) {
                            return self.close_window(id);
                        }
                        self.ui_cache.clear();
                        let id = Id::unique();
                        self.windows.insert(id, WindowKind::PowerMenu);
                        let open = Task::done(DaemonMsg::NewLayerShell {
                            settings: NewLayerShellSettings {
                                size: Some((464, 388)),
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
                                size: Some((1896, 62)),
                                exclusive_zone: Some(62),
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
                        Task::batch([open, refresh])
                    }
                    "osd" => {
                        let mut close_tasks = Vec::new();
                        let old_ids: Vec<Id> = self
                            .windows
                            .iter()
                            .filter_map(|(&id, k)| matches!(k, WindowKind::Osd { .. }).then_some(id))
                            .collect();
                        for oid in old_ids {
                            close_tasks.push(self.close_window(oid));
                        }
                        self.ui_cache.clear();
                        self.osd_seq = self.osd_seq.wrapping_add(1);
                        let seq = self.osd_seq;
                        let id = Id::unique();
                        self.windows.insert(
                            id,
                            WindowKind::Osd {
                                title: title.unwrap_or_else(|| "Wibu-Shell".into()),
                                value,
                                seq,
                            },
                        );
                        let open = Task::done(DaemonMsg::NewLayerShell {
                            settings: NewLayerShellSettings {
                                size: Some((364, 148)),
                                exclusive_zone: Some(-1),
                                anchor: Anchor::Top,
                                layer: Layer::Overlay,
                                margin: Some((18, 0, 0, 0)),
                                keyboard_interactivity: KeyboardInteractivity::None,
                                output_option: OutputOption::Active,
                                events_transparent: true,
                                ..Default::default()
                            },
                            id,
                        });
                        let ms = self.ui_cfg.osd_timeout_ms;
                        let timer = Task::perform(tokio::time::sleep(Duration::from_millis(ms)), move |_| {
                            DaemonMsg::OsdTimeout(id, seq)
                        });
                        close_tasks.push(open);
                        close_tasks.push(timer);
                        Task::batch(close_tasks)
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
                            | (Some("osd"), WindowKind::Osd { .. }) => Some(id),
                            _ => None,
                        })
                        .collect();
                    let tasks: Vec<Task<DaemonMsg>> =
                        targets.into_iter().map(|id| self.close_window(id)).collect();
                    Task::batch(tasks)
                }
                _ => Task::none(),
            },
            DaemonMsg::OsdTimeout(id, seq) => {
                if matches!(self.windows.get(&id), Some(WindowKind::Osd { seq: cur, .. }) if *cur == seq)
                {
                    return self.close_window(id);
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
                Task::batch(tasks)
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
            DaemonMsg::DataLoaded(p, l, n) => {
                self.palette = p;
                self.laptop = l;
                self.niri = n;
                self.ui_cache.clear();
                if self.find_window(|k| matches!(k, WindowKind::Launcher)).is_some() {
                    self.launcher.redraw_screen(&self.palette);
                }
                if self.find_window(|k| matches!(k, WindowKind::Hub)).is_some() {
                    self.hub.redraw(&self.palette, &self.laptop, &self.niri);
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
                    self.hub.handle_hover(face, &self.palette, &self.laptop, &self.niri);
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
                            self.hub.redraw(&self.palette, &self.laptop, &self.niri);
                            Task::perform(
                                async move {
                                    let _ = rpc(&Request::LaptopSetBrightness { percent: pct });
                                    fetch_all_sync()
                                },
                                |(p, l, n)| DaemonMsg::DataLoaded(p, l, n),
                            )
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
            DaemonMsg::IcedEvent(ev) => {
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) = ev
                {
                    if self.find_window(|k| matches!(k, WindowKind::PowerMenu)).is_some()
                        && let Some(act) = handle_power_key(key.as_ref())
                    {
                        return self.handle_view_action(act);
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
                self.hub.redraw(&self.palette, &self.laptop, &self.niri);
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
                self.hub.redraw(&self.palette, &self.laptop, &self.niri);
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
                self.hub.redraw(&self.palette, &self.laptop, &self.niri);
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
                self.hub.redraw(&self.palette, &self.laptop, &self.niri);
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
                self.hub.redraw(&self.palette, &self.laptop, &self.niri);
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
            ViewAction::Power(p) => {
                run_power_action(p);
                if let Some(id) = self.find_window(|k| matches!(k, WindowKind::PowerMenu)) {
                    return self.close_window(id);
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
                if let Some(id) = self.find_window(|k| matches!(k, WindowKind::PowerMenu)) {
                    return self.close_window(id);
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
            Some(WindowKind::PowerMenu) => {
                view_powermenu(&self.palette, &self.ui_cache, DaemonMsg::Action)
            }
            Some(WindowKind::Bar) => view_bar(
                &self.palette,
                &self.laptop,
                &self.niri,
                &self.ui_cache,
                DaemonMsg::Action,
            ),
            Some(WindowKind::Osd { title, value, .. }) => {
                view_osd(&self.palette, title, *value, &self.ui_cache)
            }
            None => Space::new().into(),
        }
    }
}

fn ui_ipc_stream() -> impl iced::futures::Stream<Item = DaemonMsg> {
    iced::stream::channel(
        16,
        |mut tx: iced::futures::channel::mpsc::Sender<DaemonMsg>| async move {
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
                let (rx_half, mut tx_half) = stream.into_split();
                let mut reader = BufReader::new(rx_half);
                let mut line = String::new();
                if reader.read_line(&mut line).await.is_ok()
                    && let Ok(req) = serde_json::from_str::<Request>(line.trim())
                {
                    let _ = tx.try_send(DaemonMsg::IpcRequest(req));
                    if let Ok(ok_json) = serde_json::to_string(&Response::Ok {
                        message: "ok".into(),
                    }) {
                        let _ = tx_half.write_all(ok_json.as_bytes()).await;
                        let _ = tx_half.write_all(b"\n").await;
                    }
                }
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
