mod pam;

use iced::keyboard;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{Space, button, column, container, image, row, stack, text};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Point, Radians,
    Rectangle, Shadow, Subscription, Task, Vector, mouse,
};
use iced_sessionlock::application;
use iced_sessionlock::settings::Settings;
use iced_sessionlock::to_session_message;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wibu_proto::{LaptopStatus, Request, Response, ThemePalette, daemon_socket_path};

const MAX_DOTS: usize = 16;

const BOLD_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Google Sans Flex"),
    weight: iced::font::Weight::ExtraBold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

const MED_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Google Sans Flex"),
    weight: iced::font::Weight::Bold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

const MS_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Material Symbols Rounded"),
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum PowerConfirm {
    Reboot,
    Poweroff,
}

#[derive(Debug, Clone, Default)]
struct MediaInfo {
    present: bool,
    playing: bool,
    title: String,
    artist: String,
}

#[derive(Debug, Clone, Default)]
struct WeatherBadge {
    temp: String,
    label: String,
    kind: String,
}

#[derive(Debug, Clone)]
struct ClockStrings {
    hhmm: String,
    date_long: String,
}

#[to_session_message]
#[derive(Debug, Clone)]
enum Message {
    IcedEvent(iced::Event),
    ClockTick,
    AnimTick,
    MediaPoll,
    Submit,
    AuthResult(Result<(), String>),
    MediaToggle,
    PowerSleep,
    PowerClick(PowerConfirm),
}

struct LockApp {
    username: String,
    palette: ThemePalette,
    wallpaper: Option<image::Handle>,
    avatar: Option<image::Handle>,
    clock: ClockStrings,
    locked_since: String,
    weather: Option<WeatherBadge>,
    battery: Option<(u8, bool)>,
    media: MediaInfo,

    password: String,
    all_selected: bool,
    checking: bool,
    failure: Option<String>,
    last_typed_at: Option<Instant>,
    shake_started: Option<Instant>,
    sparkle_t: f32,
    confirm_power: Option<(PowerConfirm, Instant)>,
}

impl LockApp {
    fn boot() -> (Self, Task<Message>) {
        let username = current_username();
        let (palette, status) = fetch_daemon_state();
        let wallpaper = detect_wallpaper_path().map(image::Handle::from_path);
        let avatar = detect_avatar_path().map(image::Handle::from_path);
        let clock = now_clock_strings();
        let locked_since = clock.hhmm.clone();
        let weather = load_weather_cache();
        let battery = status.and_then(|s| {
            if s.power_supply.battery_capacity >= 0 {
                let charging = s.power_supply.ac_online
                    || s.power_supply.battery_status.eq_ignore_ascii_case("Charging");
                Some((s.power_supply.battery_capacity.min(100) as u8, charging))
            } else {
                None
            }
        });
        let media = query_media();

        (
            Self {
                username,
                palette,
                wallpaper,
                avatar,
                clock,
                locked_since,
                weather,
                battery,
                media,
                password: String::new(),
                all_selected: false,
                checking: false,
                failure: None,
                last_typed_at: None,
                shake_started: None,
                sparkle_t: 0.0,
                confirm_power: None,
            },
            Task::none(),
        )
    }

    fn has_fast_anim(&self) -> bool {
        if self.checking {
            return true;
        }
        if let Some(t) = self.shake_started
            && t.elapsed() < Duration::from_millis(420)
        {
            return true;
        }
        if let Some(t) = self.last_typed_at
            && t.elapsed() < Duration::from_millis(220)
        {
            return true;
        }
        false
    }

    fn shake_offset_x(&self) -> f32 {
        let Some(started) = self.shake_started else {
            return 0.0;
        };
        let t = started.elapsed().as_secs_f32();
        if t >= 0.40 {
            return 0.0;
        }
        let decay = (1.0 - t / 0.40).powi(2);
        (t * 48.0).sin() * 16.0 * decay
    }

    fn apply_key(
        &mut self,
        key: &keyboard::Key,
        modifiers: keyboard::Modifiers,
        text: Option<&str>,
    ) -> bool {
        if self.checking {
            return false;
        }
        match key.as_ref() {
            keyboard::Key::Named(keyboard::key::Named::Enter) => {
                return true;
            }
            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                self.password.clear();
                self.all_selected = false;
                self.failure = None;
                return false;
            }
            keyboard::Key::Named(keyboard::key::Named::Backspace) => {
                if modifiers.control() || self.all_selected {
                    self.password.clear();
                } else {
                    self.password.pop();
                }
                self.all_selected = false;
                self.failure = None;
                return false;
            }
            keyboard::Key::Named(keyboard::key::Named::Delete) => {
                if self.all_selected {
                    self.password.clear();
                    self.all_selected = false;
                    self.failure = None;
                }
                return false;
            }
            keyboard::Key::Character("a") | keyboard::Key::Character("A")
                if modifiers.control() =>
            {
                if !self.password.is_empty() {
                    self.all_selected = true;
                }
                return false;
            }
            keyboard::Key::Character("u") | keyboard::Key::Character("U")
                if modifiers.control() =>
            {
                self.password.clear();
                self.all_selected = false;
                self.failure = None;
                return false;
            }
            _ => {}
        }

        if modifiers.control() || modifiers.alt() || modifiers.logo() {
            return false;
        }
        if let Some(s) = text {
            let valid: String = s.chars().filter(|c| !c.is_control()).collect();
            if !valid.is_empty() {
                if self.all_selected {
                    self.password.clear();
                    self.all_selected = false;
                }
                if self.password.chars().count() < 128 {
                    self.password.push_str(&valid);
                    self.failure = None;
                    self.last_typed_at = Some(Instant::now());
                }
            }
        }
        false
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::UnLock => Task::none(),
            Message::IcedEvent(ev) => {
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) = ev
                {
                    let should_submit = self.apply_key(&key, modifiers, text.as_deref());
                    if should_submit {
                        return self.update(Message::Submit);
                    }
                }
                Task::none()
            }
            Message::ClockTick => {
                self.clock = now_clock_strings();
                self.sparkle_t = (self.sparkle_t + 0.14) % std::f32::consts::TAU;
                if let Some((_, at)) = &self.confirm_power
                    && at.elapsed() > Duration::from_secs(4)
                {
                    self.confirm_power = None;
                }
                Task::none()
            }
            Message::AnimTick => {
                self.sparkle_t = (self.sparkle_t + 0.05) % std::f32::consts::TAU;
                if let Some(t) = self.shake_started
                    && t.elapsed() >= Duration::from_millis(420)
                {
                    self.shake_started = None;
                }
                Task::none()
            }
            Message::MediaPoll => {
                self.media = query_media();
                if let (_, Some(st)) = fetch_daemon_state()
                    && st.power_supply.battery_capacity >= 0
                {
                    let charging = st.power_supply.ac_online
                        || st.power_supply.battery_status.eq_ignore_ascii_case("Charging");
                    self.battery = Some((st.power_supply.battery_capacity.min(100) as u8, charging));
                }
                Task::none()
            }
            Message::Submit => {
                if self.checking {
                    return Task::none();
                }
                if self.password.is_empty() {
                    self.failure = Some("Enter your password".into());
                    self.shake_started = Some(Instant::now());
                    return Task::none();
                }
                self.checking = true;
                self.all_selected = false;
                self.failure = None;
                let user = self.username.clone();
                let pass = std::mem::take(&mut self.password);
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || pam::authenticate(&user, pass))
                            .await
                            .unwrap_or_else(|_| Err("Authentication worker failed".into()))
                    },
                    Message::AuthResult,
                )
            }
            Message::AuthResult(res) => {
                self.checking = false;
                match res {
                    Ok(()) => Task::done(Message::UnLock),
                    Err(err) => {
                        self.failure = Some(err);
                        self.shake_started = Some(Instant::now());
                        Task::none()
                    }
                }
            }
            Message::MediaToggle => {
                let _ = Command::new("playerctl").arg("play-pause").spawn();
                self.media.playing = !self.media.playing;
                Task::none()
            }
            Message::PowerSleep => {
                self.confirm_power = None;
                let _ = Command::new("systemctl").arg("suspend").spawn();
                Task::none()
            }
            Message::PowerClick(kind) => {
                if let Some((prev, at)) = &self.confirm_power
                    && prev == &kind
                    && at.elapsed() <= Duration::from_secs(4)
                {
                    self.confirm_power = None;
                    let arg = match kind {
                        PowerConfirm::Reboot => "reboot",
                        PowerConfirm::Poweroff => "poweroff",
                    };
                    let _ = Command::new("systemctl").arg(arg).spawn();
                } else {
                    self.confirm_power = Some((kind, Instant::now()));
                }
                Task::none()
            }
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::event::listen().map(Message::IcedEvent),
            iced::time::every(Duration::from_secs(1)).map(|_| Message::ClockTick),
            iced::time::every(Duration::from_secs(3)).map(|_| Message::MediaPoll),
        ];
        if self.has_fast_anim() {
            subs.push(iced::time::every(Duration::from_millis(16)).map(|_| Message::AnimTick));
        }
        Subscription::batch(subs)
    }

    fn view(&self, _window: iced::window::Id) -> Element<'_, Message> {
        let p = &self.palette;
        let primary = hex_color(&p.primary);
        let secondary = hex_color(&p.secondary);
        let tertiary = hex_color(&p.tertiary);
        let bg = hex_color(&p.bg);
        let surface = hex_color(&p.surface);
        let surface_hi = hex_color(&p.surface_high);
        let on_primary = hex_color(&p.on_primary);
        let on_bg = hex_color(&p.fg);

        let panel_bg = Color {
            a: 0.90,
            ..mix_color(surface, bg, 0.35)
        };
        let panel_edge = Color {
            a: 0.50,
            ..mix_color(primary, Color::WHITE, 0.45)
        };
        let cap_bg = Color {
            a: 0.80,
            ..mix_color(bg, surface, 0.25)
        };
        let paper = mix_color(Color::from_rgb8(249, 251, 253), primary, 0.06);
        let ink_dark = mix_color(bg, Color::from_rgb8(18, 22, 32), 0.55);
        let well_bg = mix_color(bg, surface_hi, 0.20);
        let err_rose = Color::from_rgb8(242, 92, 128);

        // 1. Background layer (wallpaper or rich adaptive gradient)
        let backdrop: Element<'_, Message> = if let Some(handle) = &self.wallpaper {
            image(handle.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Cover)
                .into()
        } else {
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Gradient(Gradient::Linear(
                        iced::gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_4))
                            .add_stop(0.0, mix_color(bg, primary, 0.24))
                            .add_stop(0.6, bg)
                            .add_stop(1.0, mix_color(bg, tertiary, 0.20)),
                    ))),
                    ..Default::default()
                })
                .into()
        };

        // 2. Scrim + soft drifting 4-pointed sparkles canvas
        let scrim_canvas: Element<'_, Message> = Canvas::new(LockAtmosphere {
            primary,
            tertiary,
            phase: self.sparkle_t,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        // 3. Left Enamel Side Panel (User tab with halftone + Now Playing + Lock-safe power)
        let avatar_badge: Element<'_, Message> = if let Some(handle) = &self.avatar {
            container(
                image(handle.clone())
                    .width(52)
                    .height(52)
                    .content_fit(ContentFit::Cover),
            )
            .width(56)
            .height(56)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::WHITE)),
                border: Border {
                    color: Color::WHITE,
                    width: 2.5,
                    radius: 28.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            container(
                text("\u{E7FD}")
                    .font(MS_FONT)
                    .size(30)
                    .color(ink_dark),
            )
            .width(56)
            .height(56)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::WHITE)),
                border: Border {
                    color: Color::WHITE,
                    width: 2.0,
                    radius: 28.0.into(),
                },
                ..Default::default()
            })
            .into()
        };

        let user_tab = container(stack![
            Canvas::new(HalftoneCanvas {
                dot_color: Color {
                    a: 0.24,
                    ..mix_color(primary, ink_dark, 0.50)
                },
            })
            .width(Length::Fill)
            .height(Length::Fill),
            container(
                row![
                    Space::new().width(Length::Fill),
                    column![
                        text(&self.username)
                            .font(BOLD_FONT)
                            .size(24)
                            .color(on_primary),
                        text("Screen locked")
                            .font(MED_FONT)
                            .size(13)
                            .color(Color { a: 0.80, ..on_primary }),
                    ]
                    .align_x(Alignment::End)
                    .spacing(2),
                    avatar_badge,
                ]
                .align_y(Alignment::Center)
                .spacing(12),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([12, 16])
            .align_y(Alignment::Center),
        ])
        .width(Length::Fill)
        .height(92)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                iced::gradient::Linear::new(Radians(0.4))
                    .add_stop(0.0, mix_color(primary, Color::WHITE, 0.14))
                    .add_stop(1.0, primary),
            ))),
            border: Border {
                color: Color { a: 0.45, ..Color::WHITE },
                width: 1.5,
                radius: 18.0.into(),
            },
            ..Default::default()
        });

        let mut side_col = column![user_tab].spacing(12);

        if self.media.present {
            side_col = side_col.push(dotted_rule(panel_edge));
            let play_glyph = if self.media.playing { "\u{E034}" } else { "\u{E037}" };
            let media_btn = button(
                container(text(play_glyph).font(MS_FONT).size(20).color(on_primary))
                    .width(38)
                    .height(38)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .on_press(Message::MediaToggle)
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if hover {
                        mix_color(primary, Color::WHITE, 0.18)
                    } else {
                        primary
                    })),
                    border: Border {
                        color: Color { a: 0.35, ..Color::WHITE },
                        width: 1.0,
                        radius: 19.0.into(),
                    },
                    ..Default::default()
                }
            });

            let artist_str = if self.media.artist.is_empty() {
                "Now playing".to_string()
            } else {
                truncate_chars(&self.media.artist, 26)
            };
            let title_str = truncate_chars(&self.media.title, 24);

            side_col = side_col.push(
                row![
                    media_btn,
                    column![
                        text(title_str).font(BOLD_FONT).size(15).color(on_bg),
                        text(artist_str)
                            .font(MED_FONT)
                            .size(12)
                            .color(Color { a: 0.72, ..on_bg }),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .align_y(Alignment::Center)
                .spacing(12)
                .padding([2, 6]),
            );
        }

        // Lock-safe power row inside side panel
        side_col = side_col.push(dotted_rule(panel_edge));
        let confirm_reboot = matches!(
            &self.confirm_power,
            Some((PowerConfirm::Reboot, at)) if at.elapsed() <= Duration::from_secs(4)
        );
        let confirm_poweroff = matches!(
            &self.confirm_power,
            Some((PowerConfirm::Poweroff, at)) if at.elapsed() <= Duration::from_secs(4)
        );

        let sleep_btn = lock_power_btn(
            "\u{E51C}",
            "Sleep",
            false,
            surface_hi,
            err_rose,
            on_bg,
            Message::PowerSleep,
        );
        let reboot_btn = lock_power_btn(
            "\u{E5D5}",
            if confirm_reboot { "Confirm" } else { "Reboot" },
            confirm_reboot,
            surface_hi,
            err_rose,
            on_bg,
            Message::PowerClick(PowerConfirm::Reboot),
        );
        let off_btn = lock_power_btn(
            "\u{E8AC}",
            if confirm_poweroff { "Confirm" } else { "Power" },
            confirm_poweroff,
            surface_hi,
            err_rose,
            on_bg,
            Message::PowerClick(PowerConfirm::Poweroff),
        );

        side_col = side_col.push(
            row![sleep_btn, reboot_btn, off_btn]
                .spacing(8)
                .width(Length::Fill),
        );

        let sidebar_inner = container(side_col)
            .width(Length::Fill)
            .padding(14)
            .style(move |_| container::Style {
                background: Some(Background::Color(panel_bg)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.88),
                    width: 2.2,
                    radius: 24.0.into(),
                },
                ..Default::default()
            });

        let sidebar = container(sidebar_inner)
            .width(338)
            .padding(2.4)
            .style(move |_| container::Style {
                background: Some(Background::Color(ink_dark)),
                border: Border {
                    color: ink_dark,
                    width: 2.0,
                    radius: 26.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        // 4. Title Block (Date Band + Weather Pill + Huge Outlined Clock)
        let date_band = container(
            text(&self.clock.date_long)
                .font(BOLD_FONT)
                .size(26)
                .color(Color::WHITE),
        )
        .padding([10, 26])
        .style(move |_| container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                iced::gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2))
                    .add_stop(0.0, Color { a: 0.78, ..mix_color(bg, primary, 0.30) })
                    .add_stop(0.75, Color { a: 0.62, ..mix_color(bg, primary, 0.20) })
                    .add_stop(1.0, Color { a: 0.0, ..bg }),
            ))),
            border: Border {
                color: Color { a: 0.25, ..primary },
                width: 1.0,
                radius: 14.0.into(),
            },
            ..Default::default()
        });

        let mut date_row = row![date_band].spacing(12).align_y(Alignment::Center);
        if let Some(w) = &self.weather {
            let icon = weather_glyph(&w.kind);
            let weather_pill = container(
                row![
                    text(icon).font(MS_FONT).size(20).color(primary),
                    text(format!("{}  ·  {}", w.temp, w.label))
                        .font(BOLD_FONT)
                        .size(16)
                        .color(Color::WHITE),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 18])
            .style(move |_| container::Style {
                background: Some(Background::Color(cap_bg)),
                border: Border {
                    color: panel_edge,
                    width: 1.5,
                    radius: 22.0.into(),
                },
                ..Default::default()
            });
            date_row = date_row.push(weather_pill);
        }

        let clock_glow_color = mix_color(primary, tertiary, 0.52);
        let clock_block: Element<'_, Message> = Canvas::new(OutlinedClockCanvas {
            value: self.clock.hhmm.clone(),
            outline_col: clock_glow_color,
            shadow_col: Color::from_rgba(0.03, 0.05, 0.09, 0.58),
        })
        .width(520.0)
        .height(186.0)
        .into();

        let title_col = column![date_row, clock_block].spacing(4);

        // 5. Top-Right Battery Capsule
        let top_right: Element<'_, Message> = if let Some((pct, charging)) = self.battery {
            let icon = if charging {
                "\u{E1A3}"
            } else if pct >= 85 {
                "\u{E1A4}"
            } else if pct >= 35 {
                "\u{EBD0}"
            } else {
                "\u{E19C}"
            };
            let bat_col = if pct <= 20 && !charging {
                err_rose
            } else if charging {
                primary
            } else {
                Color::WHITE
            };
            container(
                row![
                    text(icon).font(MS_FONT).size(22).color(bat_col),
                    text(format!("{pct}%"))
                        .font(BOLD_FONT)
                        .size(19)
                        .color(Color::WHITE),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 20])
            .style(move |_| container::Style {
                background: Some(Background::Color(cap_bg)),
                border: Border {
                    color: panel_edge,
                    width: 1.5,
                    radius: 24.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            Space::new().width(0).height(0).into()
        };

        // 6. Bottom-Left Locked Since Capsule
        let locked_pill = container(
            row![
                text("\u{E897}").font(MS_FONT).size(18).color(primary),
                text(format!("Locked since {}", self.locked_since))
                    .font(BOLD_FONT)
                    .size(16)
                    .color(Color::WHITE),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([11, 20])
        .style(move |_| container::Style {
            background: Some(Background::Color(cap_bg)),
            border: Border {
                color: panel_edge,
                width: 1.5,
                radius: 24.0.into(),
            },
            ..Default::default()
        });

        // 7. Bottom-Right Password & Unlock Pull-Buttons
        let dot_colors = [
            primary,
            mix_color(secondary, Color::WHITE, 0.25),
            mix_color(tertiary, Color::WHITE, 0.20),
            mix_color(primary, Color::from_rgb8(255, 224, 130), 0.45),
            mix_color(primary, Color::from_rgb8(255, 130, 178), 0.42),
        ];

        let char_count = self.password.chars().count();
        let shown = char_count.min(MAX_DOTS);
        let newest_pop = self
            .last_typed_at
            .map(|t| {
                let s = (t.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0);
                1.0 + (1.0 - s) * 0.26
            })
            .unwrap_or(1.0);

        let mut dots_row = row![].spacing(8).align_y(Alignment::Center);
        if shown == 0 {
            dots_row = dots_row.push(
                text(if self.checking {
                    "Authenticating…"
                } else {
                    "Type password…"
                })
                .font(MED_FONT)
                .size(14)
                .color(Color { a: 0.48, ..Color::WHITE }),
            );
        } else {
            for idx in 0..shown {
                let color_idx = (char_count - shown + idx) % dot_colors.len();
                let c = dot_colors[color_idx];
                let d_size = if idx + 1 == shown {
                    (16.0 * newest_pop).min(21.0)
                } else {
                    16.0
                };
                let dot_alpha = if self.checking { 0.45 } else { 1.0 };
                dots_row = dots_row.push(
                    container(Space::new().width(d_size).height(d_size)).style(move |_| {
                        container::Style {
                            background: Some(Background::Color(Color { a: dot_alpha, ..c })),
                            border: Border {
                                color: Color::from_rgba(1.0, 1.0, 1.0, 0.55 * dot_alpha),
                                width: 1.5,
                                radius: (d_size / 2.0).into(),
                            },
                            ..Default::default()
                        }
                    }),
                );
            }
        }

        let dots_wrap = container(dots_row)
            .padding(if self.all_selected && shown > 0 {
                [4, 12]
            } else {
                [0, 0]
            })
            .style(move |_| {
                if self.all_selected && shown > 0 {
                    container::Style {
                        background: Some(Background::Color(Color { a: 0.35, ..primary })),
                        border: Border {
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.78),
                            width: 1.5,
                            radius: 16.0.into(),
                        },
                        ..Default::default()
                    }
                } else {
                    container::Style::default()
                }
            });

        let pw_well = container(dots_wrap)
            .width(Length::Fill)
            .height(42)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(well_bg)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                    width: 1.0,
                    radius: 21.0.into(),
                },
                ..Default::default()
            });

        let failed = self.failure.is_some();
        let pw_pill = container(
            column![
                text(if self.checking { "Checking…" } else { "Password" })
                    .font(BOLD_FONT)
                    .size(22)
                    .color(if failed { err_rose } else { ink_dark }),
                pw_well,
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .width(440)
        .height(104)
        .padding([12, 22])
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(paper)),
            border: Border {
                color: if failed {
                    err_rose
                } else {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.90)
                },
                width: if failed { 3.5 } else { 2.0 },
                radius: 40.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 18.0,
            },
            ..Default::default()
        });

        let shake_x = self.shake_offset_x();
        let pw_shifted = container(pw_pill).padding(iced::Padding {
            top: 0.0,
            right: (-shake_x).max(0.0),
            bottom: 0.0,
            left: shake_x.max(0.0),
        });

        let mut pw_stack = column![].spacing(10).align_x(Alignment::Start);
        if let Some(err) = &self.failure {
            let bubble = container(
                row![
                    text("\u{E002}").font(MS_FONT).size(18).color(Color::WHITE),
                    text(err).font(BOLD_FONT).size(15).color(Color::WHITE),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([9, 18])
            .style(move |_| container::Style {
                background: Some(Background::Color(err_rose)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.55),
                    width: 1.5,
                    radius: 14.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 12.0,
                },
                ..Default::default()
            });
            pw_stack = pw_stack.push(container(bubble).padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 24.0,
            }));
        }
        pw_stack = pw_stack.push(pw_shifted);

        // Unlock pill
        let enter_tag = container(text("Enter").font(BOLD_FONT).size(12).color(Color::WHITE))
            .padding([3, 10])
            .style(move |_| container::Style {
                background: Some(Background::Color(err_rose)),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            });

        let unlock_well = container(
            text(if self.checking { "\u{E9D0}" } else { "\u{E5C8}" })
                .font(MS_FONT)
                .size(24)
                .color(primary),
        )
        .width(Length::Fill)
        .height(42)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(well_bg)),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                width: 1.0,
                radius: 21.0.into(),
            },
            ..Default::default()
        });

        let unlock_btn = button(
            column![
                row![
                    enter_tag,
                    text("Unlock").font(BOLD_FONT).size(22).color(on_primary),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                unlock_well,
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .width(248)
        .height(104)
        .padding([12, 20])
        .on_press(Message::Submit)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered);
            let bg_c = if hover {
                mix_color(primary, Color::WHITE, 0.12)
            } else {
                primary
            };
            button::Style {
                background: Some(Background::Color(bg_c)),
                border: Border {
                    color: Color::from_rgba(1.0, 1.0, 1.0, 0.65),
                    width: 2.0,
                    radius: 40.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                    offset: Vector::new(0.0, 8.0),
                    blur_radius: 18.0,
                },
                ..Default::default()
            }
        });

        let controls_row = row![pw_stack, unlock_btn]
            .spacing(18)
            .align_y(Alignment::End);

        // Full foreground composition
        let top_area = row![
            container(sidebar).padding(iced::Padding {
                top: 64.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            }),
            Space::new().width(42),
            title_col,
            Space::new().width(Length::Fill),
            top_right,
        ]
        .align_y(Alignment::Start)
        .width(Length::Fill);

        let bottom_area = row![
            locked_pill,
            Space::new().width(Length::Fill),
            controls_row,
        ]
        .align_y(Alignment::End)
        .width(Length::Fill);

        let foreground = container(
            column![top_area, Space::new().height(Length::Fill), bottom_area]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([40, 56]);

        stack![backdrop, scrim_canvas, foreground]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

fn lock_power_btn<'a>(
    glyph: &'a str,
    label: &'a str,
    armed: bool,
    surface_hi: Color,
    err_rose: Color,
    on_bg: Color,
    msg: Message,
) -> Element<'a, Message> {
    button(
        row![
            text(glyph)
                .font(MS_FONT)
                .size(16)
                .color(if armed { Color::WHITE } else { on_bg }),
            text(label)
                .font(BOLD_FONT)
                .size(12)
                .color(if armed { Color::WHITE } else { on_bg }),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 8])
    .on_press(msg)
    .style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered);
        let fill = if armed {
            err_rose
        } else if hover {
            mix_color(surface_hi, Color::WHITE, 0.14)
        } else {
            Color {
                a: 0.78,
                ..surface_hi
            }
        };
        button::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, if armed { 0.55 } else { 0.16 }),
                width: 1.0,
                radius: 13.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

fn dotted_rule<'a>(color: Color) -> Element<'a, Message> {
    Canvas::new(DottedRuleCanvas { color })
        .width(Length::Fill)
        .height(8)
        .into()
}

struct DottedRuleCanvas {
    color: Color,
}

impl canvas::Program<Message> for DottedRuleCanvas {
    type State = ();
    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let mut x = 4.0;
        let y = bounds.height * 0.5;
        while x < bounds.width - 4.0 {
            frame.fill(&Path::circle(Point::new(x, y), 1.8), self.color);
            x += 9.0;
        }
        vec![frame.into_geometry()]
    }
}

struct HalftoneCanvas {
    dot_color: Color,
}

impl canvas::Program<Message> for HalftoneCanvas {
    type State = ();
    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let cols = 8;
        let rows = 7;
        let cell = 11.0;
        for r in 0..rows {
            for c in 0..cols {
                let k = 1.0 - (c as f32 + r as f32 * 0.55) / cols as f32;
                if k > 0.14 {
                    let rad = cell * k * 0.44;
                    let cx = 8.0 + c as f32 * cell + ((r % 2) as f32) * cell * 0.5;
                    let cy = 6.0 + r as f32 * cell;
                    frame.fill(&Path::circle(Point::new(cx, cy), rad), self.dot_color);
                }
            }
        }
        // Signature two slanted stage-light glossy bands
        let band_col = Color::from_rgba(1.0, 1.0, 1.0, 0.20);
        let h = bounds.height;
        let skew = h * 0.22;
        for (bx, bw) in [(bounds.width * 0.44, 38.0_f32), (bounds.width * 0.44 + 48.0, 16.0_f32)] {
            let p = Path::new(|b| {
                b.move_to(Point::new(bx + skew, 0.0));
                b.line_to(Point::new(bx + bw + skew, 0.0));
                b.line_to(Point::new(bx + bw, h));
                b.line_to(Point::new(bx, h));
                b.close();
            });
            frame.fill(&p, band_col);
        }
        vec![frame.into_geometry()]
    }
}

struct OutlinedClockCanvas {
    value: String,
    outline_col: Color,
    shadow_col: Color,
}

impl canvas::Program<Message> for OutlinedClockCanvas {
    type State = ();
    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let base_x = 12.0;
        let base_y = bounds.height * 0.5;
        let sz = 162.0;
        let outline_r = 6.5;

        // 1. Soft drop shadow
        frame.fill_text(canvas::Text {
            content: self.value.clone(),
            position: Point::new(base_x + 6.0, base_y + 9.0),
            color: self.shadow_col,
            size: sz.into(),
            font: BOLD_FONT,
            align_x: iced::alignment::Horizontal::Left.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        // 2. 14-point crisp SekaiPop glowing halo outline
        let steps = 14usize;
        for i in 0..steps {
            let a = (i as f32) * std::f32::consts::TAU / (steps as f32);
            frame.fill_text(canvas::Text {
                content: self.value.clone(),
                position: Point::new(base_x + a.cos() * outline_r, base_y + a.sin() * outline_r),
                color: self.outline_col,
                size: sz.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Left.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }

        // 3. Pure white foreground face
        frame.fill_text(canvas::Text {
            content: self.value.clone(),
            position: Point::new(base_x, base_y),
            color: Color::WHITE,
            size: sz.into(),
            font: BOLD_FONT,
            align_x: iced::alignment::Horizontal::Left.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });
        vec![frame.into_geometry()]
    }
}

struct LockAtmosphere {
    primary: Color,
    tertiary: Color,
    phase: f32,
}

impl canvas::Program<Message> for LockAtmosphere {
    type State = ();
    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        // Vertical readability scrim
        let scrim = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, bounds.height))
                .add_stop(0.0, Color::from_rgba(0.04, 0.05, 0.09, 0.48))
                .add_stop(0.45, Color::from_rgba(0.04, 0.05, 0.09, 0.18))
                .add_stop(1.0, Color::from_rgba(0.03, 0.04, 0.08, 0.68)),
        );
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), scrim);

        // Subtle 4-pointed sparkles
        let pts: [(f32, f32, f32, f32); 8] = [
            (0.20, 0.10, 12.0, 0.0),
            (0.48, 0.07, 9.0, 1.2),
            (0.64, 0.21, 16.0, 2.1),
            (0.80, 0.14, 11.0, 3.0),
            (0.91, 0.43, 14.0, 0.8),
            (0.56, 0.63, 10.0, 4.1),
            (0.32, 0.47, 11.0, 2.7),
            (0.73, 0.56, 8.0, 5.0),
        ];
        for (i, (fx, fy, rad, off)) in pts.iter().enumerate() {
            let pulse = 0.35 + 0.65 * ((self.phase + off).sin() * 0.5 + 0.5);
            let r = rad * (0.65 + 0.35 * pulse);
            let cx = bounds.width * fx;
            let cy = bounds.height * fy;
            let base = if i % 3 == 0 {
                mix_color(self.primary, Color::WHITE, 0.45)
            } else if i % 3 == 1 {
                mix_color(self.tertiary, Color::WHITE, 0.55)
            } else {
                Color::WHITE
            };
            let col = Color {
                a: 0.72 * pulse,
                ..base
            };
            let star = Path::new(|b| {
                b.move_to(Point::new(cx, cy - r));
                b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx + r, cy));
                b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx, cy + r));
                b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx - r, cy));
                b.quadratic_curve_to(Point::new(cx, cy), Point::new(cx, cy - r));
                b.close();
            });
            frame.fill(&star, col);
            frame.stroke(
                &star,
                Stroke::default()
                    .with_width(0.8)
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.35 * pulse)),
            );
        }

        vec![frame.into_geometry()]
    }
}

fn weather_glyph(kind: &str) -> &'static str {
    match kind {
        "clear" | "sun" => "\u{E81A}",
        "rain" | "drizzle" => "\u{F176}",
        "storm" | "thunder" => "\u{EBDB}",
        "fog" => "\u{E818}",
        _ => "\u{E2BD}",
    }
}

fn current_username() -> String {
    if let Ok(u) = std::env::var("USER")
        && !u.trim().is_empty()
    {
        return u;
    }
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if !pw.is_null() && !(*pw).pw_name.is_null() {
            return std::ffi::CStr::from_ptr((*pw).pw_name)
                .to_string_lossy()
                .to_string();
        }
    }
    "user".into()
}

fn fetch_daemon_state() -> (ThemePalette, Option<LaptopStatus>) {
    let palette = send_rpc(&Request::ThemePalette)
        .and_then(|r| match r {
            Response::ThemePalette(p) => Some(p),
            _ => None,
        })
        .unwrap_or_else(load_palette_fallback);
    let status = send_rpc(&Request::LaptopStatus).and_then(|r| match r {
        Response::LaptopStatus(s) => Some(s),
        _ => None,
    });
    (palette, status)
}

fn send_rpc(req: &Request) -> Option<Response> {
    let mut stream = UnixStream::connect(daemon_socket_path()).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    let line = serde_json::to_string(req).ok()?;
    stream.write_all(line.as_bytes()).ok()?;
    stream.write_all(b"\n").ok()?;
    stream.flush().ok()?;
    let mut resp_line = String::new();
    BufReader::new(stream).read_line(&mut resp_line).ok()?;
    serde_json::from_str(&resp_line).ok()
}

fn load_palette_fallback() -> ThemePalette {
    let home = std::env::var("HOME").unwrap_or_default();
    for rel in [
        ".cache/wibu-shell/matugen/colors.json",
        ".cache/sekaipop/matugen/colors.json",
    ] {
        let p = PathBuf::from(&home).join(rel);
        if let Ok(raw) = std::fs::read_to_string(&p)
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
        {
            let get = |k: &str, d: &str| {
                v.get("colors")
                    .and_then(|c| c.get(k))
                    .and_then(|x| x.get("dark").or(Some(x)))
                    .and_then(|x| x.as_str())
                    .unwrap_or(d)
                    .to_string()
            };
            let def = ThemePalette::default();
            return ThemePalette {
                primary: get("primary", &def.primary),
                on_primary: get("on_primary", &def.on_primary),
                primary_cont: get("primary_container", &def.primary_cont),
                secondary: get("secondary", &def.secondary),
                tertiary: get("tertiary", &def.tertiary),
                bg: get("background", &def.bg),
                surface: get("surface", &def.surface),
                surface_high: get("surface_container_high", &def.surface_high),
                fg: get("on_background", &def.fg),
                ..def
            };
        }
    }
    ThemePalette::default()
}

fn detect_wallpaper_path() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var("HOME").ok()?);
    let skwd = home.join(".cache/skwd-wall-v2/last-wallpaper.json");
    if let Ok(raw) = std::fs::read_to_string(&skwd)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(path) = v.get("path").and_then(|p| p.as_str())
    {
        let pb = PathBuf::from(path);
        if pb.is_file() {
            return Some(pb);
        }
    }
    [
        home.join("Pictures/Wallpapers/ibuki.jpg"),
        home.join("Pictures/Wallpapers/wallpaper.jpg"),
    ]
    .into_iter()
    .find(|cand| cand.is_file())
}

fn detect_avatar_path() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var("HOME").ok()?);
    for dir in [
        home.join(".local/share/wibu-shell"),
        home.join(".local/share/sekaipop"),
    ] {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().to_string();
                if name.starts_with("avatar")
                    && (name.ends_with(".jpg") || name.ends_with(".png") || name.ends_with(".webp"))
                {
                    return Some(ent.path());
                }
            }
        }
    }
    None
}

fn load_weather_cache() -> Option<WeatherBadge> {
    let home = std::env::var("HOME").ok()?;
    let path = PathBuf::from(home).join(".cache/wibu-shell/weather.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    Some(WeatherBadge {
        temp: v.get("temp")?.as_str()?.to_string(),
        label: v.get("label")?.as_str()?.to_string(),
        kind: v
            .get("kind")
            .and_then(|x| x.as_str())
            .unwrap_or("cloud")
            .to_string(),
    })
}

fn query_media() -> MediaInfo {
    let out = Command::new("playerctl")
        .args(["metadata", "--format", "{{status}}\t{{title}}\t{{artist}}"])
        .output();
    let Ok(out) = out else {
        return MediaInfo::default();
    };
    if !out.status.success() {
        return MediaInfo::default();
    }
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let mut parts = line.splitn(3, '\t');
    let status = parts.next().unwrap_or_default().trim();
    let title = parts.next().unwrap_or_default().trim().to_string();
    let artist = parts.next().unwrap_or_default().trim().to_string();
    if title.is_empty() {
        return MediaInfo::default();
    }
    MediaInfo {
        present: true,
        playing: status.eq_ignore_ascii_case("Playing"),
        title,
        artist,
    }
}

fn now_clock_strings() -> ClockStrings {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    let weekdays = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let wd = weekdays
        .get(tm.tm_wday as usize)
        .copied()
        .unwrap_or("Today");
    let mo = months
        .get(tm.tm_mon as usize)
        .copied()
        .unwrap_or("Month");
    ClockStrings {
        hhmm: format!("{:02}:{:02}", tm.tm_hour, tm.tm_min),
        date_long: format!("{wd}, {mo} {}", tm.tm_mday),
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
    Color::from_rgb8(0x45, 0xD2, 0xC4)
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let k = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * k,
        g: a.g + (b.g - a.g) * k,
        b: a.b + (b.b - a.b) * k,
        a: a.a + (b.a - a.a) * k,
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn main() -> Result<(), iced_sessionlock::Error> {
    let mut args = std::env::args().skip(1);
    if let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("wibu-lock — Native Wayland ext-session-lock-v1 lockscreen for Wibu-Shell");
                println!("Usage: wibu-lock [--help | --version]");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("wibu-lock {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            other => {
                eprintln!("Unknown option: {other}. Try `wibu-lock --help`.");
                std::process::exit(2);
            }
        }
    }

    iced_sessionlock::disable_clipboard();

    application(LockApp::boot, LockApp::update, LockApp::view)
        .subscription(LockApp::subscription)
        .settings(Settings {
            id: Some("wibu-lock".into()),
            default_font: MED_FONT,
            antialiasing: true,
            ..Default::default()
        })
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_input_typing_select_all_and_escape() {
        let mut app = LockApp {
            username: "luxion".into(),
            palette: ThemePalette::default(),
            wallpaper: None,
            avatar: None,
            clock: ClockStrings {
                hhmm: "20:00".into(),
                date_long: "Sunday, December 20".into(),
            },
            locked_since: "20:00".into(),
            weather: None,
            battery: None,
            media: MediaInfo::default(),
            password: String::new(),
            all_selected: false,
            checking: false,
            failure: Some("Wrong password".into()),
            last_typed_at: None,
            shake_started: None,
            sparkle_t: 0.0,
            confirm_power: None,
        };

        assert!(!app.apply_key(
            &keyboard::Key::Character("a".into()),
            keyboard::Modifiers::empty(),
            Some("a"),
        ));
        assert!(!app.apply_key(
            &keyboard::Key::Character("b".into()),
            keyboard::Modifiers::empty(),
            Some("b"),
        ));
        assert_eq!(app.password, "ab");
        assert!(app.failure.is_none());

        // Ctrl+A selects all, next char replaces
        assert!(!app.apply_key(
            &keyboard::Key::Character("a".into()),
            keyboard::Modifiers::CTRL,
            None,
        ));
        assert!(app.all_selected);
        assert!(!app.apply_key(
            &keyboard::Key::Character("z".into()),
            keyboard::Modifiers::empty(),
            Some("z"),
        ));
        assert_eq!(app.password, "z");
        assert!(!app.all_selected);

        // Enter requests submit
        assert!(app.apply_key(
            &keyboard::Key::Named(keyboard::key::Named::Enter),
            keyboard::Modifiers::empty(),
            None,
        ));

        // Escape clears password
        assert!(!app.apply_key(
            &keyboard::Key::Named(keyboard::key::Named::Escape),
            keyboard::Modifiers::empty(),
            None,
        ));
        assert!(app.password.is_empty());
    }
}
