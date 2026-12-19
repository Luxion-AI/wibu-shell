mod config;
mod ipc;
mod theme;
mod views;

use config::{UiConfig, load_ui_config};
use iced::widget::canvas;
use iced::{Color, Element, Subscription, Task};
use iced_layershell::application;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use ipc::{fetch_all_sync, rpc};
use std::process::Command;
use std::time::Duration;
use views::{HubViewState, PowerAction, ViewAction, view_bar, view_hub, view_osd, view_powermenu};
use wibu_proto::{LaptopStatus, NiriSnapshot, Request, ThemePalette};

#[derive(Debug, Clone, PartialEq, Eq)]
enum UiMode {
    Hub,
    PowerMenu,
    Bar,
    Osd { title: String, value: Option<u8> },
}

fn parse_args() -> UiMode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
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
    iced_layershell::disable_clipboard();
    let mode = parse_args();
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
    depth_tilt: f32,
    status_msg: String,
    cache: canvas::Cache,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Refresh,
    DataLoaded(ThemePalette, LaptopStatus, NiriSnapshot),
    Action(ViewAction),
    IcedEvent(iced::Event),
    Close,
}

impl WibuApp {
    fn new(mode: UiMode) -> (Self, Task<Message>) {
        let ui_cfg = load_ui_config();
        let (palette, laptop, niri) = fetch_all_sync();
        let osd_ms = ui_cfg.osd_timeout_ms;
        let initial_tilt = match ui_cfg.depth_effect.as_str() {
            "flat" => 0.0,
            "minimal" => 0.15,
            _ => 0.35,
        };
        let auto_close = if matches!(mode, UiMode::Osd { .. }) {
            Task::perform(tokio::time::sleep(Duration::from_millis(osd_ms)), |_| Message::Close)
        } else {
            Task::none()
        };
        (
            Self {
                mode,
                ui_cfg,
                palette,
                laptop,
                niri,
                depth_tilt: initial_tilt,
                status_msg: String::new(),
                cache: canvas::Cache::default(),
            },
            auto_close,
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen().map(Message::IcedEvent);
        match self.mode {
            UiMode::Hub | UiMode::Bar => {
                let tick = iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh);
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
            Message::DataLoaded(p, l, n) => {
                self.palette = p;
                self.laptop = l;
                self.niri = n;
                self.cache.clear();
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
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) = ev {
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
