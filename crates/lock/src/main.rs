mod pam;

use iced::keyboard;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{Space, button, column, container, float, image, row, stack, text};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Gradient, Length, Point, Radians,
    Rectangle, Shadow, Size, Subscription, Task, Vector, mouse,
};
use iced_sessionlock::application;
use iced_sessionlock::settings::Settings;
use iced_sessionlock::to_session_message;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wibu_proto::{
    LaptopStatus, LyricLine, LyricsSnapshot, Request, Response, ThemePalette, daemon_socket_path,
};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LockStyle {
    Gacha,
    Poster,
}

impl LockStyle {
    fn from_str_lossy(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("poster") {
            Self::Poster
        } else {
            Self::Gacha
        }
    }
}

static CLI_LOCK_STYLE: std::sync::OnceLock<Option<LockStyle>> = std::sync::OnceLock::new();

#[derive(Debug, Clone, Default)]
struct MediaInfo {
    present: bool,
    playing: bool,
    title: String,
    artist: String,
    pos_ms: i64,
    len_secs: u64,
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
    LyricsLoaded(LyricsSnapshot),
    FprintStatus(Option<String>),
    FprintRetry,
    FprintMatched,
    PowerSleep,
    PowerClick(PowerConfirm),
}

struct LockApp {
    username: String,
    palette: ThemePalette,
    lock_style: LockStyle,
    wallpaper: Option<image::Handle>,
    avatar: Option<image::Handle>,
    clock: ClockStrings,
    locked_since: String,
    weather: Option<WeatherBadge>,
    battery: Option<(u8, bool)>,
    media: MediaInfo,
    media_at: Instant,
    lyrics: LyricsSnapshot,
    lyrics_track_key: String,
    fprint_hint: Option<String>,
    fprint_busy: bool,
    day_key: String,

    password: String,
    all_selected: bool,
    checking: bool,
    failure: Option<String>,
    last_typed_at: Option<Instant>,
    shake_started: Option<Instant>,
    enter_started: Instant,
    unlock_started: Option<Instant>,
    power_out: Option<(String, Instant, bool)>,
    sparkle_t: f32,
    confirm_power: Option<(PowerConfirm, Instant)>,
}

impl LockApp {
    fn boot() -> (Self, Task<Message>) {
        let username = current_username();
        let (palette, status, cfg_lock_style) = fetch_daemon_state();
        let lock_style = CLI_LOCK_STYLE
            .get()
            .copied()
            .flatten()
            .unwrap_or(cfg_lock_style);
        let wallpaper = detect_wallpaper_path().map(image::Handle::from_path);
        let avatar = detect_avatar_path().and_then(|p| load_circular_avatar(&p));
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

        let mut app = Self {
            username: username.clone(),
            palette,
            lock_style,
            wallpaper,
            avatar,
            clock,
            locked_since,
            weather,
            battery,
            media,
            media_at: Instant::now(),
            lyrics: LyricsSnapshot::default(),
            lyrics_track_key: String::new(),
            fprint_hint: None,
            fprint_busy: false,
            day_key: local_day_key(),
            password: String::new(),
            all_selected: false,
            checking: false,
            failure: None,
            last_typed_at: None,
            shake_started: None,
            enter_started: Instant::now(),
            unlock_started: None,
            power_out: None,
            sparkle_t: 0.0,
            confirm_power: None,
        };

        let mut init_tasks = Vec::new();
        if app.media.present {
            init_tasks.push(app.maybe_fetch_lyrics());
        }
        // Optional non-blocking fprintd fingerprint watcher (silently skips if unavailable/unenrolled)
        let fp_user = username;
        init_tasks.push(Task::perform(
            async move {
                tokio::task::spawn_blocking(move || probe_and_verify_fprintd(&fp_user))
                    .await
                    .unwrap_or(FprintOutcome::Unavailable)
            },
            |out| match out {
                FprintOutcome::Matched => Message::FprintMatched,
                FprintOutcome::Status(s) => Message::FprintStatus(Some(s)),
                FprintOutcome::Unavailable => Message::FprintStatus(None),
            },
        ));
        (app, Task::batch(init_tasks))
    }

    fn current_pos_ms(&self) -> i64 {
        let drift = if self.media.playing {
            self.media_at.elapsed().as_millis().min(4500) as i64
        } else {
            0
        };
        (self.media.pos_ms + drift + i64::from(self.lyrics.offset_ms)).max(0)
    }

    fn maybe_fetch_lyrics(&mut self) -> Task<Message> {
        if !self.media.present || self.media.title.trim().is_empty() {
            self.lyrics_track_key.clear();
            self.lyrics = LyricsSnapshot::default();
            return Task::none();
        }
        let key = format!("{}||{}", self.media.artist.trim(), self.media.title.trim());
        if key == self.lyrics_track_key {
            return Task::none();
        }
        self.lyrics_track_key = key;
        let artist = self.media.artist.clone();
        let title = self.media.title.clone();
        let duration_secs = self.media.len_secs;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    match send_rpc_timeout(
                        &Request::LyricsFetch {
                            artist,
                            title,
                            album: String::new(),
                            duration_secs,
                            force: false,
                        },
                        Duration::from_secs(4),
                    ) {
                        Some(Response::Lyrics(snap)) => snap,
                        _ => LyricsSnapshot::default(),
                    }
                })
                .await
                .unwrap_or_default()
            },
            Message::LyricsLoaded,
        )
    }

    fn has_fast_anim(&self) -> bool {
        if self.checking || self.unlock_started.is_some() || self.power_out.is_some() {
            return true;
        }
        if self.enter_started.elapsed() < Duration::from_millis(460) {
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

    fn enter_progress(&self) -> f32 {
        let t = (self.enter_started.elapsed().as_secs_f32() / 0.38).clamp(0.0, 1.0);
        let inv = 1.0 - t;
        1.0 - inv * inv * inv
    }

    fn unlock_progress(&self) -> f32 {
        let Some(t0) = self.unlock_started else {
            return 0.0;
        };
        (t0.elapsed().as_secs_f32() / 0.28).clamp(0.0, 1.0)
    }

    fn power_out_progress(&self) -> Option<(&str, f32)> {
        let (arg, t0, _) = self.power_out.as_ref()?;
        let t = (t0.elapsed().as_secs_f32() / 0.32).clamp(0.0, 1.0);
        Some((arg.as_str(), t))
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
                let day_key = local_day_key();
                if self.day_key != day_key {
                    self.day_key = day_key;
                }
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
                if let Some(t0) = self.unlock_started
                    && t0.elapsed() >= Duration::from_millis(280)
                {
                    return Task::done(Message::UnLock);
                }
                if let Some((arg, t0, fired)) = &mut self.power_out {
                    let elapsed = t0.elapsed();
                    if !*fired && elapsed >= Duration::from_millis(320) {
                        *fired = true;
                        let _ = Command::new("systemctl").arg(arg.as_str()).spawn();
                    }
                    if arg == "suspend" && elapsed >= Duration::from_millis(1200) {
                        self.power_out = None;
                        self.enter_started = Instant::now();
                    }
                }
                Task::none()
            }
            Message::MediaPoll => {
                self.media = query_media();
                self.media_at = Instant::now();
                if let (_, Some(st), _) = fetch_daemon_state()
                    && st.power_supply.battery_capacity >= 0
                {
                    let charging = st.power_supply.ac_online
                        || st.power_supply.battery_status.eq_ignore_ascii_case("Charging");
                    self.battery = Some((st.power_supply.battery_capacity.min(100) as u8, charging));
                }
                self.maybe_fetch_lyrics()
            }
            Message::LyricsLoaded(snap) => {
                self.lyrics = snap;
                Task::none()
            }
            Message::FprintStatus(hint) => {
                self.fprint_hint = hint;
                self.fprint_busy = false;
                Task::none()
            }
            Message::FprintRetry => {
                if self.fprint_busy || self.checking {
                    return Task::none();
                }
                self.fprint_busy = true;
                let user = self.username.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || probe_and_verify_fprintd(&user))
                            .await
                            .unwrap_or(FprintOutcome::Unavailable)
                    },
                    |out| match out {
                        FprintOutcome::Matched => Message::FprintMatched,
                        FprintOutcome::Status(s) => Message::FprintStatus(Some(s)),
                        FprintOutcome::Unavailable => Message::FprintStatus(None),
                    },
                )
            }
            Message::FprintMatched => {
                self.fprint_busy = false;
                if self.checking || self.unlock_started.is_some() {
                    Task::none()
                } else {
                    self.checking = true;
                    self.unlock_started = Some(Instant::now());
                    Task::none()
                }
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
                    Ok(()) => {
                        self.unlock_started = Some(Instant::now());
                        Task::none()
                    }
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
                self.power_out = Some(("suspend".into(), Instant::now(), false));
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
                    self.power_out = Some((arg.into(), Instant::now(), false));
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
        let c = LockPalette::from_theme(&self.palette);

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
                            .add_stop(0.0, mix_color(c.surface, c.accent_cyan, 0.24))
                            .add_stop(0.6, c.surface)
                            .add_stop(1.0, mix_color(c.surface, c.accent_alt, 0.22)),
                    ))),
                    ..Default::default()
                })
                .into()
        };

        // 2. Scrim + soft drifting 4-pointed sparkles canvas (adapts cleanly to dark/darker/light/mono!)
        let scrim_canvas: Element<'_, Message> = Canvas::new(LockAtmosphere {
            primary: c.accent_mint,
            tertiary: c.accent_alt,
            surface: c.surface,
            is_dark: self.palette.is_dark,
            is_mono: self.palette.theme_preset.eq_ignore_ascii_case("mono"),
            phase: self.sparkle_t,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        // 3. Left Dark-Enamel Side Panel (SekaiPlate User Card + Glossy Now Playing + Power Deck)
        let avatar_inner: Element<'_, Message> = if let Some(handle) = &self.avatar {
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
            .style(move |_| container::Style {
                background: Some(Background::Color(c.chip_fill)),
                border: Border {
                    color: c.ring_white,
                    width: 2.2,
                    radius: 28.0.into(),
                },
                ..Default::default()
            })
            .into()
        } else {
            container(
                text("\u{E7FD}")
                    .font(MS_FONT)
                    .size(28)
                    .color(c.accent_mint),
            )
            .width(56)
            .height(56)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.chip_fill)),
                border: Border {
                    color: c.ring_white,
                    width: 2.2,
                    radius: 28.0.into(),
                },
                ..Default::default()
            })
            .into()
        };

        let avatar_badge = container(avatar_inner)
            .padding(1.8)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.4,
                    radius: 30.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 2.5),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let session_tag = container(
            row![
                diamond_badge(7.0, c.accent_mint, c.line),
                text("LOCKED")
                    .font(BOLD_FONT)
                    .size(10)
                    .color(c.ink),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([3, 9])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.chip_fill)),
            border: Border {
                color: c.ring_white,
                width: 1.2,
                radius: 10.0.into(),
            },
            ..Default::default()
        });

        let preset_tag = container(
            text(self.palette.theme_preset.to_ascii_uppercase())
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.on_accent),
        )
        .padding([3, 8])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.24,
                ..c.ring_white
            })),
            border: Border {
                color: Color {
                    a: 0.52,
                    ..c.on_accent
                },
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Default::default()
        });

        let crest_stamp = container(diamond_badge(15.0, c.accent_mint, c.line))
            .width(34)
            .height(34)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.chip_fill)),
                border: Border {
                    color: c.ring_white,
                    width: 1.6,
                    radius: 11.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let user_tab = sekai_plate(
            container(
                row![
                    avatar_badge,
                    column![
                        text(truncate_chars(&self.username, 16))
                            .font(BOLD_FONT)
                            .size(22)
                            .color(c.on_accent),
                        row![session_tag, preset_tag]
                            .spacing(6)
                            .align_y(Alignment::Center),
                    ]
                    .align_x(Alignment::Start)
                    .spacing(5)
                    .width(Length::Fill),
                    crest_stamp,
                ]
                .align_y(Alignment::Center)
                .spacing(12),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([8, 14])
            .align_y(Alignment::Center)
            .into(),
            96.0,
            c.accent_mint,
            c.accent_cyan,
            18.0,
            c,
        );

        let mut side_col = column![user_tab].spacing(12);

        if self.media.present {
            side_col = side_col.push(dotted_rule(Color {
                a: 0.45,
                ..c.surface_divider
            }));
            let play_glyph = if self.media.playing { "\u{E034}" } else { "\u{E037}" };
            let media_btn_inner = button(
                container(text(play_glyph).font(MS_FONT).size(20).color(c.on_accent))
                    .width(36)
                    .height(36)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .on_press(Message::MediaToggle)
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if hover {
                        mix_color(c.accent_mint, Color::WHITE, 0.16)
                    } else {
                        c.accent_mint
                    })),
                    border: Border {
                        color: c.ring_white,
                        width: 1.8,
                        radius: 18.0.into(),
                    },
                    ..Default::default()
                }
            });

            let media_btn = container(media_btn_inner)
                .padding(1.6)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.line)),
                    border: Border {
                        color: c.line,
                        width: 1.2,
                        radius: 20.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });

            let artist_str = if self.media.artist.is_empty() {
                "Now playing".to_string()
            } else {
                truncate_chars(&self.media.artist, 26)
            };
            let title_str = truncate_chars(&self.media.title, 24);

            let media_tile = container(
                row![
                    media_btn,
                    column![
                        text(title_str).font(BOLD_FONT).size(14).color(c.ink),
                        text(artist_str)
                            .font(MED_FONT)
                            .size(12)
                            .color(c.ink_sub),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .align_y(Alignment::Center)
                .spacing(12),
            )
            .width(Length::Fill)
            .padding([10, 12])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_tile)),
                border: Border {
                    color: c.surface_divider,
                    width: 1.2,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

            side_col = side_col.push(media_tile);

            if let Some(lyric_line) = active_lock_lyric_line(&self.lyrics.lines, self.current_pos_ms()) {
                let pos = self.current_pos_ms();
                let lyr_body: Element<'_, Message> = if !lyric_line.words.is_empty() {
                    let mut wr = row![].spacing(0).align_y(Alignment::Center);
                    let mut used = 0usize;
                    for w in &lyric_line.words {
                        if used >= 34 {
                            break;
                        }
                        used += w.text.chars().count();
                        let col = if pos >= w.end_ms as i64 {
                            c.accent_mint
                        } else if pos >= w.start_ms as i64 {
                            c.yellow
                        } else {
                            Color { a: 0.50, ..c.ink }
                        };
                        wr = wr.push(text(w.text.as_str()).font(BOLD_FONT).size(11.5).color(col));
                    }
                    wr.into()
                } else {
                    text(truncate_chars(&lyric_line.text, 34))
                        .font(BOLD_FONT)
                        .size(11.5)
                        .color(c.ink)
                        .into()
                };
                let lyr_pill = container(
                    row![
                        text("\u{E05F}").font(MS_FONT).size(14).color(c.accent_mint),
                        lyr_body,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 11])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.chip_fill)),
                    border: Border {
                        color: c.accent_mint,
                        width: 1.2,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                });
                side_col = side_col.push(lyr_pill);
            }
        }

        // Lock-safe power row inside side panel
        side_col = side_col.push(dotted_rule(Color {
            a: 0.45,
            ..c.surface_divider
        }));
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
            c,
            Message::PowerSleep,
        );
        let reboot_btn = lock_power_btn(
            "\u{E5D5}",
            if confirm_reboot { "Confirm" } else { "Reboot" },
            confirm_reboot,
            c,
            Message::PowerClick(PowerConfirm::Reboot),
        );
        let off_btn = lock_power_btn(
            "\u{E8AC}",
            if confirm_poweroff { "Confirm" } else { "Power" },
            confirm_poweroff,
            c,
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
                background: Some(Background::Color(Color {
                    a: 0.94,
                    ..c.surface
                })),
                border: Border {
                    color: c.ring_white,
                    width: 2.2,
                    radius: 22.0.into(),
                },
                ..Default::default()
            });

        let sidebar = container(sidebar_inner)
            .width(346)
            .padding(2.2)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.8,
                    radius: 24.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        // 4. Title Block (Double-Outlined Date Pill + Weather Pill + StickerText Clock)
        let date_band = enamel_pill(
            row![
                diamond_badge(10.0, c.accent_mint, c.line),
                text(&self.clock.date_long)
                    .font(BOLD_FONT)
                    .size(21)
                    .color(c.ink),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
            Color {
                a: 0.92,
                ..c.chip_fill
            },
            [9, 20],
            c,
        );

        let mut date_row = row![date_band].spacing(12).align_y(Alignment::Center);
        if let Some(w) = &self.weather {
            let icon = weather_glyph(&w.kind);
            let weather_pill = enamel_pill(
                row![
                    text(icon).font(MS_FONT).size(20).color(c.accent_mint),
                    text(format!("{}  ·  {}", w.temp, w.label))
                        .font(BOLD_FONT)
                        .size(16)
                        .color(c.ink),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
                Color {
                    a: 0.92,
                    ..c.chip_fill
                },
                [9, 18],
                c,
            );
            date_row = date_row.push(weather_pill);
        }

        let clock_block: Element<'_, Message> = Canvas::new(OutlinedClockCanvas {
            value: self.clock.hhmm.clone(),
            fill_col: mix_color(c.number_fill, c.accent_cyan, 0.12),
            ring_col: c.ring_white,
            outline_col: c.line,
            shadow_col: Color {
                a: 0.88,
                ..c.line_shadow
            },
        })
        .width(540.0)
        .height(190.0)
        .into();

        // 5. Top-Right Double-Outlined Battery Capsule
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
                c.coral
            } else if charging {
                c.accent_mint
            } else {
                c.ink
            };
            enamel_pill(
                row![
                    text(icon).font(MS_FONT).size(21).color(bat_col),
                    text(format!("{pct}%"))
                        .font(BOLD_FONT)
                        .size(18)
                        .color(c.ink),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
                Color {
                    a: 0.92,
                    ..c.chip_fill
                },
                [9, 18],
                c,
            )
        } else {
            Space::new().width(0).height(0).into()
        };

        // 6. Bottom-Left Double-Outlined Locked Since Capsule
        let locked_pill = enamel_pill(
            row![
                text("\u{E897}").font(MS_FONT).size(18).color(c.accent_mint),
                text(format!("Locked since {}", self.locked_since))
                    .font(BOLD_FONT)
                    .size(15)
                    .color(c.ink),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            Color {
                a: 0.92,
                ..c.chip_fill
            },
            [10, 18],
            c,
        );

        // 7. Bottom-Right Dark-Enamel Password Deck & SekaiPlate Unlock Button
        let dot_colors = [
            c.accent_mint,
            c.accent_cyan,
            c.accent_alt,
            c.pink,
            c.yellow,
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
                    "Authenticating..."
                } else {
                    "Type password..."
                })
                .font(MED_FONT)
                .size(14)
                .color(c.ink_sub),
            );
        } else {
            for idx in 0..shown {
                let color_idx = (char_count - shown + idx) % dot_colors.len();
                let dc = dot_colors[color_idx];
                let d_size = if idx + 1 == shown {
                    (16.0 * newest_pop).min(21.0)
                } else {
                    16.0
                };
                let dot_alpha = if self.checking { 0.45 } else { 1.0 };
                dots_row = dots_row.push(
                    container(Space::new().width(d_size).height(d_size)).style(move |_| {
                        container::Style {
                            background: Some(Background::Color(Color { a: dot_alpha, ..dc })),
                            border: Border {
                                color: Color {
                                    a: 0.85 * dot_alpha,
                                    ..c.ring_white
                                },
                                width: 1.6,
                                radius: (d_size / 2.0).into(),
                            },
                            shadow: Shadow {
                                color: c.line_shadow,
                                offset: Vector::new(0.0, 1.5),
                                blur_radius: 0.0,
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
                        background: Some(Background::Color(Color {
                            a: 0.32,
                            ..c.accent_cyan
                        })),
                        border: Border {
                            color: c.ring_white,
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
            .height(44)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.chip_fill)),
                border: Border {
                    color: c.surface_divider,
                    width: 1.3,
                    radius: 22.0.into(),
                },
                ..Default::default()
            });

        let failed = self.failure.is_some();
        let pw_header = row![
            diamond_badge(
                9.0,
                if failed { c.coral } else { c.accent_mint },
                c.line,
            ),
            text(if self.checking {
                "CHECKING..."
            } else {
                "PASSWORD"
            })
            .font(BOLD_FONT)
            .size(14)
            .color(if failed { c.coral } else { c.ink }),
            Space::new().width(Length::Fill),
            text(if shown > 0 { "ESC clear" } else { "PAM lock" })
                .font(MED_FONT)
                .size(11)
                .color(c.ink_sub),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let pw_inner = container(column![pw_header, pw_well].spacing(9))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([12, 18])
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.95,
                    ..c.surface
                })),
                border: Border {
                    color: if failed { c.coral } else { c.ring_white },
                    width: if failed { 2.8 } else { 2.2 },
                    radius: 24.0.into(),
                },
                ..Default::default()
            });

        let pw_pill = container(pw_inner)
            .width(446)
            .height(104)
            .padding(2.2)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.8,
                    radius: 26.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 5.5),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let shake_x = self.shake_offset_x();
        let pw_shifted = float(pw_pill).translate(move |_, _| Vector::new(shake_x, 0.0));

        let mut pw_stack = column![].spacing(10).align_x(Alignment::Start);
        if let Some(err) = &self.failure {
            let bubble_inner = container(
                row![
                    text("\u{E002}").font(MS_FONT).size(17).color(c.on_accent),
                    text(err).font(BOLD_FONT).size(14).color(c.on_accent),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([7, 15])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.coral)),
                border: Border {
                    color: c.ring_white,
                    width: 1.8,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });
            let bubble = container(bubble_inner)
                .padding(1.8)
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.line)),
                    border: Border {
                        color: c.line,
                        width: 1.4,
                        radius: 16.0.into(),
                    },
                    shadow: Shadow {
                        color: c.line_shadow,
                        offset: Vector::new(0.0, 3.5),
                        blur_radius: 0.0,
                    },
                    ..Default::default()
                });
            pw_stack = pw_stack.push(container(bubble).padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 16.0,
            }));
        }
        pw_stack = pw_stack.push(pw_shifted);

        // Unlock SekaiPlate button
        let enter_tag = container(text("ENTER").font(BOLD_FONT).size(11).color(c.ink))
            .padding([3, 9])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.chip_fill)),
                border: Border {
                    color: c.ring_white,
                    width: 1.3,
                    radius: 9.0.into(),
                },
                ..Default::default()
            });

        let unlock_well = container(
            text(if self.checking { "\u{E9D0}" } else { "\u{E5C8}" })
                .font(MS_FONT)
                .size(24)
                .color(c.accent_mint),
        )
        .width(Length::Fill)
        .height(42)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.chip_fill)),
            border: Border {
                color: c.ring_white,
                width: 1.5,
                radius: 21.0.into(),
            },
            ..Default::default()
        });

        let unlock_inner = button(
            column![
                row![
                    enter_tag,
                    text("Unlock").font(BOLD_FONT).size(21).color(c.on_accent),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
                unlock_well,
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([11, 18])
        .on_press(Message::Submit)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered);
            let top = if hover {
                mix_color(c.accent_mint, Color::WHITE, 0.14)
            } else {
                c.accent_mint
            };
            let bot = if hover {
                mix_color(c.accent_cyan, Color::WHITE, 0.12)
            } else {
                c.accent_cyan
            };
            button::Style {
                background: Some(Background::Gradient(Gradient::Linear(
                    iced::gradient::Linear::new(Radians(std::f32::consts::PI))
                        .add_stop(0.0, top)
                        .add_stop(1.0, bot),
                ))),
                border: Border {
                    color: c.ring_white,
                    width: 2.2,
                    radius: 24.0.into(),
                },
                ..Default::default()
            }
        });

        let unlock_btn = container(unlock_inner)
            .width(248)
            .height(104)
            .padding(2.2)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.8,
                    radius: 26.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 5.5),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

        let controls_row = row![pw_stack, unlock_btn]
            .spacing(16)
            .align_y(Alignment::End);

        let mut bottom_left = row![locked_pill].spacing(10).align_y(Alignment::Center);
        if let Some(fp) = &self.fprint_hint {
            let retry_btn = button(
                row![
                    text("\u{E5D5}").font(MS_FONT).size(13).color(c.on_accent),
                    text("Retry").font(BOLD_FONT).size(11).color(c.on_accent),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .on_press(Message::FprintRetry)
            .padding([4, 10])
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered);
                let top = if hover {
                    mix_color(c.accent_cyan, Color::WHITE, 0.12)
                } else {
                    c.accent_cyan
                };
                let bot = if hover {
                    mix_color(c.accent_mint, Color::WHITE, 0.14)
                } else {
                    c.accent_mint
                };
                button::Style {
                    background: Some(Background::Gradient(Gradient::Linear(
                        iced::gradient::Linear::new(Radians(std::f32::consts::PI))
                            .add_stop(0.0, top)
                            .add_stop(1.0, bot),
                    ))),
                    border: Border {
                        color: c.ring_white,
                        width: 1.4,
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }
            });
            bottom_left = bottom_left.push(enamel_pill(
                row![
                    text("\u{E90D}").font(MS_FONT).size(18).color(c.accent_mint),
                    text(fp.as_str()).font(BOLD_FONT).size(13).color(c.ink),
                    retry_btn,
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
                Color {
                    a: 0.92,
                    ..c.chip_fill
                },
                [10, 16],
                c,
            ));
        }

        let bottom_area = row![
            bottom_left,
            Space::new().width(Length::Fill),
            controls_row,
        ]
        .align_y(Alignment::End)
        .width(Length::Fill);

        let foreground = if self.lock_style == LockStyle::Poster {
            let poster_mid = self.view_calendar_poster_center(c);
            let poster_top = row![
                date_row,
                Space::new().width(Length::Fill),
                top_right,
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill);

            container(
                column![
                    poster_top,
                    Space::new().height(Length::Fill),
                    poster_mid,
                    Space::new().height(Length::Fill),
                    bottom_area,
                ]
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([36, 56])
        } else {
            let title_col = column![date_row, clock_block].spacing(6);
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

            container(
                column![top_area, Space::new().height(Length::Fill), bottom_area]
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([40, 56])
        };

        let enter_k = self.enter_progress();
        let unlock_k = self.unlock_progress();
        let fg_dy = (1.0 - enter_k) * 26.0 - unlock_k * unlock_k * 34.0;
        let animated_foreground: Element<'_, Message> = if fg_dy.abs() > 0.15 {
            float(foreground)
                .translate(move |_, _| Vector::new(0.0, fg_dy))
                .into()
        } else {
            foreground.into()
        };

        let power_out_overlay = self.power_out_progress().map(|(arg, t)| (arg.to_string(), t));
        let transition_canvas: Element<'_, Message> = Canvas::new(LockTransitionOverlay {
            enter_k,
            unlock_k,
            power_out: power_out_overlay,
            c,
            bg: hex_color(&self.palette.bg),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        stack![backdrop, scrim_canvas, animated_foreground, transition_canvas]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// SekaiPop Calendar Poster Centerpiece: 3 framed editorial wallpaper panels + 4 chunky keycap
    /// clock digits + Mini Month Calendar Card + Live Media & Synced Lyrics!
    fn view_calendar_poster_center(&self, c: LockPalette) -> Element<'_, Message> {
        let digits: Vec<char> = self
            .clock
            .hhmm
            .chars()
            .filter(|ch| ch.is_ascii_digit())
            .take(4)
            .collect();
        let d = [
            digits.first().copied().unwrap_or('0'),
            digits.get(1).copied().unwrap_or('0'),
            digits.get(2).copied().unwrap_or('0'),
            digits.get(3).copied().unwrap_or('0'),
        ];

        let keycap = |ch: char, col: Color| {
            let top = mix_color(col, c.ring_white, 0.28);
            let sheen = container(Space::new().width(Length::Fill).height(3.0))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color { a: 0.45, ..c.ring_white })),
                    border: Border {
                        radius: 2.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            container(
                container(
                    column![
                        container(sheen).padding([0, 14]),
                        container(
                            text(ch.to_string())
                                .font(BOLD_FONT)
                                .size(64)
                                .color(c.on_accent),
                        )
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    ]
                    .padding(iced::Padding {
                        top: 6.0,
                        right: 0.0,
                        bottom: 4.0,
                        left: 0.0,
                    }),
                )
                .width(96)
                .height(114)
                .style(move |_| container::Style {
                    background: Some(Background::Gradient(Gradient::Linear(
                        iced::gradient::Linear::new(Radians(std::f32::consts::PI))
                            .add_stop(0.0, top)
                            .add_stop(1.0, col),
                    ))),
                    border: Border {
                        color: c.ring_white,
                        width: 2.6,
                        radius: 22.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .padding(2.4)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 2.0,
                    radius: 24.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            })
        };

        let colon = column![
            diamond_badge(13.0, c.accent_mint, c.line),
            diamond_badge(13.0, c.accent_cyan, c.line),
        ]
        .spacing(16)
        .align_x(Alignment::Center);

        let clock_row = row![
            keycap(d[0], c.accent_mint),
            keycap(d[1], c.accent_mint),
            colon,
            keycap(d[2], c.accent_cyan),
            keycap(d[3], c.accent_cyan),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        // 3 staggered editorial triptych wallpaper strips (Calendar Poster aesthetic)
        let mut strips = row![].spacing(14).align_y(Alignment::Center);
        for (idx, (strip_col, strip_h)) in [
            (c.accent_mint, 166.0_f32),
            (c.accent_cyan, 206.0_f32),
            (c.accent_alt, 166.0_f32),
        ]
        .into_iter()
        .enumerate()
        {
            let img_el: Element<'_, Message> = if let Some(h) = &self.wallpaper {
                let raw = image(h.clone())
                    .width(126)
                    .height(strip_h)
                    .content_fit(ContentFit::Cover);
                let tint = container(Space::new().width(126).height(strip_h)).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(Color {
                            a: if idx == 1 { 0.06 } else { 0.18 },
                            ..strip_col
                        })),
                        ..Default::default()
                    }
                });
                let sheen = container(Space::new().width(126).height(3.0)).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(Color { a: 0.45, ..c.ring_white })),
                        ..Default::default()
                    }
                });
                stack![raw, tint, sheen].into()
            } else {
                container(Space::new().width(126).height(strip_h))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(mix_color(c.surface, strip_col, 0.35))),
                        ..Default::default()
                    })
                    .into()
            };
            let frame_strip = container(
                container(img_el)
                    .width(126)
                    .height(strip_h)
                    .clip(true)
                    .style(move |_| container::Style {
                        border: Border {
                            color: if idx == 1 { c.ring_white } else { mix_color(c.ring_white, strip_col, 0.45) },
                            width: 2.2,
                            radius: 16.0.into(),
                        },
                        ..Default::default()
                    }),
            )
            .padding(2.4)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.line)),
                border: Border {
                    color: c.line,
                    width: 1.8,
                    radius: 18.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 5.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });
            strips = strips.push(frame_strip);
        }

        let mut left_poster = column![clock_row, strips]
            .spacing(18)
            .align_x(Alignment::Center);

        if self.media.present {
            let lyr_text = active_lock_lyric(&self.lyrics.lines, self.current_pos_ms())
                .map(|l| format!("♪  {}", truncate_chars(l, 52)))
                .unwrap_or_else(|| {
                    format!(
                        "{} · {}",
                        truncate_chars(&self.media.title, 28),
                        truncate_chars(&self.media.artist, 22)
                    )
                });
            left_poster = left_poster.push(enamel_pill(
                row![
                    text("\u{E05F}").font(MS_FONT).size(17).color(c.accent_mint),
                    text(lyr_text).font(BOLD_FONT).size(13.5).color(c.ink),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
                Color {
                    a: 0.92,
                    ..c.chip_fill
                },
                [8, 16],
                c,
            ));
        }

        // Right Poster Card: Mini Month Calendar Grid (today highlighted in mint!)
        let (month_lbl, cal_today, first_wd, days_in_month) = current_month_calendar();
        // Highlight the real current day from the cached local date key so the
        // poster stays correct across midnight rollovers between clock ticks.
        let today = self
            .day_key
            .rsplit_once('-')
            .and_then(|(_, d)| d.parse::<u32>().ok())
            .unwrap_or(cal_today);
        let month_hdr = container(
            row![
                diamond_badge(8.0, c.on_accent, Color::TRANSPARENT),
                text(month_lbl.to_ascii_uppercase())
                    .font(BOLD_FONT)
                    .size(13)
                    .color(c.on_accent),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([7, 12])
        .style(move |_| container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                iced::gradient::Linear::new(Radians(std::f32::consts::PI))
                    .add_stop(0.0, c.accent_mint)
                    .add_stop(1.0, c.accent_cyan),
            ))),
            border: Border {
                color: c.line,
                width: 1.6,
                radius: 12.0.into(),
            },
            ..Default::default()
        });

        let mut cal_col = column![month_hdr].spacing(8);

        let mut hdr = row![].spacing(4);
        for (wi, d_lbl) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].into_iter().enumerate() {
            let wd_col = match wi {
                5 => c.accent_alt,
                6 => c.coral,
                _ => c.ink_sub,
            };
            hdr = hdr.push(
                container(text(d_lbl).font(BOLD_FONT).size(10.5).color(wd_col))
                    .width(34)
                    .align_x(Alignment::Center),
            );
        }
        cal_col = cal_col.push(hdr);
        cal_col = cal_col.push(dotted_rule(c.surface_divider));

        let mut cells: Vec<Option<u32>> = vec![None; first_wd];
        for day in 1..=days_in_month {
            cells.push(Some(day));
        }
        while !cells.len().is_multiple_of(7) {
            cells.push(None);
        }
        for week in cells.chunks(7) {
            let mut wr = row![].spacing(4);
            for cell in week {
                if let Some(day) = cell {
                    let is_today = *day == today;
                    let day_text = text(day.to_string())
                        .font(BOLD_FONT)
                        .size(12)
                        .color(if is_today { c.on_accent } else { c.ink });
                    wr = wr.push(if is_today {
                        // Sticker stamp: hard offset shadow + c.line outer border,
                        // with a c.ring_white inner ring around the mint chip.
                        container(
                            container(day_text)
                                .padding([1, 6])
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(c.accent_mint)),
                                    border: Border {
                                        color: c.ring_white,
                                        width: 1.6,
                                        radius: 8.0.into(),
                                    },
                                    ..Default::default()
                                }),
                        )
                        .width(34)
                        .height(30)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.line)),
                            border: Border {
                                color: c.line,
                                width: 1.6,
                                radius: 9.5.into(),
                            },
                            shadow: Shadow {
                                color: c.line_shadow,
                                offset: Vector::new(0.0, 2.5),
                                blur_radius: 0.0,
                            },
                            ..Default::default()
                        })
                    } else {
                        container(day_text)
                            .width(34)
                            .height(30)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(move |_| container::Style::default())
                    });
                } else {
                    wr = wr.push(Space::new().width(34).height(30));
                }
            }
            cal_col = cal_col.push(wr);
        }

        let cal_card = container(
            container(cal_col)
                .padding(16)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color {
                        a: 0.94,
                        ..c.surface
                    })),
                    border: Border {
                        color: c.ring_white,
                        width: 2.2,
                        radius: 22.0.into(),
                    },
                    ..Default::default()
                }),
        )
        .padding(2.4)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.line)),
            border: Border {
                color: c.line,
                width: 1.8,
                radius: 24.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 6.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        });

        row![
            Space::new().width(Length::Fill),
            left_poster,
            Space::new().width(44),
            cal_card,
            Space::new().width(Length::Fill),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    }
}

#[derive(Debug, Clone, Copy)]
struct LockPalette {
    surface: Color,
    surface_tile: Color,
    surface_divider: Color,
    line: Color,
    line_shadow: Color,
    ring_white: Color,
    chip_fill: Color,
    accent_mint: Color,
    accent_cyan: Color,
    accent_alt: Color,
    ink: Color,
    ink_sub: Color,
    number_fill: Color,
    on_accent: Color,
    pink: Color,
    yellow: Color,
    coral: Color,
}

impl LockPalette {
    fn from_theme(p: &ThemePalette) -> Self {
        let deep = hex_color(&p.deep);
        let col_border = hex_color(&p.sticker_border);
        let primary = hex_color(&p.primary);
        let primary_cont = hex_color(&p.primary_cont);
        let light_accent = hex_color(&p.light_accent);
        let tertiary = hex_color(&p.tertiary);
        let fg = hex_color(&p.fg);
        let white = hex_color(&p.light_surface);
        let mono = p.theme_preset.eq_ignore_ascii_case("mono");
        let (pink, yellow, coral) = if mono {
            (
                Color::from_rgb8(218, 218, 218),
                Color::from_rgb8(232, 232, 232),
                Color::from_rgb8(178, 178, 178),
            )
        } else {
            (
                Color::from_rgb8(255, 146, 192),
                Color::from_rgb8(255, 224, 102),
                Color::from_rgb8(244, 108, 138),
            )
        };

        // Light mode: pale enamel card surfaces with sticker-border ink so text
        // keeps high contrast against the light background.
        if p.theme_mode == "light" {
            let surface = mix_color(white, light_accent, 0.05);
            let surface_tile = mix_color(white, light_accent, 0.14);
            let surface_divider = mix_color(white, col_border, 0.24);
            let line = mix_color(white, col_border, 0.72);
            return Self {
                surface,
                surface_tile,
                surface_divider,
                line,
                line_shadow: Color {
                    a: 0.34,
                    ..col_border
                },
                ring_white: white,
                chip_fill: mix_color(deep, col_border, 0.45),
                accent_mint: light_accent,
                accent_cyan: primary,
                accent_alt: tertiary,
                ink: col_border,
                ink_sub: Color { a: 0.70, ..col_border },
                number_fill: mix_color(deep, col_border, 0.30),
                on_accent: mix_color(deep, col_border, 0.35),
                pink,
                yellow,
                coral,
            };
        }

        // Darker mode: push all enamel surfaces toward pure black while keeping
        // mint/cyan accents readable and the sticker ring brighter than the face.
        if p.theme_mode == "darker" {
            let surface = mix_color(deep, Color::BLACK, 0.40);
            let surface_tile = mix_color(surface, primary_cont, 0.22);
            let surface_divider = mix_color(surface, light_accent, 0.24);
            return Self {
                surface,
                surface_tile,
                surface_divider,
                line: mix_color(col_border, Color::BLACK, 0.32),
                line_shadow: mix_color(deep, Color::BLACK, 0.72),
                ring_white: mix_color(surface, white, 0.48),
                chip_fill: mix_color(deep, Color::BLACK, 0.50),
                accent_mint: light_accent,
                accent_cyan: primary,
                accent_alt: tertiary,
                ink: fg,
                ink_sub: Color { a: 0.66, ..fg },
                number_fill: mix_color(deep, Color::BLACK, 0.55),
                on_accent: mix_color(deep, col_border, 0.30),
                pink,
                yellow,
                coral,
            };
        }

        // Default (dark) mode keeps the classic deep enamel recipe.
        let surface = mix_color(deep, primary_cont, 0.20);
        let surface_tile = mix_color(surface, primary_cont, 0.30);
        let surface_divider = mix_color(surface, light_accent, 0.28);
        let line_shadow = mix_color(deep, Color::BLACK, 0.48);
        let ring_white = mix_color(white, col_border, 0.04);
        let number_fill = mix_color(deep, Color::BLACK, 0.36);

        Self {
            surface,
            surface_tile,
            surface_divider,
            line: col_border,
            line_shadow,
            ring_white,
            chip_fill: mix_color(deep, col_border, 0.48),
            accent_mint: light_accent,
            accent_cyan: primary,
            accent_alt: tertiary,
            ink: fg,
            ink_sub: Color { a: 0.68, ..fg },
            number_fill,
            on_accent: mix_color(deep, col_border, 0.35),
            pink,
            yellow,
            coral,
        }
    }
}

fn enamel_pill<'a>(
    content: Element<'a, Message>,
    fill: Color,
    pad: [u16; 2],
    c: LockPalette,
) -> Element<'a, Message> {
    let inner = container(content).padding(pad).style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: c.ring_white,
            width: 1.8,
            radius: 22.0.into(),
        },
        ..Default::default()
    });
    container(inner)
        .padding(1.8)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.line)),
            border: Border {
                color: c.line,
                width: 1.5,
                radius: 24.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 4.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
}

fn diamond_badge<'a>(size: f32, fill: Color, outline: Color) -> Element<'a, Message> {
    Canvas::new(DiamondBadgeCanvas { fill, outline })
        .width(size)
        .height(size)
        .into()
}

struct DiamondBadgeCanvas {
    fill: Color,
    outline: Color,
}

impl canvas::Program<Message> for DiamondBadgeCanvas {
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
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let r = (bounds.width.min(bounds.height) * 0.5 - 1.0).max(1.5);
        let p = Path::new(|b| {
            b.move_to(Point::new(cx, cy - r));
            b.line_to(Point::new(cx + r, cy));
            b.line_to(Point::new(cx, cy + r));
            b.line_to(Point::new(cx - r, cy));
            b.close();
        });
        frame.fill(&p, self.fill);
        frame.stroke(&p, Stroke::default().with_width(1.2).with_color(self.outline));
        vec![frame.into_geometry()]
    }
}

fn sekai_plate<'a>(
    content: Element<'a, Message>,
    height: f32,
    color_top: Color,
    color_bot: Color,
    corner_r: f32,
    c: LockPalette,
) -> Element<'a, Message> {
    let bg_canvas: Element<'_, Message> = Canvas::new(SekaiPlateCanvas {
        color_top,
        color_bot,
        corner_r,
        dot_color: Color {
            a: 0.16,
            ..c.line
        },
        band_color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
        line: c.line,
        ring_white: c.ring_white,
        shadow: c.line_shadow,
    })
    .width(Length::Fill)
    .height(height)
    .into();

    let fg = container(content)
        .width(Length::Fill)
        .height(height)
        .padding(iced::Padding {
            top: 4.0,
            right: 4.0,
            bottom: 8.0,
            left: 4.0,
        });

    stack![bg_canvas, fg]
        .width(Length::Fill)
        .height(height)
        .into()
}

struct SekaiPlateCanvas {
    color_top: Color,
    color_bot: Color,
    corner_r: f32,
    dot_color: Color,
    band_color: Color,
    line: Color,
    ring_white: Color,
    shadow: Color,
}

impl canvas::Program<Message> for SekaiPlateCanvas {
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
        let w = bounds.width;
        let h = (bounds.height - 4.0).max(12.0);
        let r = self.corner_r.min(h * 0.45);

        frame.fill(
            &Path::rounded_rectangle(Point::new(0.0, 4.0), Size::new(w, h), r.into()),
            self.shadow,
        );
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into()),
            self.line,
        );
        let i1 = 2.0;
        let r1 = (r - i1).max(2.0);
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(i1, i1),
                Size::new((w - i1 * 2.0).max(1.0), (h - i1 * 2.0).max(1.0)),
                r1.into(),
            ),
            self.ring_white,
        );
        let i2 = 4.2;
        let fw = (w - i2 * 2.0).max(1.0);
        let fh = (h - i2 * 2.0).max(1.0);
        let r2 = (r - i2).max(2.0);
        let grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::new(0.0, i2), Point::new(0.0, i2 + fh))
                .add_stop(0.0, self.color_top)
                .add_stop(1.0, self.color_bot),
        );
        frame.fill(
            &Path::rounded_rectangle(Point::new(i2, i2), Size::new(fw, fh), r2.into()),
            grad,
        );

        // Hexagonal halftone DotField fading from top-left
        let spacing = 12.5;
        let diag = (fw * fw + fh * fh).sqrt() * 0.90;
        let mut row_i = 0usize;
        let mut y = i2 + spacing * 0.5;
        while y < i2 + fh - 2.0 {
            let off = if row_i % 2 == 1 { spacing * 0.5 } else { 0.0 };
            row_i += 1;
            let mut x = i2 + spacing * 0.5 + off;
            while x < i2 + fw - 2.0 {
                let dx = x - i2;
                let dy = y - i2;
                let t = 1.0 - (dx * dx + dy * dy).sqrt() / diag;
                if t > 0.08 {
                    let rad = 3.0 * t;
                    if rad >= 0.65 {
                        frame.fill(&Path::circle(Point::new(x, y), rad), self.dot_color);
                    }
                }
                x += spacing;
            }
            y += spacing * 0.866;
        }

        // Signature two slanted stage-light glossy bands
        let skew = fh * 0.22;
        let max_x = i2 + fw - 3.0;
        for (bx, bw) in [(i2 + fw * 0.44, 38.0_f32), (i2 + fw * 0.44 + 48.0, 16.0_f32)] {
            let x_tl = (bx + skew).min(max_x);
            let x_tr = (bx + bw + skew).min(max_x);
            let x_br = (bx + bw).min(max_x);
            let x_bl = bx.min(max_x);
            if x_tr > x_tl + 1.0 && x_br > x_bl + 1.0 {
                let band = Path::new(|b| {
                    b.move_to(Point::new(x_tl, i2));
                    b.line_to(Point::new(x_tr, i2));
                    b.line_to(Point::new(x_br, i2 + fh));
                    b.line_to(Point::new(x_bl, i2 + fh));
                    b.close();
                });
                frame.fill(&band, self.band_color);
            }
        }

        vec![frame.into_geometry()]
    }
}

fn lock_power_btn<'a>(
    glyph: &'a str,
    label: &'a str,
    armed: bool,
    c: LockPalette,
    msg: Message,
) -> Element<'a, Message> {
    let inner = button(
        row![
            text(glyph)
                .font(MS_FONT)
                .size(16)
                .color(if armed { c.on_accent } else { c.accent_mint }),
            text(label)
                .font(BOLD_FONT)
                .size(12)
                .color(if armed { c.on_accent } else { c.ink }),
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
            c.coral
        } else if hover {
            mix_color(c.chip_fill, c.accent_cyan, 0.22)
        } else {
            c.chip_fill
        };
        button::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: if armed || hover {
                    c.ring_white
                } else {
                    Color {
                        a: 0.45,
                        ..c.ring_white
                    }
                },
                width: 1.5,
                radius: 13.0.into(),
            },
            ..Default::default()
        }
    });

    container(inner)
        .width(Length::Fill)
        .padding(1.4)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.line)),
            border: Border {
                color: c.line,
                width: 1.2,
                radius: 14.5.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 2.5),
                blur_radius: 0.0,
            },
            ..Default::default()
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

struct OutlinedClockCanvas {
    value: String,
    fill_col: Color,
    ring_col: Color,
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
        let base_x = 14.0;
        let base_y = bounds.height * 0.5 - 3.0;
        let sz = 156.0;
        let ring_r = 4.5;
        let outline_r = 9.2;

        let stamp = |frame: &mut canvas::Frame, cx: f32, cy: f32, rad: f32, steps: usize, col: Color| {
            for i in 0..steps {
                let a = (i as f32) * std::f32::consts::TAU / (steps as f32);
                frame.fill_text(canvas::Text {
                    content: self.value.clone(),
                    position: Point::new(cx + a.cos() * rad, cy + a.sin() * rad),
                    color: col,
                    size: sz.into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Left.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }
        };

        // 1. Hard diagonal SekaiPop offset drop shadow
        stamp(&mut frame, base_x + 5.5, base_y + 8.5, outline_r, 10, self.shadow_col);
        // 2. Thick outer dark enamel rim
        stamp(&mut frame, base_x, base_y, outline_r, 16, self.outline_col);
        // 3. Crisp white inner sticker ring
        stamp(&mut frame, base_x, base_y, ring_r, 12, self.ring_col);
        // 4. Bold dark enamel sticker face
        frame.fill_text(canvas::Text {
            content: self.value.clone(),
            position: Point::new(base_x, base_y),
            color: self.fill_col,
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
    surface: Color,
    is_dark: bool,
    is_mono: bool,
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
        // Vertical readability scrim adapted for both Dark/Darker and Light themes
        let scrim = if self.is_dark {
            canvas::Gradient::Linear(
                canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, bounds.height))
                    .add_stop(0.0, Color::from_rgba(0.04, 0.05, 0.09, 0.48))
                    .add_stop(0.45, Color::from_rgba(0.04, 0.05, 0.09, 0.18))
                    .add_stop(1.0, Color::from_rgba(0.03, 0.04, 0.08, 0.68)),
            )
        } else {
            canvas::Gradient::Linear(
                canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, bounds.height))
                    .add_stop(0.0, Color { a: 0.36, ..self.surface })
                    .add_stop(0.45, Color { a: 0.10, ..self.surface })
                    .add_stop(1.0, Color { a: 0.46, ..self.surface }),
            )
        };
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
            let base = if self.is_mono {
                Color::from_rgb8(230, 230, 230)
            } else if i % 3 == 0 {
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

struct LockTransitionOverlay {
    enter_k: f32,
    unlock_k: f32,
    power_out: Option<(String, f32)>,
    c: LockPalette,
    bg: Color,
}

impl canvas::Program<Message> for LockTransitionOverlay {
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
        let w = bounds.width;
        let h = bounds.height;
        let cx = w * 0.5;
        let cy = h * 0.5;
        let diag = (w * w + h * h).sqrt() * 0.58;

        // 1. Entrance enamel sheen + subtle Sekai iris open
        if self.enter_k < 0.995 {
            let inv = (1.0 - self.enter_k).clamp(0.0, 1.0);
            frame.fill_rectangle(
                Point::ORIGIN,
                bounds.size(),
                Color {
                    a: inv * 0.72,
                    ..self.bg
                },
            );
            let r = (self.enter_k * diag * 1.15).max(8.0);
            frame.stroke(
                &Path::circle(Point::new(cx, cy), r),
                Stroke::default()
                    .with_color(Color {
                        a: inv * 0.85,
                        ..self.c.ring_white
                    })
                    .with_width(8.0 * inv + 1.5),
            );
        }

        // 2. Unlock expanding SekaiPop Iris reveal
        if self.unlock_k > 0.001 {
            let k = self.unlock_k.clamp(0.0, 1.0);
            let r = (k * diag * 1.25).max(8.0);
            let env = (1.0 - k * 0.85).clamp(0.0, 1.0);
            let circle = Path::circle(Point::new(cx, cy), r);
            frame.fill(
                &circle,
                Color {
                    a: env * 0.24,
                    ..self.c.accent_mint
                },
            );
            frame.stroke(
                &circle,
                Stroke::default()
                    .with_color(Color {
                        a: env,
                        ..self.c.ring_white
                    })
                    .with_width(14.0 * env + 2.0),
            );
            if r > 32.0 {
                frame.stroke(
                    &Path::circle(Point::new(cx, cy), r - 24.0),
                    Stroke::default()
                        .with_color(Color {
                            a: env * 0.85,
                            ..self.c.accent_cyan
                        })
                        .with_width(6.0 * env + 1.5),
                );
            }
        }

        // 3. Power-out dark-enamel curtain (hands off pixel-matched into Plymouth!)
        if let Some((arg, raw_t)) = &self.power_out {
            let k = (raw_t * raw_t * (3.0 - 2.0 * raw_t)).clamp(0.0, 1.0);
            frame.fill_rectangle(
                Point::ORIGIN,
                bounds.size(),
                Color { a: k, ..self.bg },
            );
            if k > 0.2 {
                let d_alpha = ((k - 0.2) / 0.8).clamp(0.0, 1.0);
                let dm = |r: f32| {
                    Path::new(|b| {
                        b.move_to(Point::new(cx, cy - 28.0 - r));
                        b.line_to(Point::new(cx + r, cy - 28.0));
                        b.line_to(Point::new(cx, cy - 28.0 + r));
                        b.line_to(Point::new(cx - r, cy - 28.0));
                        b.close();
                    })
                };
                frame.fill(&dm(38.0), Color { a: d_alpha, ..self.c.line });
                frame.fill(&dm(33.0), Color { a: d_alpha, ..self.c.ring_white });
                frame.fill(&dm(26.0), Color { a: d_alpha, ..self.c.accent_mint });
                frame.fill(&dm(10.0), Color { a: d_alpha, ..self.c.chip_fill });
                let lbl = match arg.as_str() {
                    "reboot" => "Restarting…",
                    "poweroff" => "Shutting down…",
                    _ => "Entering sleep…",
                };
                frame.fill_text(canvas::Text {
                    content: lbl.to_string(),
                    position: Point::new(cx, cy + 44.0),
                    color: Color { a: d_alpha, ..self.c.ink },
                    size: 19.0.into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }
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

fn fetch_daemon_state() -> (ThemePalette, Option<LaptopStatus>, LockStyle) {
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
    let style = send_rpc(&Request::ConfigGet)
        .and_then(|r| match r {
            Response::Config(cfg) => Some(LockStyle::from_str_lossy(&cfg.lock_style)),
            _ => None,
        })
        .unwrap_or(LockStyle::Gacha);
    (palette, status, style)
}

fn send_rpc(req: &Request) -> Option<Response> {
    send_rpc_timeout(req, Duration::from_millis(250))
}

fn send_rpc_timeout(req: &Request, timeout: Duration) -> Option<Response> {
    let mut stream = UnixStream::connect(daemon_socket_path()).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let line = serde_json::to_string(req).ok()?;
    stream.write_all(line.as_bytes()).ok()?;
    stream.write_all(b"\n").ok()?;
    stream.flush().ok()?;
    let mut resp_line = String::new();
    BufReader::new(stream).read_line(&mut resp_line).ok()?;
    serde_json::from_str(&resp_line).ok()
}

enum FprintOutcome {
    Unavailable,
    Status(String),
    Matched,
}

fn probe_and_verify_fprintd(user: &str) -> FprintOutcome {
    let Ok(list) = Command::new("fprintd-list").arg(user).output() else {
        return FprintOutcome::Unavailable;
    };
    if !list.status.success() {
        return FprintOutcome::Unavailable;
    }
    let out = String::from_utf8_lossy(&list.stdout);
    if !out.contains("Fingerprints for user") || out.contains("has no fingers enrolled") {
        return FprintOutcome::Unavailable;
    }
    let Ok(verify) = Command::new("fprintd-verify").arg(user).output() else {
        return FprintOutcome::Status("Fingerprint sensor error".into());
    };
    let vout = String::from_utf8_lossy(&verify.stdout);
    if verify.status.success() && vout.contains("verify-match") {
        FprintOutcome::Matched
    } else {
        FprintOutcome::Status("Fingerprint not matched — type password".into())
    }
}

fn active_lock_lyric_line(lines: &[LyricLine], pos_ms: i64) -> Option<&LyricLine> {
    if lines.is_empty() {
        return None;
    }
    let mut best: Option<&LyricLine> = None;
    for l in lines {
        if (l.time_ms as i64) <= pos_ms {
            best = Some(l);
        } else {
            break;
        }
    }
    best.filter(|l| !l.text.trim().is_empty())
}

fn active_lock_lyric(lines: &[LyricLine], pos_ms: i64) -> Option<&str> {
    active_lock_lyric_line(lines, pos_ms).map(|l| l.text.as_str())
}

fn local_day_key() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    format!(
        "{:04}-{:02}-{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday.max(1)
    )
}

fn current_month_calendar() -> (String, u32, usize, u32) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    let year = tm.tm_year + 1900;
    let month = (tm.tm_mon + 1) as u32;
    let today = tm.tm_mday.max(1) as u32;
    let months = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September",
        "October", "November", "December",
    ];
    let mname = months.get(tm.tm_mon as usize).copied().unwrap_or("Month");
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    };
    // Sakamoto's algorithm for day-of-week of day 1 (0=Sun..6=Sat -> convert to Mon=0..Sun=6)
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let yy = if month < 3 { year - 1 } else { year };
    let dow_sun0 = ((yy + yy / 4 - yy / 100 + yy / 400 + t[(month - 1) as usize] + 1) % 7) as usize;
    let first_wd_mon0 = (dow_sun0 + 6) % 7;
    (format!("{mname} {year}"), today, first_wd_mon0, days_in_month)
}

fn load_palette_fallback() -> ThemePalette {
    let home = std::env::var("HOME").unwrap_or_default();
    let p = PathBuf::from(&home).join(".cache/wibu-shell/matugen/colors.json");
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
    ThemePalette::default()
}

fn detect_wallpaper_path() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var("HOME").ok()?);
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache"));
    let skwd = cache.join("skwd-wall-v2/last-wallpaper.json");
    if let Ok(raw) = std::fs::read_to_string(&skwd)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(path) = v.get("path").and_then(|p| p.as_str())
    {
        let pb = PathBuf::from(path);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let wibu_last = cache.join("wibu-shell/last-wallpaper.txt");
    if let Ok(raw) = std::fs::read_to_string(&wibu_last) {
        let pb = PathBuf::from(raw.trim());
        if pb.is_file() {
            return Some(pb);
        }
    }
    for cand in [
        home.join("Pictures/Wallpapers/ibuki.jpg"),
        home.join("Pictures/Wallpapers/wallpaper.jpg"),
    ] {
        if cand.is_file() {
            return Some(cand);
        }
    }
    let wdir = home.join("Pictures/Wallpapers");
    if let Ok(rd) = std::fs::read_dir(&wdir) {
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let low = p.to_string_lossy().to_ascii_lowercase();
            if p.is_file()
                && (low.ends_with(".jpg")
                    || low.ends_with(".jpeg")
                    || low.ends_with(".png")
                    || low.ends_with(".webp"))
            {
                return Some(p);
            }
        }
    }
    None
}

fn detect_avatar_path() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var("HOME").ok()?);
    let dir = home.join(".local/share/wibu-shell");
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
    None
}

/// Center-crops, resizes cleanly to 120×120, and applies a smooth anti-aliased circular
/// alpha mask so Iced 0.14 renders a true circular avatar (never square corners!).
fn load_circular_avatar(path: &std::path::Path) -> Option<image::Handle> {
    let dyn_img = ::image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let (w, h) = (dyn_img.width(), dyn_img.height());
    let side = w.min(h).max(1);
    let x0 = (w.saturating_sub(side)) / 2;
    let y0 = (h.saturating_sub(side)) / 2;
    let cropped = dyn_img.crop_imm(x0, y0, side, side);
    let sz: u32 = 120;
    let mut rgba = cropped
        .resize_exact(sz, sz, ::image::imageops::FilterType::Lanczos3)
        .to_rgba8();

    let c = (sz as f32 - 1.0) * 0.5;
    let r = (sz as f32) * 0.5 - 0.8;
    let feather = 1.6_f32;
    for (x, y, px) in rgba.enumerate_pixels_mut() {
        let dx = x as f32 - c;
        let dy = y as f32 - c;
        let dist = (dx * dx + dy * dy).sqrt();
        let mask = if dist <= r - feather {
            1.0
        } else if dist >= r {
            0.0
        } else {
            let t = (r - dist) / feather;
            t * t * (3.0 - 2.0 * t)
        };
        px.0[3] = ((px.0[3] as f32) * mask).round().clamp(0.0, 255.0) as u8;
    }
    Some(image::Handle::from_rgba(sz, sz, rgba.into_raw()))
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
        .args([
            "metadata",
            "--format",
            "{{status}}\t{{title}}\t{{artist}}\t{{position}}\t{{mpris:length}}",
        ])
        .output();
    let Ok(out) = out else {
        return MediaInfo::default();
    };
    if !out.status.success() {
        return MediaInfo::default();
    }
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let parts: Vec<&str> = line.split('\t').collect();
    let status = parts.first().copied().unwrap_or_default().trim();
    let title = parts.get(1).copied().unwrap_or_default().trim().to_string();
    let artist = parts.get(2).copied().unwrap_or_default().trim().to_string();
    let pos_ms = parts
        .get(3)
        .and_then(|s| s.trim().parse::<i64>().ok())
        .map(|us| us / 1000)
        .unwrap_or(0);
    let len_secs = parts
        .get(4)
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|us| us / 1_000_000)
        .unwrap_or(0);
    if title.is_empty() {
        return MediaInfo::default();
    }
    MediaInfo {
        present: true,
        playing: status.eq_ignore_ascii_case("Playing"),
        title,
        artist,
        pos_ms,
        len_secs,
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
    if let (Some(rs), Some(gs), Some(bs)) = (s.get(0..2), s.get(2..4), s.get(4..6))
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(rs, 16),
            u8::from_str_radix(gs, 16),
            u8::from_str_radix(bs, 16),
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
    let mut count = 0usize;
    for ch in s.chars() {
        let cp = ch as u32;
        if (0xFE00..=0xFE0F).contains(&cp)
            || cp == 0x200D
            || (0x2600..=0x27BF).contains(&cp)
            || (0x1F000..=0x1FFFF).contains(&cp)
        {
            continue;
        }
        if count >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
        count += 1;
    }
    out.trim().to_string()
}

fn main() -> Result<(), iced_sessionlock::Error> {
    // Keep Optimus dGPU asleep & cut ~115 MB NVIDIA Vulkan RAM overhead on hybrid laptops.
    if std::env::var_os("WGPU_POWER_PREF").is_none() {
        unsafe {
            std::env::set_var("WGPU_POWER_PREF", "low");
        }
    }
    if std::env::var_os("VK_DRIVER_FILES").is_none()
        && std::env::var_os("VK_ICD_FILENAMES").is_none()
        && std::path::Path::new("/usr/share/vulkan/icd.d/intel_icd.json").exists()
        && std::path::Path::new("/usr/share/vulkan/icd.d/nvidia_icd.json").exists()
    {
        unsafe {
            std::env::set_var("VK_DRIVER_FILES", "/usr/share/vulkan/icd.d/intel_icd.json");
        }
    }
    if std::env::var_os("__EGL_VENDOR_LIBRARY_FILENAMES").is_none()
        && std::path::Path::new("/usr/share/glvnd/egl_vendor.d/50_mesa.json").exists()
        && std::path::Path::new("/usr/share/glvnd/egl_vendor.d/10_nvidia.json").exists()
    {
        unsafe {
            std::env::set_var(
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
            );
        }
    }
    let mut args = std::env::args().skip(1);
    let mut cli_style: Option<LockStyle> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("wibu-lock — Native Wayland ext-session-lock-v1 lockscreen for Wibu-Shell");
                println!("Usage: wibu-lock [--style gacha|poster] [--help | --version]");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("wibu-lock {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--style" => {
                let Some(val) = args.next() else {
                    eprintln!("--style requires `gacha` or `poster`.");
                    std::process::exit(2);
                };
                cli_style = Some(LockStyle::from_str_lossy(&val));
            }
            other => {
                eprintln!("Unknown option: {other}. Try `wibu-lock --help`.");
                std::process::exit(2);
            }
        }
    }
    let _ = CLI_LOCK_STYLE.set(cli_style);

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
            lock_style: LockStyle::Poster,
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
            media_at: Instant::now(),
            lyrics: LyricsSnapshot::default(),
            lyrics_track_key: String::new(),
            fprint_hint: None,
            fprint_busy: false,
            day_key: String::new(),
            password: String::new(),
            all_selected: false,
            checking: false,
            failure: Some("Wrong password".into()),
            last_typed_at: None,
            shake_started: None,
            enter_started: Instant::now() - Duration::from_secs(2),
            unlock_started: None,
            power_out: None,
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

        // Lock 2.0 helpers: style parsing, active lyric lookup, and calendar grid
        assert_eq!(LockStyle::from_str_lossy("poster"), LockStyle::Poster);
        assert_eq!(LockStyle::from_str_lossy("gacha"), LockStyle::Gacha);
        let lines = vec![
            LyricLine { time_ms: 1000, text: "First".into(), words: vec![] },
            LyricLine { time_ms: 4000, text: "Second".into(), words: vec![] },
        ];
        assert_eq!(active_lock_lyric(&lines, 2500), Some("First"));
        assert_eq!(active_lock_lyric(&lines, 5000), Some("Second"));
        let (_, today, wd, days) = current_month_calendar();
        assert!((1..=31).contains(&today));
        assert!(wd < 7);
        assert!((28..=31).contains(&days));
    }
}
