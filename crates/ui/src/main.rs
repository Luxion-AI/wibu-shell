mod calc;
mod config;
mod ipc;
mod launcher;
mod phone_math;
mod phone_renderer;
mod phone_screen;
mod theme;
mod views;

use config::{UiConfig, load_ui_config};
use iced::widget::canvas;
use iced::{Color, Element, Subscription, Task};
use iced_layershell::application;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use ipc::{fetch_all_sync, fetch_apps_sync, rpc};
use launcher::{LauncherFilter, LauncherState};
use phone_math::{DEFAULT_PITCH, DEFAULT_YAW};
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

pub fn main() -> Result<(), iced_layershell::Error> {
    let mode = parse_args();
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
        let launcher = LauncherState::new(Vec::new(), &palette, ui_cfg.depth_effect == "flat");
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
                let tick = iced::time::every(Duration::from_secs(1)).map(|_| Message::TickLauncher);
                Subscription::batch([events, tick])
            }
            _ => events,
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        use iced::keyboard;
        match message {
            Message::Refresh => Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                Message::DataLoaded(p, l, n)
            }),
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
                        self.launcher.handle_scroll(dy, &self.palette);
                    }
                    PhoneUiEvent::ClickFace(fx, fy) => match self.launcher.hit_test_face(fx, fy) {
                        PhoneHit::FilterWeb => {
                            self.launcher.filter = self.launcher.filter.toggle(LauncherFilter::Web);
                            self.launcher.selected_idx = 0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.clamp_selection();
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::FilterNiri => {
                            self.launcher.filter = self.launcher.filter.toggle(LauncherFilter::Panel);
                            self.launcher.selected_idx = 0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.clamp_selection();
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::ClearSearch => {
                            self.launcher.query.clear();
                            self.launcher.selected_idx = 0;
                            self.launcher.scroll_y = 0.0;
                            self.launcher.key_nav = false;
                            self.launcher.redraw_screen(&self.palette);
                        }
                        PhoneHit::CalcCard(res) => {
                            let _ = Command::new("wl-copy").arg(&res).spawn();
                            std::process::exit(0);
                        }
                        PhoneHit::AppTile(idx) => {
                            self.launcher.selected_idx = idx;
                            if let Some(id) = self.launcher.selected_entry().map(|e| e.id.clone()) {
                                let _ = rpc(&Request::LauncherLaunch { id });
                                std::process::exit(0);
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
                        UiMode::PowerMenu => match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => std::process::exit(0),
                            keyboard::Key::Character("1") => return self.update(Message::Action(ViewAction::Power(PowerAction::Lock))),
                            keyboard::Key::Character("2") => return self.update(Message::Action(ViewAction::Power(PowerAction::Sleep))),
                            keyboard::Key::Character("3") => return self.update(Message::Action(ViewAction::Power(PowerAction::Hibernate))),
                            keyboard::Key::Character("4") => return self.update(Message::Action(ViewAction::Power(PowerAction::Logout))),
                            keyboard::Key::Character("5") => return self.update(Message::Action(ViewAction::Power(PowerAction::Reboot))),
                            keyboard::Key::Character("6") => return self.update(Message::Action(ViewAction::Power(PowerAction::Firmware))),
                            keyboard::Key::Character("7") => return self.update(Message::Action(ViewAction::Power(PowerAction::Shutdown))),
                            _ => {}
                        },
                        UiMode::Hub => match key {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => std::process::exit(0),
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                return self.update(Message::Action(ViewAction::Tilt(self.depth_tilt - 0.35)));
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                return self.update(Message::Action(ViewAction::Tilt(self.depth_tilt + 0.35)));
                            }
                            _ => {}
                        },
                        UiMode::Launcher => match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                if !self.launcher.query.is_empty() {
                                    self.launcher.query.clear();
                                    self.launcher.selected_idx = 0;
                                    self.launcher.scroll_y = 0.0;
                                    self.launcher.key_nav = false;
                                    self.launcher.redraw_screen(&self.palette);
                                } else {
                                    std::process::exit(0);
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                                if !self.launcher.query.is_empty() {
                                    self.launcher.query.pop();
                                    self.launcher.selected_idx = 0;
                                    self.launcher.scroll_y = 0.0;
                                    self.launcher.key_nav = !self.launcher.query.is_empty();
                                    self.launcher.clamp_selection();
                                    self.launcher.redraw_screen(&self.palette);
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                                self.launcher.filter = self.launcher.filter.next();
                                self.launcher.selected_idx = 0;
                                self.launcher.scroll_y = 0.0;
                                self.launcher.clamp_selection();
                                self.launcher.redraw_screen(&self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                                if let Some(id) = self.launcher.selected_entry().map(|e| e.id.clone()) {
                                    let _ = rpc(&Request::LauncherLaunch { id });
                                    std::process::exit(0);
                                }
                                if let Some(res) = calc::evaluate_calc(&self.launcher.query) {
                                    let _ = Command::new("wl-copy").arg(&res).spawn();
                                    std::process::exit(0);
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                                if modifiers.alt() {
                                    self.launcher.pose.yaw = (self.launcher.pose.yaw - 11.0).clamp(-36.0, 36.0);
                                    self.cache.clear();
                                } else {
                                    self.launcher.move_selection(-1, 0, &self.palette);
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                                if modifiers.alt() {
                                    self.launcher.pose.yaw = (self.launcher.pose.yaw + 11.0).clamp(-36.0, 36.0);
                                    self.cache.clear();
                                } else {
                                    self.launcher.move_selection(1, 0, &self.palette);
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                                if modifiers.alt() {
                                    self.launcher.pose.pitch = (self.launcher.pose.pitch - 6.0).clamp(0.0, 30.0);
                                    self.cache.clear();
                                } else {
                                    self.launcher.move_selection(0, -1, &self.palette);
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                                if modifiers.alt() {
                                    self.launcher.pose.pitch = (self.launcher.pose.pitch + 6.0).clamp(0.0, 30.0);
                                    self.cache.clear();
                                } else {
                                    self.launcher.move_selection(0, 1, &self.palette);
                                }
                            }
                            keyboard::Key::Character("0") if modifiers.alt() => {
                                self.launcher.pose.yaw = DEFAULT_YAW;
                                self.launcher.pose.pitch = DEFAULT_PITCH;
                                self.cache.clear();
                            }
                            _ => {
                                if !modifiers.control()
                                    && !modifiers.alt()
                                    && !modifiers.logo()
                                    && let Some(t) = text.as_deref()
                                {
                                    let added: String = t.chars().filter(|c| !c.is_control()).collect();
                                    if !added.is_empty() {
                                        self.launcher.query.push_str(&added);
                                        self.launcher.selected_idx = 0;
                                        self.launcher.scroll_y = 0.0;
                                        self.launcher.key_nav = true;
                                        self.launcher.clamp_selection();
                                        self.launcher.redraw_screen(&self.palette);
                                    }
                                }
                            }
                        },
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

fn run_power_action(act: PowerAction) {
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
