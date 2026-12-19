mod calc;
mod config;
mod daemon_ui;
mod ipc;
mod launcher;
mod phone_math;
mod phone_renderer;
mod phone_screen;
mod theme;
mod views;

use config::{UiConfig, load_ui_config};
use iced::keyboard;
use iced::widget::canvas;
use iced::{Color, Element, Subscription, Task};
use iced_layershell::application;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use ipc::{fetch_all_sync, fetch_apps_sync, rpc, send_ui_ipc};
use launcher::{LauncherFilter, LauncherState};
use phone_renderer::PhoneUiEvent;
use phone_screen::PhoneHit;
use std::process::Command;
use std::time::Duration;
use views::{HubViewState, PowerAction, ViewAction, view_bar, view_hub, view_osd, view_powermenu};
use wibu_proto::{AppEntry, LaptopStatus, NiriSnapshot, Request, ThemePalette};

#[derive(Debug, Clone, PartialEq, Eq)]
enum UiMode {
    Hub,
    Launcher,
    PowerMenu,
    Bar,
    Osd { title: String, value: Option<u8> },
}

fn parse_args() -> UiMode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("launcher") => UiMode::Launcher,
        Some("osd") => {
            let title = args.get(1).cloned().unwrap_or_else(|| "Wibu-Shell".into());
            let value = args.get(2).and_then(|v| v.parse::<u8>().ok());
            UiMode::Osd { title, value }
        }
        Some("powermenu") => UiMode::PowerMenu,
        Some("bar") => UiMode::Bar,
        _ => UiMode::Hub,
    }
}

fn mode_to_request(mode: &UiMode) -> Request {
    match mode {
        UiMode::Hub => Request::UiShow {
            panel: "control".into(),
            title: None,
            value: None,
        },
        UiMode::Launcher => Request::UiShow {
            panel: "launcher".into(),
            title: None,
            value: None,
        },
        UiMode::PowerMenu => Request::UiShow {
            panel: "powermenu".into(),
            title: None,
            value: None,
        },
        UiMode::Bar => Request::UiShow {
            panel: "bar".into(),
            title: None,
            value: None,
        },
        UiMode::Osd { title, value } => Request::UiShow {
            panel: "osd".into(),
            title: Some(title.clone()),
            value: *value,
        },
    }
}

pub fn main() -> Result<(), iced_layershell::Error> {
    if std::env::args().nth(1).as_deref() == Some("serve") {
        return daemon_ui::run_serve();
    }
    let mode = parse_args();
    if send_ui_ipc(&mode_to_request(&mode)) {
        return Ok(());
    }
    if toggle_existing_instance(&mode) {
        return Ok(());
    }
    iced_layershell::disable_clipboard();
    let layer_settings = match &mode {
        UiMode::Osd { .. } => LayerShellSettings {
            size: Some((360, 92)),
            exclusive_zone: -1,
            anchor: Anchor::Top,
            margin: (20, 0, 0, 0),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            events_transparent: true,
        },
        UiMode::PowerMenu => LayerShellSettings {
            size: Some((432, 342)),
            exclusive_zone: -1,
            anchor: Anchor::empty(),
            margin: (0, 0, 0, 0),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
        UiMode::Bar => LayerShellSettings {
            size: Some((0, 56)),
            exclusive_zone: 56,
            anchor: Anchor::Top | Anchor::Left | Anchor::Right,
            margin: (6, 12, 0, 12),
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
        UiMode::Hub => LayerShellSettings {
            size: Some((488, 800)),
            exclusive_zone: 0,
            anchor: Anchor::Right | Anchor::Bottom,
            margin: (0, 20, 20, 0),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::OnDemand,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
        UiMode::Launcher => LayerShellSettings {
            size: Some((740, 840)),
            exclusive_zone: -1,
            anchor: Anchor::Bottom,
            margin: (0, 0, 0, 0),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
    };

    let init_mode = mode.clone();
    application(move || WibuApp::new(init_mode.clone()), namespace, WibuApp::update, WibuApp::view)
        .style(|_app, _theme| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: Color::WHITE,
        })
        .subscription(WibuApp::subscription)
        .settings(Settings {
            id: Some("wibu-ui".into()),
            layer_settings,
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

fn namespace() -> String {
    String::from("wibu-shell")
}

struct WibuApp {
    mode: UiMode,
    ui_cfg: UiConfig,
    palette: ThemePalette,
    laptop: LaptopStatus,
    niri: NiriSnapshot,
    launcher: LauncherState,
    depth_tilt: f32,
    status_msg: String,
    cache: canvas::Cache,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Refresh,
    WindowOpened,
    AnimTick(std::time::Instant),
    TickLauncher,
    DataLoaded(ThemePalette, LaptopStatus, NiriSnapshot),
    LauncherLoaded(Vec<AppEntry>),
    Action(ViewAction),
    PhoneUi(PhoneUiEvent),
    IcedEvent(iced::Event),
    Close,
}

impl WibuApp {
    fn new(mode: UiMode) -> (Self, Task<Message>) {
        let ui_cfg = load_ui_config();
        let (palette, laptop, niri) = fetch_all_sync();
        let mut launcher = LauncherState::new(Vec::new(), &palette, ui_cfg.depth_effect == "flat");
        if matches!(mode, UiMode::Launcher) {
            launcher.start_open_animation(&palette);
        }
        let osd_ms = ui_cfg.osd_timeout_ms;
        let initial_tilt = match ui_cfg.depth_effect.as_str() {
            "flat" => 0.0,
            "minimal" => 0.15,
            _ => 0.35,
        };
        let init_task = match mode {
            UiMode::Osd { .. } => {
                Task::perform(tokio::time::sleep(Duration::from_millis(osd_ms)), |_| Message::Close)
            }
            UiMode::Launcher => {
                Task::perform(async { fetch_apps_sync() }, Message::LauncherLoaded)
            }
            _ => Task::none(),
        };
        (
            Self {
                mode,
                ui_cfg,
                palette,
                laptop,
                niri,
                launcher,
                depth_tilt: initial_tilt,
                status_msg: String::new(),
                cache: canvas::Cache::default(),
            },
            init_task,
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen().map(Message::IcedEvent);
        match self.mode {
            UiMode::Hub | UiMode::Bar => {
                let tick = iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh);
                Subscription::batch([events, tick])
            }
            UiMode::Launcher => {
                let opened = iced::window::open_events().map(|_| Message::WindowOpened);
                let tick = if self.launcher.has_active_animation() {
                    iced::window::frames().map(Message::AnimTick)
                } else {
                    iced::time::every(Duration::from_secs(1)).map(|_| Message::TickLauncher)
                };
                Subscription::batch([events, opened, tick])
            }
            _ => events,
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Refresh => Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                Message::DataLoaded(p, l, n)
            }),
            Message::WindowOpened => {
                self.launcher.notify_surface_ready(std::time::Instant::now());
                Task::none()
            }
            Message::AnimTick(now) => {
                let res = self.launcher.step_animations(now, &self.palette);
                if res.changed_chassis {
                    self.cache.clear();
                }
                if res.finished_close {
                    std::process::exit(0);
                }
                Task::none()
            }
            Message::TickLauncher => {
                self.launcher.tick_metrics(&self.palette);
                Task::none()
            }
            Message::DataLoaded(p, l, n) => {
                self.palette = p;
                self.laptop = l;
                self.niri = n;
                self.cache.clear();
                if matches!(self.mode, UiMode::Launcher) {
                    self.launcher.redraw_screen(&self.palette);
                }
                Task::none()
            }
            Message::LauncherLoaded(apps) => {
                self.launcher.set_apps(apps, &self.palette);
                Task::none()
            }
            Message::PhoneUi(ev) => {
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
                        }
                        PhoneHit::AppTile(idx) => {
                            self.launcher.selected_idx = idx;
                            if let Some(id) = self.launcher.selected_entry().map(|e| e.id.clone()) {
                                let _ = rpc(&Request::LauncherLaunch { id });
                                self.launcher.start_close_animation();
                            }
                        }
                        PhoneHit::SearchBox | PhoneHit::None => {}
                    },
                }
                Task::none()
            }
            Message::Action(act) => match act {
                ViewAction::SetPowerMode(m) => {
                    self.status_msg = format!("Power: {m}");
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetMode { mode: m });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::SetFanMode(f) => {
                    self.status_msg = format!("Fan: {f}");
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetFan { fan_mode: f });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::SetKbdRgb(brightness, r, g, b) => {
                    self.status_msg = format!("KBD RGB: {brightness} ({r},{g},{b})");
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetKbd { brightness, r, g, b });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::ToggleFnLock => {
                    let next = !self.laptop.keyboard.fn_lock;
                    self.status_msg = format!("FnLock: {}", if next { "ON" } else { "OFF" });
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetFnLock { enabled: next });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::SetCharge(start, end) => {
                    self.status_msg = format!("Charge limit: {start}-{end}%");
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetCharge { start, end });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::StepBrightness(delta) => {
                    let next = (self.laptop.backlight.percent as i16 + delta as i16).clamp(5, 100) as u8;
                    self.laptop.backlight.percent = next as i64;
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetBrightness { percent: next });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::FocusWorkspace(id) => Task::perform(
                    async move {
                        let _ = rpc(&Request::NiriFocusWorkspace { id });
                        fetch_all_sync()
                    },
                    |(p, l, n)| Message::DataLoaded(p, l, n),
                ),
                ViewAction::FocusWindow(id) => Task::perform(
                    async move {
                        let _ = rpc(&Request::NiriFocusWindow { id });
                        fetch_all_sync()
                    },
                    |(p, l, n)| Message::DataLoaded(p, l, n),
                ),
                ViewAction::Power(p) => {
                    run_power_action(p);
                    std::process::exit(0);
                }
                ViewAction::Tilt(t) => {
                    self.depth_tilt = if self.ui_cfg.depth_effect == "flat" {
                        0.0
                    } else {
                        t.clamp(-1.0, 1.0)
                    };
                    self.cache.clear();
                    Task::none()
                }
                ViewAction::OpenHub => {
                    let _ = Command::new("wibu-ui").spawn();
                    Task::none()
                }
                ViewAction::OpenPowerMenu => {
                    let _ = Command::new("wibu-ui").arg("powermenu").spawn();
                    Task::none()
                }
                ViewAction::Close => std::process::exit(0),
            },
            Message::IcedEvent(ev) => {
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, text, .. }) = ev {
                    match &self.mode {
                        UiMode::PowerMenu => {
                            if let Some(act) = handle_power_key(key.as_ref()) {
                                return self.update(Message::Action(act));
                            }
                        }
                        UiMode::Hub => {
                            if let Some(act) = handle_hub_key(key.as_ref(), self.depth_tilt) {
                                return self.update(Message::Action(act));
                            }
                        }
                        UiMode::Launcher => {
                            if let Some(true) = handle_launcher_key(
                                &mut self.launcher,
                                &self.palette,
                                key.as_ref(),
                                modifiers,
                                text.as_deref(),
                            ) {
                                self.launcher.start_close_animation();
                            }
                        }
                        _ => {}
                    }
                }
                Task::none()
            }
            Message::Close => std::process::exit(0),
            _ => Task::none(),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        match &self.mode {
            UiMode::Launcher => self
                .launcher
                .view(&self.palette, &self.cache)
                .map(Message::PhoneUi),
            UiMode::Osd { title, value } => view_osd(&self.palette, title, *value, &self.cache),
            UiMode::PowerMenu => view_powermenu(&self.palette, &self.cache, Message::Action),
            UiMode::Bar => view_bar(&self.palette, &self.laptop, &self.niri, &self.cache, Message::Action),
            UiMode::Hub => view_hub(
                HubViewState {
                    palette: &self.palette,
                    laptop: &self.laptop,
                    niri: &self.niri,
                    depth_tilt: self.depth_tilt,
                    depth_mode: &self.ui_cfg.depth_effect,
                    status_msg: &self.status_msg,
                    cache: &self.cache,
                },
                Message::Action,
            ),
        }
    }
}

pub(crate) fn handle_power_key(key: keyboard::Key<&str>) -> Option<ViewAction> {
    match key {
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(ViewAction::Close),
        keyboard::Key::Character("1") => Some(ViewAction::Power(PowerAction::Lock)),
        keyboard::Key::Character("2") => Some(ViewAction::Power(PowerAction::Sleep)),
        keyboard::Key::Character("3") => Some(ViewAction::Power(PowerAction::Hibernate)),
        keyboard::Key::Character("4") => Some(ViewAction::Power(PowerAction::Logout)),
        keyboard::Key::Character("5") => Some(ViewAction::Power(PowerAction::Reboot)),
        keyboard::Key::Character("6") => Some(ViewAction::Power(PowerAction::Firmware)),
        keyboard::Key::Character("7") => Some(ViewAction::Power(PowerAction::Shutdown)),
        _ => None,
    }
}

pub(crate) fn handle_hub_key(key: keyboard::Key<&str>, depth_tilt: f32) -> Option<ViewAction> {
    match key {
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(ViewAction::Close),
        keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => Some(ViewAction::Tilt(depth_tilt - 0.35)),
        keyboard::Key::Named(keyboard::key::Named::ArrowRight) => Some(ViewAction::Tilt(depth_tilt + 0.35)),
        _ => None,
    }
}

/// Returns Some(true) when launcher should animate-close.
pub(crate) fn handle_launcher_key(
    launcher: &mut LauncherState,
    palette: &ThemePalette,
    key: keyboard::Key<&str>,
    modifiers: keyboard::Modifiers,
    text: Option<&str>,
) -> Option<bool> {
    match key {
        keyboard::Key::Named(keyboard::key::Named::Escape) => {
            if !launcher.query.is_empty() {
                launcher.query.clear();
                launcher.selected_idx = 0;
                launcher.target_scroll_y = 0.0;
                launcher.scroll_y = 0.0;
                launcher.key_nav = false;
                launcher.redraw_screen(palette);
                None
            } else {
                Some(true)
            }
        }
        keyboard::Key::Named(keyboard::key::Named::Backspace) => {
            if !launcher.query.is_empty() {
                launcher.query.pop();
                launcher.selected_idx = 0;
                launcher.target_scroll_y = 0.0;
                launcher.scroll_y = 0.0;
                launcher.key_nav = !launcher.query.is_empty();
                launcher.clamp_selection();
                launcher.redraw_screen(palette);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::Tab) => {
            launcher.filter = launcher.filter.next();
            launcher.selected_idx = 0;
            launcher.target_scroll_y = 0.0;
            launcher.scroll_y = 0.0;
            launcher.clamp_selection();
            launcher.redraw_screen(palette);
            None
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            if let Some(id) = launcher.selected_entry().map(|e| e.id.clone()) {
                let _ = rpc(&Request::LauncherLaunch { id });
                return Some(true);
            }
            if let Some(res) = calc::evaluate_calc(&launcher.query) {
                let _ = Command::new("wl-copy").arg(&res).spawn();
                return Some(true);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
            if modifiers.alt() {
                launcher.target_pose.yaw = (launcher.target_pose.yaw - 11.0).clamp(-36.0, 36.0);
            } else {
                launcher.move_selection(-1, 0, palette);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
            if modifiers.alt() {
                launcher.target_pose.yaw = (launcher.target_pose.yaw + 11.0).clamp(-36.0, 36.0);
            } else {
                launcher.move_selection(1, 0, palette);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
            if modifiers.alt() {
                launcher.target_pose.pitch = (launcher.target_pose.pitch - 6.0).clamp(0.0, 30.0);
            } else {
                launcher.move_selection(0, -1, palette);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
            if modifiers.alt() {
                launcher.target_pose.pitch = (launcher.target_pose.pitch + 6.0).clamp(0.0, 30.0);
            } else {
                launcher.move_selection(0, 1, palette);
            }
            None
        }
        keyboard::Key::Character("0") if modifiers.alt() => {
            launcher.reset_pose();
            None
        }
        _ => {
            if !modifiers.control()
                && !modifiers.alt()
                && !modifiers.logo()
                && let Some(t) = text
            {
                let added: String = t.chars().filter(|c| !c.is_control()).collect();
                if !added.is_empty() {
                    launcher.query.push_str(&added);
                    launcher.selected_idx = 0;
                    launcher.target_scroll_y = 0.0;
                    launcher.scroll_y = 0.0;
                    launcher.key_nav = true;
                    launcher.clamp_selection();
                    launcher.redraw_screen(palette);
                }
            }
            None
        }
    }
}

fn toggle_existing_instance(mode: &UiMode) -> bool {
    let tag = match mode {
        UiMode::Hub => "hub",
        UiMode::Launcher => "launcher",
        UiMode::PowerMenu => "powermenu",
        UiMode::Bar => "bar",
        UiMode::Osd { .. } => return false,
    };
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    let pid_path = runtime_dir.join(format!("wibu-ui-{tag}.pid"));
    if let Ok(raw) = std::fs::read_to_string(&pid_path)
        && let Ok(pid) = raw.trim().parse::<libc::pid_t>()
        && pid > 1
        && std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .map(|c| c.trim() == "wibu-ui")
            .unwrap_or(false)
    {
        // SAFETY: pid belongs to a live wibu-ui process verified via /proc/<pid>/comm.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let _ = std::fs::remove_file(&pid_path);
        return true;
    }
    let _ = std::fs::write(&pid_path, std::process::id().to_string());
    false
}

pub(crate) fn run_power_action(act: PowerAction) {
    match act {
        PowerAction::Lock => {
            let qs = Command::new("qs")
                .args(["-c", "sekaipop", "ipc", "call", "lock", "lock"])
                .status();
            if qs.map(|s| !s.success()).unwrap_or(true) {
                let _ = Command::new("loginctl").arg("lock-session").spawn();
            }
        }
        PowerAction::Sleep => {
            let _ = Command::new("systemctl").arg("suspend").spawn();
        }
        PowerAction::Hibernate => {
            let _ = Command::new("systemctl").arg("hibernate").spawn();
        }
        PowerAction::Logout => {
            let _ = Command::new("niri").args(["msg", "action", "quit", "--skip-confirmation"]).spawn();
        }
        PowerAction::Reboot => {
            let _ = Command::new("systemctl").arg("reboot").spawn();
        }
        PowerAction::Shutdown => {
            let _ = Command::new("systemctl").arg("poweroff").spawn();
        }
        PowerAction::Firmware => {
            let _ = Command::new("systemctl").args(["reboot", "--firmware-setup"]).spawn();
        }
    }
}
