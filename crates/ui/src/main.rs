use iced::mouse;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Size, Subscription, Task};
use iced_layershell::application;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;
use wibu_proto::{LaptopStatus, NiriSnapshot, Request, Response, ThemePalette, daemon_socket_path};

#[derive(Debug, Clone, PartialEq, Eq)]
enum UiMode {
    Hub,
    Osd { title: String, value: Option<u8> },
}

fn parse_args() -> UiMode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("osd") {
        let title = args.get(1).cloned().unwrap_or_else(|| "Wibu-Shell".into());
        let value = args.get(2).and_then(|v| v.parse::<u8>().ok());
        return UiMode::Osd { title, value };
    }
    UiMode::Hub
}

pub fn main() -> Result<(), iced_layershell::Error> {
    iced_layershell::disable_clipboard();
    let mode = parse_args();
    let is_osd = matches!(mode, UiMode::Osd { .. });
    let layer_settings = if is_osd {
        LayerShellSettings {
            size: Some((340, 86)),
            exclusive_zone: -1,
            anchor: Anchor::Top,
            margin: (24, 0, 0, 0),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            events_transparent: true,
        }
    } else {
        LayerShellSettings {
            size: Some((450, 760)),
            exclusive_zone: 0,
            anchor: Anchor::Right | Anchor::Bottom,
            margin: (0, 24, 24, 0),
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::OnDemand,
            start_mode: StartMode::Active,
            events_transparent: false,
        }
    };

    let init_mode = mode.clone();
    application(move || WibuApp::new(init_mode.clone()), namespace, WibuApp::update, WibuApp::view)
        .style(|app, _theme| iced_core_appearance(app))
        .subscription(WibuApp::subscription)
        .settings(Settings {
            id: Some("wibu-ui".into()),
            layer_settings,
            antialiasing: true,
            ..Default::default()
        })
        .run()
}

fn iced_core_appearance(_app: &WibuApp) -> iced::theme::Style {
    iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    }
}

fn namespace() -> String {
    String::from("wibu-shell")
}

struct UiConfig {
    depth_effect: String,
    osd_timeout_ms: u64,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            depth_effect: "2.5d".into(),
            osd_timeout_ms: 1600,
        }
    }
}

fn load_ui_config() -> UiConfig {
    let mut cfg = UiConfig::default();
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    let Ok(raw) = std::fs::read_to_string(base.join("wibu-shell/config.toml")) else {
        return cfg;
    };
    for line in raw.lines() {
        let s = line.trim();
        if s.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = s.split_once('=') {
            let key = k.trim();
            let val = v.split('#').next().unwrap_or("").trim().trim_matches('"').trim_matches('\'');
            match key {
                "depth_effect" if !val.is_empty() => cfg.depth_effect = val.to_ascii_lowercase(),
                "osd_timeout_ms" => {
                    if let Ok(ms) = val.parse::<u64>() {
                        cfg.osd_timeout_ms = ms.clamp(400, 10_000);
                    }
                }
                _ => {}
            }
        }
    }
    cfg
}

struct WibuApp {
    mode: UiMode,
    ui_cfg: UiConfig,
    palette: ThemePalette,
    laptop: LaptopStatus,
    niri: NiriSnapshot,
    depth_tilt: f32, // -1.0..1.0 subtle 2.5D bezel parallax (0 GPU shader cost)
    status_msg: String,
    cache: canvas::Cache,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Refresh,
    DataLoaded(ThemePalette, LaptopStatus, NiriSnapshot),
    SetPowerMode(String),
    SetFanMode(String),
    StepBrightness(i8),
    FocusWorkspace(u64),
    Tilt(f32),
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
        if matches!(self.mode, UiMode::Hub) {
            // Poll only while Hub window is open; unmapped/closed = 0 CPU/GPU.
            let tick = iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh);
            Subscription::batch([events, tick])
        } else {
            events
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
            Message::SetPowerMode(m) => {
                self.status_msg = format!("Power: {m}");
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetMode { mode: m });
                        fetch_all_sync()
                    },
                    |(p, l, n)| Message::DataLoaded(p, l, n),
                )
            }
            Message::SetFanMode(f) => {
                self.status_msg = format!("Fan: {f}");
                Task::perform(
                    async move {
                        let _ = rpc(&Request::LaptopSetFan { fan_mode: f });
                        fetch_all_sync()
                    },
                    |(p, l, n)| Message::DataLoaded(p, l, n),
                )
            }
            Message::StepBrightness(delta) => {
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
            Message::FocusWorkspace(id) => Task::perform(
                async move {
                    let _ = rpc(&Request::NiriFocusWorkspace { id });
                    fetch_all_sync()
                },
                |(p, l, n)| Message::DataLoaded(p, l, n),
            ),
            Message::Tilt(t) => {
                if self.ui_cfg.depth_effect == "flat" {
                    self.depth_tilt = 0.0;
                } else {
                    self.depth_tilt = t.clamp(-1.0, 1.0);
                }
                self.cache.clear();
                Task::none()
            }
            Message::IcedEvent(ev) => {
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) = ev {
                    match key {
                        keyboard::Key::Named(keyboard::key::Named::Escape) => std::process::exit(0),
                        keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                            return self.update(Message::Tilt(self.depth_tilt - 0.35));
                        }
                        keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                            return self.update(Message::Tilt(self.depth_tilt + 0.35));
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
            UiMode::Osd { title, value } => self.view_osd(title, *value),
            UiMode::Hub => self.view_hub(),
        }
    }

    fn view_osd<'a>(&'a self, title: &'a str, value: Option<u8>) -> Element<'a, Message> {
        let bg = hex_color(&self.palette.surface_mid);
        let border = hex_color(&self.palette.primary);
        let fg = hex_color(&self.palette.fg);
        let sub = hex_color(&self.palette.muted_hi);

        let val_text = value.map(|v| format!("{v}%")).unwrap_or_else(|| "OK".into());
        let pct = value.unwrap_or(100).min(100) as f32 / 100.0;

        let bar = container(
            container(text(""))
                .width(Length::FillPortion(((pct * 100.0).round() as u16).max(1)))
                .height(8)
                .style(move |_| container::Style {
                    background: Some(Background::Color(border)),
                    border: Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        )
        .width(Length::Fill)
        .height(8)
        .style(move |_| container::Style {
            background: Some(Background::Color(hex_color(&self.palette.surface_high))),
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

        let card = container(
            column![
                row![
                    text(title).size(15).color(fg),
                    container(text(val_text).size(14).color(border)).align_x(Alignment::End).width(Length::Fill),
                ]
                .align_y(Alignment::Center),
                bar,
                text("Wibu-Shell Iced OSD (0% GPU idle)").size(11).color(sub),
            ]
            .spacing(6),
        )
        .padding([12, 18])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border,
                width: 2.0,
                radius: 18.0.into(),
            },
            ..Default::default()
        });

        card.into()
    }

    fn view_hub(&self) -> Element<'_, Message> {
        let fg = hex_color(&self.palette.fg);
        let sub = hex_color(&self.palette.muted_hi);
        let pri = hex_color(&self.palette.primary);
        let on_pri = hex_color(&self.palette.on_primary);
        let card_bg = hex_color(&self.palette.surface_mid);
        let surf_hi = hex_color(&self.palette.surface_high);

        // Header bar inside crisp ROG 2.5D bezel
        let header = row![
            column![
                text("WIBU-SHELL").size(16).color(pri),
                text(format!(
                    "CPU {}C {}W  •  GPU {}C {}W",
                    self.laptop.telemetry.cpu_temp,
                    self.laptop.telemetry.cpu_power_w,
                    self.laptop.telemetry.gpu_temp,
                    self.laptop.telemetry.gpu_power_w
                ))
                .size(12)
                .color(sub),
            ]
            .spacing(2),
            row![
                chip_btn("<", false, pri, on_pri, surf_hi, fg, Message::Tilt(self.depth_tilt - 0.35)),
                chip_btn(">", false, pri, on_pri, surf_hi, fg, Message::Tilt(self.depth_tilt + 0.35)),
                chip_btn("X", false, pri, on_pri, surf_hi, fg, Message::Close),
            ]
            .spacing(6),
        ]
        .align_y(Alignment::Center)
        .spacing(8);

        // Power modes
        let modes_row = row![
            chip_btn("Perf", self.laptop.mode == "performance", pri, on_pri, surf_hi, fg, Message::SetPowerMode("performance".into())),
            chip_btn("Balanced", self.laptop.mode == "balanced", pri, on_pri, surf_hi, fg, Message::SetPowerMode("balanced".into())),
            chip_btn("Battery", self.laptop.mode == "battery", pri, on_pri, surf_hi, fg, Message::SetPowerMode("battery".into())),
        ]
        .spacing(8);

        // Fan modes
        let fans_row = row![
            chip_btn("Balanced", self.laptop.fan_mode == "balanced", pri, on_pri, surf_hi, fg, Message::SetFanMode("balanced".into())),
            chip_btn("Quiet", self.laptop.fan_mode == "quiet", pri, on_pri, surf_hi, fg, Message::SetFanMode("quiet".into())),
            chip_btn("Silent", self.laptop.fan_mode == "silent", pri, on_pri, surf_hi, fg, Message::SetFanMode("silent".into())),
            chip_btn("Max", self.laptop.fan_mode == "max", pri, on_pri, surf_hi, fg, Message::SetFanMode("max".into())),
        ]
        .spacing(8);

        // Brightness + Battery
        let hw_card = container(
            column![
                text(format!(
                    "Battery: {}% ({})  •  Fan: {}/{} RPM",
                    self.laptop.power_supply.battery_capacity,
                    self.laptop.power_supply.battery_status,
                    self.laptop.telemetry.cpu_fan,
                    self.laptop.telemetry.gpu_fan
                ))
                .size(13)
                .color(fg),
                row![
                    text(format!("Screen: {}%", self.laptop.backlight.percent)).size(13).color(sub),
                    chip_btn("-10%", false, pri, on_pri, surf_hi, fg, Message::StepBrightness(-10)),
                    chip_btn("+10%", false, pri, on_pri, surf_hi, fg, Message::StepBrightness(10)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8),
        )
        .padding(12)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(card_bg)),
            border: Border {
                color: hex_color(&self.palette.border),
                width: 1.5,
                radius: 14.0.into(),
            },
            ..Default::default()
        });

        // Niri Workspaces directly from wibud NIRI_SOCKET
        let mut ws_row = row![].spacing(6);
        for ws in &self.niri.workspaces {
            let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
            ws_row = ws_row.push(chip_btn(
                &label,
                ws.is_focused || ws.is_active,
                pri,
                on_pri,
                surf_hi,
                fg,
                Message::FocusWorkspace(ws.id),
            ));
        }

        let windows_col = self.niri.windows.iter().take(6).fold(column![].spacing(4), |col, w| {
            let app = w.app_id.as_deref().unwrap_or("window");
            let title = w.title.as_deref().unwrap_or("");
            let line = format!("• {app}: {title}");
            col.push(text(line).size(12).color(if w.is_focused { pri } else { sub }))
        });

        let inner = scrollable(
            column![
                header,
                text("Power Profile").size(12).color(sub),
                modes_row,
                text("Fan Curve").size(12).color(sub),
                fans_row,
                hw_card,
                text(format!("Niri Workspaces ({})", self.niri.focused_output.as_deref().unwrap_or("Niri"))).size(12).color(sub),
                ws_row,
                text("Open Windows").size(12).color(sub),
                windows_col,
                text(if self.status_msg.is_empty() {
                    "Esc: close • Arrows: 2.5D bezel tilt • Tiny-Skia"
                } else {
                    self.status_msg.as_str()
                })
                .size(11)
                .color(sub),
            ]
            .spacing(12)
            .padding([28, 28]),
        )
        .width(Length::Fill)
        .height(Length::Fill);

        // Layer 2.5D ROG Phone Bezel Canvas behind crisp native Iced text/controls
        let bezel = Canvas::new(Bezel25D {
            tilt: self.depth_tilt,
            bg: hex_color(&self.palette.bg),
            surface: hex_color(&self.palette.surface),
            border: pri,
            accent: hex_color(&self.palette.tertiary),
            cache: &self.cache,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        iced::widget::stack![bezel, inner].width(Length::Fill).height(Length::Fill).into()
    }
}

fn chip_btn<'a>(
    label: &str,
    active: bool,
    pri: Color,
    on_pri: Color,
    surf: Color,
    fg: Color,
    msg: Message,
) -> Element<'a, Message> {
    let txt = text(label.to_string())
        .size(12)
        .color(if active { on_pri } else { fg });
    button(txt)
        .padding([6, 11])
        .style(move |_, _| button::Style {
            background: Some(Background::Color(if active { pri } else { surf })),
            text_color: if active { on_pri } else { fg },
            border: Border {
                color: pri,
                width: if active { 1.5 } else { 1.0 },
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .on_press(msg)
        .into()
}

struct Bezel25D<'a> {
    tilt: f32,
    bg: Color,
    surface: Color,
    border: Color,
    accent: Color,
    cache: &'a canvas::Cache,
}

impl<'a> canvas::Program<Message> for Bezel25D<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let geom = self.cache.draw(renderer, bounds.size(), |frame| {
            let side_w = (self.tilt.abs() * 14.0).max(4.0);
            let left_ext = if self.tilt > 0.0 { side_w } else { 0.0 };
            let right_ext = if self.tilt < 0.0 { side_w } else { 0.0 };

            // Outer 2.5D phone thickness edge (zero FBO blur, pure crisp vector)
            let body = Path::rounded_rectangle(
                Point::new(4.0, 4.0),
                Size::new(bounds.width - 8.0, bounds.height - 8.0),
                28.0.into(),
            );
            frame.fill(&body, self.bg);
            frame.stroke(&body, Stroke::default().with_color(self.border).with_width(2.5));

            // Inner screen surface shifted by 2.5D tilt
            let inner_x = 12.0 + left_ext;
            let inner_w = (bounds.width - 24.0 - left_ext - right_ext).max(100.0);
            let screen = Path::rounded_rectangle(
                Point::new(inner_x, 12.0),
                Size::new(inner_w, bounds.height - 24.0),
                22.0.into(),
            );
            frame.fill(&screen, self.surface);
            frame.stroke(&screen, Stroke::default().with_color(self.accent).with_width(1.2));

            // ROG top speaker / camera pill notch
            let notch = Path::rounded_rectangle(
                Point::new(inner_x + inner_w / 2.0 - 42.0, 17.0),
                Size::new(84.0, 6.0),
                3.0.into(),
            );
            frame.fill(&notch, self.border);
        });
        vec![geom]
    }
}

fn hex_color(hex: &str) -> Color {
    let s = hex.trim_start_matches('#');
    if s.len() >= 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        )
    {
        return Color::from_rgb8(r, g, b);
    }
    Color::from_rgb8(0x1a, 0x21, 0x20)
}

fn rpc(req: &Request) -> Result<Response, String> {
    let mut stream = UnixStream::connect(daemon_socket_path()).map_err(|e| e.to_string())?;
    let mut line = serde_json::to_string(req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut reply).map_err(|e| e.to_string())?;
    serde_json::from_str::<Response>(reply.trim()).map_err(|e| e.to_string())
}

fn fetch_all_sync() -> (ThemePalette, LaptopStatus, NiriSnapshot) {
    let palette = match rpc(&Request::ThemePalette) {
        Ok(Response::ThemePalette(p)) => p,
        _ => ThemePalette::default(),
    };
    let laptop = match rpc(&Request::LaptopStatus) {
        Ok(Response::LaptopStatus(l)) => l,
        _ => LaptopStatus::default(),
    };
    let niri = match rpc(&Request::NiriSnapshot) {
        Ok(Response::NiriSnapshot(n)) => n,
        _ => NiriSnapshot::default(),
    };
    (palette, laptop, niri)
}
