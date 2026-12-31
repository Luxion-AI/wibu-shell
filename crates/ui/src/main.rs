mod album_accent;
mod anim;
mod calc;
mod clipboard_studio;
mod color_picker;
mod config;
mod daemon_ui;
mod desktop_info;
mod desktop_widgets;
mod display_studio;
mod dock;
mod emoji_picker;
mod eq_pad;
mod eq_widget;
mod game_hud;
mod gamepad;
mod hub_screen;
mod ipc;
mod keybinds_studio;
mod launcher;
mod lyrics_hud;
mod mc_tablet;
mod notify;
mod omni;
mod phone_math;
mod phone_renderer;
mod phone_screen;
mod pocket_phone;
mod pocket_phone_render;
mod polkit;
mod power_screen;
mod ptero;
mod radial_wheel;
mod scratchpad;
mod screenshot;
mod sekai;
mod settings_studio;
mod spectrum;
mod sticker_ui;
mod sys_monitor;
mod theme;
mod transition_fx;
mod wall_stage;
mod wallpaper_studio;
mod welcome_tour;
mod window_switcher;

use config::{ActiveAppIcon, UiConfig, load_ui_config};
use desktop_info::{DesktopExtras, gather_extras, refresh_weather_cache_if_stale};
use hub_screen::{HubData, HubHit, HubPhoneState, HubTab};
use iced::keyboard;
use iced::widget::canvas;
use iced::{Color, Element, Subscription, Task};
use iced_layershell::application;
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use ipc::{fetch_all_sync, fetch_apps_sync, rpc, send_ui_ipc};
use launcher::{LauncherFilter, LauncherState};
use mc_tablet::{MC_LAYER_SZ, McMsg, McOutcome, McTabletState};
use phone_math::PhonePose;
use phone_renderer::PhoneUiEvent;
use phone_screen::PhoneHit;
use power_screen::PowerPhoneState;
use ptero::{Job, JobResult, StreamEvent, run_stream};
use std::process::Command;
use std::time::Duration;
use sticker_ui::{BarPopup, BarViewArgs, OsdState, PowerAction, ViewAction, view_bar, view_osd};
use wibu_proto::{
    AppEntry, AudioSnapshot, LaptopStatus, NiriSnapshot, NotificationSnapshot, Request,
    SystemControlSnapshot, ThemePalette,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum UiMode {
    Hub,
    Launcher,
    PowerMenu,
    McTablet,
    Dock,
    Bar,
    Osd { title: String, value: Option<u8> },
}

fn parse_args() -> UiMode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("launcher") => UiMode::Launcher,
        Some("osd") => {
            let title = args.get(1).cloned().unwrap_or_else(|| "Volume".into());
            let value = args.get(2).and_then(|v| v.parse::<u8>().ok());
            UiMode::Osd { title, value }
        }
        Some("powermenu") => UiMode::PowerMenu,
        Some("mc" | "mctablet" | "tablet") => UiMode::McTablet,
        Some("dock") => UiMode::Dock,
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
        UiMode::McTablet => Request::UiShow {
            panel: "mc".into(),
            title: None,
            value: None,
        },
        UiMode::Dock => Request::UiShow {
            panel: "dock".into(),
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
    // Prefer integrated GPU on dual-GPU Optimus laptops so the desktop shell never wakes
    // the discrete NVIDIA GPU or maps ~120 MB of NVIDIA Vulkan driver libraries into RAM.
    if std::env::var_os("WGPU_POWER_PREF").is_none() {
        // SAFETY: Called at startup before any threads or wgpu instances are spawned.
        unsafe { std::env::set_var("WGPU_POWER_PREF", "low") };
    }
    if std::env::var_os("VK_DRIVER_FILES").is_none()
        && std::env::var_os("VK_ICD_FILENAMES").is_none()
        && std::path::Path::new("/usr/share/vulkan/icd.d/intel_icd.json").is_file()
        && std::path::Path::new("/usr/share/vulkan/icd.d/nvidia_icd.json").is_file()
    {
        // SAFETY: Called at startup before any threads or wgpu instances are spawned.
        unsafe {
            std::env::set_var("VK_DRIVER_FILES", "/usr/share/vulkan/icd.d/intel_icd.json");
        }
    }
    if std::env::var_os("__EGL_VENDOR_LIBRARY_FILENAMES").is_none()
        && std::path::Path::new("/usr/share/glvnd/egl_vendor.d/50_mesa.json").is_file()
        && std::path::Path::new("/usr/share/glvnd/egl_vendor.d/10_nvidia.json").is_file()
    {
        // SAFETY: Called at startup before any threads or EGL loaders are initialized.
        unsafe {
            std::env::set_var(
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "/usr/share/glvnd/egl_vendor.d/50_mesa.json",
            );
        }
    }

    let arg1 = std::env::args().nth(1);
    if arg1.as_deref() == Some("serve") {
        return daemon_ui::run_serve();
    }
    if matches!(arg1.as_deref(), Some("-h" | "--help")) {
        println!(
            "wibu-ui {} — Native Wayland UI daemon & overlay shell for Wibu-Shell\n\
             Usage: wibu-ui [serve | launcher | panel | pocket [sub] | clipboard | wallpapers [wallhaven|themes] |\n\
                             lyrics | desktop [on|off|edit] | keybinds | emoji | settings | hud | powermenu |\n\
                             mc | dock | dock-files | dock-shelf | bar | screenshot | osd <title> [val]]",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if matches!(arg1.as_deref(), Some("-V" | "--version")) {
        println!("wibu-ui {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if let Some(panel) = arg1.as_deref()
        && matches!(
            panel,
            "screenshot"
                | "snip"
                | "region"
                | "pocket"
                | "pocketphone"
                | "wibuphone"
                | "clipboard"
                | "dock-clipboard"
                | "dock-timer"
                | "dock-files"
                | "dock-shelf"
                | "keybinds"
                | "cheatsheet"
                | "emoji"
                | "kaomoji"
                | "eqpad"
                | "eq-pad"
                | "transition"
                | "wallpapers"
                | "wallpaper"
                | "lyrics"
                | "lyric"
                | "desktop"
                | "desktop-edit"
                | "settings"
                | "config"
                | "hud"
                | "bar-media"
                | "bar-weather"
                | "bar-calendar"
                | "bar-battery"
                | "bar-resources"
                | "bar-notifications"
                | "bar-workspaces"
                | "bar-tray"
                | "bar-privacy"
                | "bar-updates"
                | "wheel"
                | "radial"
                | "quickwheel"
                | "stash"
                | "scratchpad"
        )
    {
        let sub = std::env::args().nth(2);
        let mapped = match panel {
            "snip" | "region" => "screenshot",
            "pocketphone" | "wibuphone" => "pocket",
            other => other,
        };
        if !send_ui_ipc(&Request::UiShow {
            panel: mapped.into(),
            title: sub,
            value: None,
        }) {
            eprintln!("wibu-ui {panel} requires `wibu-ui serve` (wibu-ui.service) to be running.");
        }
        return Ok(());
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
            size: Some((400, 176)),
            exclusive_zone: -1,
            anchor: Anchor::Top,
            margin: (0, 0, 0, 0),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            events_transparent: true,
        },
        UiMode::PowerMenu => LayerShellSettings {
            size: Some((1360, 1080)),
            exclusive_zone: -1,
            anchor: Anchor::empty(),
            margin: (0, 0, 0, 0),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
        UiMode::McTablet => LayerShellSettings {
            size: Some(MC_LAYER_SZ),
            exclusive_zone: -1,
            anchor: Anchor::Bottom,
            margin: (0, 0, 0, 0),
            layer: Layer::Overlay,
            keyboard_interactivity: KeyboardInteractivity::OnDemand,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
        UiMode::Dock => {
            eprintln!("wibu-ui dock requires `wibu-ui serve` (wibu-ui.service) to be running.");
            return Ok(());
        }
        UiMode::Bar => LayerShellSettings {
            size: Some((1896, 54)),
            exclusive_zone: 52,
            anchor: Anchor::Top | Anchor::Left | Anchor::Right,
            margin: (4, 12, 0, 12),
            layer: Layer::Top,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            events_transparent: false,
        },
        UiMode::Hub => LayerShellSettings {
            size: Some((920, 560)),
            exclusive_zone: -1,
            anchor: Anchor::Bottom | Anchor::Right,
            margin: (0, 12, 0, 0),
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
    palette: ThemePalette,
    laptop: LaptopStatus,
    niri: NiriSnapshot,
    audio: AudioSnapshot,
    sysctl: SystemControlSnapshot,
    extras: DesktopExtras,
    notifications: NotificationSnapshot,
    active_icon: ActiveAppIcon,
    bar_popup: BarPopup,
    launcher: LauncherState,
    hub: HubPhoneState,
    power: PowerPhoneState,
    mc: McTabletState,
    osd: OsdState,
    cache: canvas::Cache,
    eq_phase: f32,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Refresh,
    RefreshExtras,
    EqTick,
    WindowOpened,
    AnimTick(std::time::Instant),
    TickLauncher,
    DataLoaded(ThemePalette, LaptopStatus, NiriSnapshot),
    ExtrasLoaded(DesktopExtras),
    LauncherLoaded(Vec<AppEntry>),
    Action(ViewAction),
    PhoneUi(PhoneUiEvent),
    HubUi(PhoneUiEvent),
    PowerUi(PhoneUiEvent),
    Mc(McMsg),
    McStream(StreamEvent),
    McJobDone(JobResult),
    McTimerTick,
    IcedEvent(iced::Event),
    Close,
}

impl WibuApp {
    fn new(mode: UiMode) -> (Self, Task<Message>) {
        let ui_cfg: UiConfig = load_ui_config();
        let (palette, laptop, niri) = fetch_all_sync();
        let extras = DesktopExtras::default();
        let audio = AudioSnapshot::default();
        let sysctl = SystemControlSnapshot::default();
        let notifications = NotificationSnapshot::default();
        let flat = ui_cfg.depth_effect == "flat";
        let mut launcher = LauncherState::new(Vec::new(), &palette, flat);
        let hub_data = HubData {
            palette: &palette,
            laptop: &laptop,
            niri: &niri,
            extras: &extras,
            audio: &audio,
            sysctl: &sysctl,
            notifs: &notifications,
        };
        let mut hub = HubPhoneState::new(hub_data, flat);
        let mut power = PowerPhoneState::new(&palette, &laptop, flat);
        let mut mc = McTabletState::new(flat);
        let mut osd = OsdState::new();
        match &mode {
            UiMode::Launcher => launcher.start_open_animation(&palette, false),
            UiMode::Hub => hub.start_open_animation(hub_data, false),
            UiMode::PowerMenu => power.start_open_animation(&palette, &laptop, false),
            UiMode::McTablet => mc.start_open_animation(&palette, false),
            UiMode::Osd { title, value } => osd.trigger(title.clone(), *value, false, false),
            UiMode::Dock | UiMode::Bar => {}
        }
        let osd_ms = ui_cfg.osd_timeout_ms;
        let init_task = match mode {
            UiMode::Osd { .. } => {
                Task::perform(tokio::time::sleep(Duration::from_millis(osd_ms)), |_| Message::Close)
            }
            UiMode::Launcher => Task::perform(async { fetch_apps_sync() }, Message::LauncherLoaded),
            UiMode::McTablet => {
                let jobs = mc
                    .initial_jobs()
                    .into_iter()
                    .map(Self::spawn_mc_job)
                    .collect::<Vec<_>>();
                Task::batch(jobs)
            }
            UiMode::Bar | UiMode::Hub => Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        refresh_weather_cache_if_stale();
                        gather_extras()
                    })
                    .await
                    .unwrap_or_default()
                },
                Message::ExtrasLoaded,
            ),
            UiMode::PowerMenu | UiMode::Dock => Task::none(),
        };
        (
            Self {
                mode,
                palette,
                laptop,
                niri,
                audio,
                sysctl,
                extras,
                notifications,
                active_icon: ActiveAppIcon::None,
                bar_popup: BarPopup::None,
                launcher,
                hub,
                power,
                mc,
                osd,
                cache: canvas::Cache::default(),
                eq_phase: 0.0,
            },
            init_task,
        )
    }

    fn redraw_hub(&mut self) {
        self.hub.redraw(HubData {
            palette: &self.palette,
            laptop: &self.laptop,
            niri: &self.niri,
            extras: &self.extras,
            audio: &self.audio,
            sysctl: &self.sysctl,
            notifs: &self.notifications,
        });
    }

    fn spawn_mc_job(job: Job) -> Task<Message> {
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || job.run())
                    .await
                    .unwrap_or_else(|e| JobResult::Done(Err(e.to_string()), ptero::Refresh::None))
            },
            Message::McJobDone,
        )
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen().map(Message::IcedEvent);
        match self.mode {
            UiMode::Dock | UiMode::Bar => {
                let mut subs = vec![
                    events,
                    iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh),
                    iced::time::every(Duration::from_secs(3)).map(|_| Message::RefreshExtras),
                ];
                if self.extras.media_playing {
                    subs.push(iced::time::every(Duration::from_millis(125)).map(|_| Message::EqTick));
                }
                Subscription::batch(subs)
            }
            UiMode::Hub => {
                let mut subs = vec![
                    events,
                    iced::window::open_events().map(|_| Message::WindowOpened),
                    iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh),
                    iced::time::every(Duration::from_secs(3)).map(|_| Message::RefreshExtras),
                ];
                if self.hub.has_active_animation() {
                    subs.push(iced::window::frames().map(Message::AnimTick));
                }
                Subscription::batch(subs)
            }
            UiMode::PowerMenu => {
                let mut subs = vec![events, iced::window::open_events().map(|_| Message::WindowOpened)];
                if self.power.has_active_animation() {
                    subs.push(iced::window::frames().map(Message::AnimTick));
                }
                Subscription::batch(subs)
            }
            UiMode::McTablet => {
                let mut subs = vec![
                    events,
                    iced::window::open_events().map(|_| Message::WindowOpened),
                    Subscription::run(mc_ws_standalone),
                ];
                if self.mc.has_active_animation() {
                    subs.push(iced::window::frames().map(Message::AnimTick));
                }
                if self.mc.has_pending_timers() {
                    subs.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::McTimerTick));
                }
                Subscription::batch(subs)
            }
            UiMode::Osd { .. } => {
                let mut subs = vec![events, iced::window::open_events().map(|_| Message::WindowOpened)];
                if self.osd.has_active_animation() {
                    subs.push(iced::window::frames().map(Message::AnimTick));
                }
                Subscription::batch(subs)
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
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Refresh => Task::perform(async { fetch_all_sync() }, |(p, l, n)| {
                Message::DataLoaded(p, l, n)
            }),
            Message::RefreshExtras => Task::perform(
                async {
                    tokio::task::spawn_blocking(gather_extras)
                        .await
                        .unwrap_or_default()
                },
                Message::ExtrasLoaded,
            ),
            Message::EqTick => {
                self.eq_phase += 0.125;
                Task::none()
            }
            Message::WindowOpened => {
                let now = std::time::Instant::now();
                match self.mode {
                    UiMode::Launcher => self.launcher.notify_surface_ready(now),
                    UiMode::Hub => self.hub.notify_surface_ready(now),
                    UiMode::PowerMenu => self.power.notify_surface_ready(now),
                    UiMode::McTablet => self.mc.notify_surface_ready(now),
                    UiMode::Osd { .. } => self.osd.notify_surface_ready(now),
                    UiMode::Dock | UiMode::Bar => {}
                }
                Task::none()
            }
            Message::AnimTick(now) => {
                match self.mode {
                    UiMode::Launcher => {
                        let res = self.launcher.step_animations(now, &self.palette);
                        if res.changed_chassis {
                            self.cache.clear();
                        }
                        if res.finished_close {
                            std::process::exit(0);
                        }
                    }
                    UiMode::Hub => {
                        let (changed, finished) = self.hub.step_animations(now);
                        if changed {
                            self.cache.clear();
                        }
                        if finished {
                            std::process::exit(0);
                        }
                    }
                    UiMode::PowerMenu => {
                        let (changed, finished) = self.power.step_animations(now);
                        if changed {
                            self.cache.clear();
                        }
                        if finished {
                            std::process::exit(0);
                        }
                    }
                    UiMode::McTablet => {
                        let was_direct = self.mc.is_direct();
                        let (changed, finished) = self.mc.step_animations(now, &self.palette);
                        if changed {
                            self.cache.clear();
                        }
                        if finished {
                            std::process::exit(0);
                        }
                        if was_direct
                            && self.mc.is_flat_ready()
                            && self.mc.auto_scroll
                            && self.mc.tab == mc_tablet::McTab::Console
                        {
                            return McTabletState::scroll_console_to_bottom();
                        }
                    }
                    UiMode::Osd { .. } => {
                        let (changed, finished) = self.osd.step_animations(now);
                        if changed {
                            self.cache.clear();
                        }
                        if finished {
                            std::process::exit(0);
                        }
                    }
                    UiMode::Dock | UiMode::Bar => {}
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
                match self.mode {
                    UiMode::Launcher => self.launcher.redraw_screen(&self.palette),
                    UiMode::Hub => self.redraw_hub(),
                    UiMode::PowerMenu => self.power.redraw(&self.palette, &self.laptop),
                    UiMode::Osd { .. } => self.cache.clear(),
                    UiMode::McTablet | UiMode::Dock | UiMode::Bar => {}
                }
                Task::none()
            }
            Message::ExtrasLoaded(ex) => {
                self.extras = ex;
                if matches!(self.mode, UiMode::Hub) {
                    self.redraw_hub();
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
                    PhoneUiEvent::ClickOutside => {
                        self.launcher.start_close_animation();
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
                                execute_omni_standalone(&act);
                                self.launcher.start_close_animation();
                            }
                        }
                        PhoneHit::OmniRow(idx) => {
                            self.launcher.selected_idx = idx;
                            if let Some(act) = self.launcher.selected_omni_action() {
                                execute_omni_standalone(&act);
                                self.launcher.start_close_animation();
                            }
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
            Message::HubUi(ev) => match ev {
                PhoneUiEvent::HoverFace(face) => {
                    self.hub.handle_hover(
                        face,
                        HubData {
                            palette: &self.palette,
                            laptop: &self.laptop,
                            niri: &self.niri,
                            extras: &self.extras,
                            audio: &self.audio,
                            sysctl: &self.sysctl,
                            notifs: &self.notifications,
                        },
                    );
                    Task::none()
                }
                PhoneUiEvent::ScrollWheel(_) => Task::none(),
                PhoneUiEvent::ClickOutside => {
                    self.hub.start_close_animation();
                    Task::none()
                }
                PhoneUiEvent::DragFace(_) | PhoneUiEvent::Release => Task::none(),
                PhoneUiEvent::ClickFace(fx, fy) => {
                    let hit = self.hub.hit_test(
                        HubData {
                            palette: &self.palette,
                            laptop: &self.laptop,
                            niri: &self.niri,
                            extras: &self.extras,
                            audio: &self.audio,
                            sysctl: &self.sysctl,
                            notifs: &self.notifications,
                        },
                        fx,
                        fy,
                    );
                    match hit {
                        HubHit::SelectTab(t) => {
                            self.hub.set_tab(
                                t,
                                HubData {
                                    palette: &self.palette,
                                    laptop: &self.laptop,
                                    niri: &self.niri,
                                    extras: &self.extras,
                                    audio: &self.audio,
                                    sysctl: &self.sysctl,
                                    notifs: &self.notifications,
                                },
                            );
                            Task::none()
                        }
                        HubHit::OpenLauncher => self.update(Message::Action(ViewAction::OpenLauncher)),
                        HubHit::OpenPowerMenu => self.update(Message::Action(ViewAction::OpenPowerMenu)),
                        HubHit::PowerMode(m) => self.update(Message::Action(ViewAction::SetPowerMode(m))),
                        HubHit::FanMode(f) => self.update(Message::Action(ViewAction::SetFanMode(f))),
                        HubHit::SetBrightness(pct) => {
                            self.laptop.backlight.percent = i64::from(pct);
                            self.redraw_hub();
                            Task::perform(
                                async move {
                                    let _ = rpc(&Request::LaptopSetBrightness { percent: pct });
                                    fetch_all_sync()
                                },
                                |(p, l, n)| Message::DataLoaded(p, l, n),
                            )
                        }
                        HubHit::SetVolume(pct) => {
                            self.extras.volume_pct = pct;
                            self.extras.volume_muted = pct == 0;
                            self.redraw_hub();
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
                                Message::ExtrasLoaded,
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
                                Message::ExtrasLoaded,
                            )
                        }
                        HubHit::MediaToggle => self.update(Message::Action(ViewAction::MediaToggle)),
                        HubHit::RunCommand(cmd) => {
                            self.update(Message::Action(ViewAction::RunCommand(cmd)))
                        }
                        HubHit::KbdRgb(br, r, g, b) => {
                            self.update(Message::Action(ViewAction::SetKbdRgb(br, r, g, b)))
                        }
                        HubHit::ToggleFnLock => self.update(Message::Action(ViewAction::ToggleFnLock)),
                        HubHit::SetCharge(s, e) => {
                            self.update(Message::Action(ViewAction::SetCharge(s, e)))
                        }
                        HubHit::SetRapl(pl1, pl2) => {
                            self.update(Message::Action(ViewAction::SetRapl(pl1, pl2)))
                        }
                        HubHit::FocusWorkspace(id) => {
                            self.update(Message::Action(ViewAction::FocusWorkspace(id)))
                        }
                        HubHit::FocusWindow(id) => {
                            self.update(Message::Action(ViewAction::FocusWindow(id)))
                        }
                        _ => Task::none(),
                    }
                }
            },
            Message::PowerUi(ev) => match ev {
                PhoneUiEvent::HoverFace(face) => {
                    self.power.handle_hover(face, &self.palette, &self.laptop);
                    Task::none()
                }
                PhoneUiEvent::ScrollWheel(_) => Task::none(),
                PhoneUiEvent::ClickOutside => {
                    self.power.start_close_animation();
                    Task::none()
                }
                PhoneUiEvent::DragFace(_) | PhoneUiEvent::Release => Task::none(),
                PhoneUiEvent::ClickFace(fx, fy) => {
                    if let Some(idx) = PowerPhoneState::tile_at(fx, fy)
                        && let Some(act) =
                            self.power.trigger_index(idx, &self.palette, &self.laptop)
                    {
                        return self.update(Message::Action(ViewAction::Power(act)));
                    }
                    Task::none()
                }
            },
            Message::Action(act) => match act {
                ViewAction::Noop => Task::none(),
                ViewAction::CloseBarPopup => {
                    self.bar_popup = BarPopup::None;
                    Task::none()
                }
                ViewAction::SetPowerMode(m) => {
                    self.laptop.mode = m.clone();
                    self.redraw_hub();
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetMode { mode: m });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::SetFanMode(f) => {
                    self.laptop.fan_mode = f.clone();
                    self.redraw_hub();
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetFan { fan_mode: f });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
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
                            let _ = rpc(&Request::LaptopSetKbd { brightness, r, g, b });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::ToggleFnLock => {
                    let next = !self.laptop.keyboard.fn_lock;
                    self.laptop.keyboard.fn_lock = next;
                    self.redraw_hub();
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetFnLock { enabled: next });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
                    )
                }
                ViewAction::SetCharge(start, end) => {
                    self.laptop.battery.charge_start = start as i64;
                    self.laptop.battery.charge_end = end as i64;
                    self.redraw_hub();
                    Task::perform(
                        async move {
                            let _ = rpc(&Request::LaptopSetCharge { start, end });
                            fetch_all_sync()
                        },
                        |(p, l, n)| Message::DataLoaded(p, l, n),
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
                            let _ = rpc(&Request::LaptopSetPowerLimit { pl1_w, pl2_w });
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
                ViewAction::MediaToggle => {
                    self.extras.media_playing = !self.extras.media_playing;
                    self.redraw_hub();
                    Task::perform(
                        async {
                            tokio::task::spawn_blocking(|| {
                                let _ = Command::new("playerctl").arg("play-pause").status();
                                gather_extras()
                            })
                            .await
                            .unwrap_or_default()
                        },
                        Message::ExtrasLoaded,
                    )
                }
                ViewAction::MediaPrev => Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("playerctl").arg("previous").status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::ExtrasLoaded,
                ),
                ViewAction::MediaNext => Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            let _ = Command::new("playerctl").arg("next").status();
                            gather_extras()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::ExtrasLoaded,
                ),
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
                        Message::ExtrasLoaded,
                    )
                }
                ViewAction::CyclePowerMode => {
                    let next = match self.laptop.mode.as_str() {
                        "battery" => "balanced",
                        "balanced" => "performance",
                        _ => "battery",
                    }
                    .to_string();
                    self.update(Message::Action(ViewAction::SetPowerMode(next)))
                }
                ViewAction::ToggleBarPopup(next) => {
                    self.bar_popup = if self.bar_popup == next {
                        BarPopup::None
                    } else {
                        next
                    };
                    Task::none()
                }
                ViewAction::RunCommand(cmd) => {
                    run_desktop_cmd(cmd);
                    Task::none()
                }
                ViewAction::Power(p) => {
                    run_power_action(p);
                    self.power.start_close_animation();
                    Task::none()
                }
                ViewAction::OpenLauncher => {
                    let _ = Command::new("wibu-ui").arg("launcher").spawn();
                    Task::none()
                }
                ViewAction::OpenHub => {
                    let _ = Command::new("wibu-ui").spawn();
                    Task::none()
                }
                ViewAction::OpenHubNet
                | ViewAction::OpenWallpaperStudio
                | ViewAction::OpenSettings
                | ViewAction::CloseWindow(_)
                | ViewAction::AdjustVolume(_)
                | ViewAction::ToggleSpeakerMute
                | ViewAction::AdjustBrightness(_)
                | ViewAction::StepWorkspace(_) => Task::none(),
                ViewAction::OpenPowerMenu => {
                    let _ = Command::new("wibu-ui").arg("powermenu").spawn();
                    Task::none()
                }
                ViewAction::NotifyToggleDnd
                | ViewAction::NotifyClear
                | ViewAction::NotifyDismiss(_)
                | ViewAction::WeatherSetTab(_)
                | ViewAction::WeatherSetHourly(_)
                | ViewAction::WeatherRefresh
                | ViewAction::CalMonthDelta(_)
                | ViewAction::CalMonthReset
                | ViewAction::MediaSeek(_)
                | ViewAction::MediaCyclePlayer
                | ViewAction::MediaSelectPlayer(_)
                | ViewAction::MediaToggleEq
                | ViewAction::MediaSetEqTab(_)
                | ViewAction::MediaToggleBypass
                | ViewAction::MediaLoadPreset(_)
                | ViewAction::MediaSetBand(_, _, _)
                | ViewAction::MediaSetPreamp(_, _)
                | ViewAction::MediaApplyCurve(_)
                | ViewAction::MediaPresetSearch(_)
                | ViewAction::MediaPresetCategory(_)
                | ViewAction::MediaOpenEasyEffects
                | ViewAction::MediaToggleAutoEq
                | ViewAction::MediaBindAutoEqCurrent
                | ViewAction::MediaToggleLyrics
                | ViewAction::MediaLyricsRefresh
                | ViewAction::MediaLyricsNudge(_)
                | ViewAction::MediaToggleFloatingLyrics
                | ViewAction::MediaRecognizeSong
                | ViewAction::TrayActivate { .. }
                | ViewAction::TrayOpenMenu { .. }
                | ViewAction::TrayMenuClick { .. }
                | ViewAction::TrayMenuBack
                | ViewAction::TrayTogglePin(_)
                | ViewAction::UpdatesRefresh
                | ViewAction::UpdatesUpgrade
                | ViewAction::UpdatesSelfUpdate
                | ViewAction::SwitchKbLayout
                | ViewAction::OpenEqPad => Task::none(),
                ViewAction::Close => {
                    if matches!(self.mode, UiMode::PowerMenu) {
                        self.power.start_close_animation();
                        return Task::none();
                    }
                    std::process::exit(0)
                }
            },
            Message::Mc(msg) => {
                let out = self.mc.handle_msg(msg, &self.palette);
                self.cache.clear();
                match out {
                    McOutcome::None => Task::none(),
                    McOutcome::RunJob(j) => Self::spawn_mc_job(j),
                    McOutcome::RunJobs(js) => Task::batch(js.into_iter().map(Self::spawn_mc_job)),
                    McOutcome::ScrollConsoleBottom => McTabletState::scroll_console_to_bottom(),
                }
            }
            Message::McStream(ev) => {
                if self.mc.apply_stream(ev, &self.palette) {
                    McTabletState::scroll_console_to_bottom()
                } else {
                    Task::none()
                }
            }
            Message::McJobDone(res) => {
                let follow_up = self.mc.apply_job_result(res, &self.palette);
                Task::batch(follow_up.into_iter().map(Self::spawn_mc_job))
            }
            Message::McTimerTick => {
                self.mc.expire_timers();
                Task::none()
            }
            Message::IcedEvent(ev) => {
                if let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) = ev
                {
                    match &self.mode {
                        UiMode::McTablet => match key.as_ref() {
                            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                                if !self.mc.is_closing() {
                                    self.mc.start_close_animation(&self.palette);
                                    self.cache.clear();
                                }
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowLeft) if modifiers.alt() => {
                                self.mc.nudge_pose(-7.0, 0.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowRight) if modifiers.alt() => {
                                self.mc.nudge_pose(7.0, 0.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowUp) if modifiers.alt() => {
                                self.mc.nudge_pose(0.0, -4.0, &self.palette);
                            }
                            keyboard::Key::Named(keyboard::key::Named::ArrowDown) if modifiers.alt() => {
                                self.mc.nudge_pose(0.0, 4.0, &self.palette);
                            }
                            keyboard::Key::Character("0") if modifiers.alt() => {
                                self.mc.reset_pose();
                            }
                            _ => {}
                        },
                        UiMode::PowerMenu => {
                            if let Some(act) = handle_power_key(
                                &mut self.power,
                                &self.palette,
                                &self.laptop,
                                key.as_ref(),
                                modifiers,
                            ) {
                                return self.update(Message::Action(act));
                            }
                        }
                        UiMode::Hub => {
                            if let Some(true) = handle_hub_key(&mut self.hub, key.as_ref(), modifiers) {
                                self.hub.start_close_animation();
                            }
                        }
                        UiMode::Launcher => {
                            if let Some(true) = handle_launcher_key(
                                &mut self.launcher,
                                &self.palette,
                                key.as_ref(),
                                modifiers,
                                text.as_deref(),
                                true,
                            ) {
                                self.launcher.start_close_animation();
                            }
                        }
                        _ => {}
                    }
                }
                Task::none()
            }
            Message::Close => {
                self.osd.start_close_animation();
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        match &self.mode {
            UiMode::Launcher => self
                .launcher
                .view(&self.palette, &self.cache)
                .map(Message::PhoneUi),
            UiMode::Hub => self
                .hub
                .view(&self.palette, &self.cache)
                .map(Message::HubUi),
            UiMode::Osd { .. } => view_osd(&self.palette, &self.osd, &self.cache),
            UiMode::PowerMenu => self
                .power
                .view(&self.palette, &self.cache)
                .map(Message::PowerUi),
            UiMode::McTablet => self
                .mc
                .view(&self.palette, &self.cache)
                .map(Message::Mc),
            UiMode::Dock | UiMode::Bar => {
                static DEFAULT_MODES: std::sync::LazyLock<wibu_proto::SmartModeSnapshot> =
                    std::sync::LazyLock::new(Default::default);
                static DEFAULT_TRAY: std::sync::LazyLock<wibu_proto::TraySnapshot> =
                    std::sync::LazyLock::new(Default::default);
                static DEFAULT_TRAY_ICONS: std::sync::LazyLock<
                    std::collections::HashMap<String, ActiveAppIcon>,
                > = std::sync::LazyLock::new(Default::default);
                static DEFAULT_PRIVACY: std::sync::LazyLock<wibu_proto::PrivacySnapshot> =
                    std::sync::LazyLock::new(Default::default);
                static DEFAULT_UPDATES: std::sync::LazyLock<wibu_proto::UpdatesSnapshot> =
                    std::sync::LazyLock::new(Default::default);
                static DEFAULT_LYRICS: std::sync::LazyLock<wibu_proto::LyricsSnapshot> =
                    std::sync::LazyLock::new(Default::default);
                view_bar(
                    BarViewArgs {
                        palette: &self.palette,
                        laptop: &self.laptop,
                        niri: &self.niri,
                        extras: &self.extras,
                        notifications: &self.notifications,
                        active_icon: &self.active_icon,
                        album_art: None,
                        album_accent: None,
                        audio_env: 0.0,
                        eq_phase: self.eq_phase,
                        popup_visible: self.bar_popup,
                        popup_highlighted: self.bar_popup,
                        popup_y: 0.0,
                        popup_progress: if self.bar_popup != BarPopup::None { 1.0 } else { 0.0 },
                        audio: &self.audio,
                        spectrum_bars: &[0.0; spectrum::NUM_BARS],
                        spectrum_peaks: &[0.0; spectrum::NUM_BARS],
                        caffeine_on: self.extras.caffeine_on,
                        night_light_on: self.extras.night_light_on,
                        modes: &DEFAULT_MODES,
                        clock_24h: true,
                        clock_seconds: false,
                        media_eq_open: false,
                        media_eq_tab: 0,
                        media_preset_query: "",
                        media_preset_cat: eq_widget::PresetCategory::All,
                        weather_tab: 0,
                        weather_hourly: false,
                        cal_month_offset: 0,
                        tray: &DEFAULT_TRAY,
                        tray_icons: &DEFAULT_TRAY_ICONS,
                        tray_menu_target: None,
                        tray_menu_entries: &[],
                        privacy: &DEFAULT_PRIVACY,
                        updates: &DEFAULT_UPDATES,
                        bar_show_updates: true,
                        bar_show_kb_layout: false,
                        bar_style: "float",
                        lyrics: &DEFAULT_LYRICS,
                        media_pos_ms: 0,
                        media_lyrics_open: false,
                        floating_lyrics_on: false,
                        shazam_busy: false,
                    },
                    Message::Action,
                )
            }
        }
    }
}

pub(crate) fn handle_power_key(
    power: &mut PowerPhoneState,
    palette: &ThemePalette,
    laptop: &LaptopStatus,
    key: keyboard::Key<&str>,
    modifiers: keyboard::Modifiers,
) -> Option<ViewAction> {
    match key {
        keyboard::Key::Named(keyboard::key::Named::Escape) => {
            if power.armed_idx.is_some() {
                power.armed_idx = None;
                power.redraw(palette, laptop);
                None
            } else {
                Some(ViewAction::Close)
            }
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => power
            .trigger_index(power.selected_idx, palette, laptop)
            .map(ViewAction::Power),
        keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
            if modifiers.alt() {
                power.target_pose.yaw = (power.target_pose.yaw - 11.0).clamp(-36.0, 36.0);
            } else {
                power.move_selection(-1, 0, palette, laptop);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
            if modifiers.alt() {
                power.target_pose.yaw = (power.target_pose.yaw + 11.0).clamp(-36.0, 36.0);
            } else {
                power.move_selection(1, 0, palette, laptop);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
            if modifiers.alt() {
                power.target_pose.pitch = (power.target_pose.pitch - 6.0).clamp(0.0, 30.0);
            } else {
                power.move_selection(0, -1, palette, laptop);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
            if modifiers.alt() {
                power.target_pose.pitch = (power.target_pose.pitch + 6.0).clamp(0.0, 30.0);
            } else {
                power.move_selection(0, 1, palette, laptop);
            }
            None
        }
        keyboard::Key::Character("0") if modifiers.alt() => {
            power.target_pose = PhonePose { yaw: 14.0, pitch: 10.0, roll: 0.0 };
            None
        }
        keyboard::Key::Character(c) => {
            let idx = match c {
                "1" => Some(0),
                "2" => Some(1),
                "3" => Some(2),
                "4" => Some(3),
                "5" => Some(4),
                "6" => Some(5),
                "7" => Some(6),
                "8" => Some(7),
                _ => None,
            }?;
            power.trigger_index(idx, palette, laptop).map(ViewAction::Power)
        }
        _ => None,
    }
}

/// Returns `Some(true)` to animate-close, `Some(false)` when tab switched (caller redraws).
pub(crate) fn handle_hub_key(
    hub: &mut HubPhoneState,
    key: keyboard::Key<&str>,
    modifiers: keyboard::Modifiers,
) -> Option<bool> {
    match key {
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(true),
        keyboard::Key::Named(keyboard::key::Named::Tab) => {
            hub.tab = hub.tab.next();
            Some(false)
        }
        keyboard::Key::Character("1") if !modifiers.alt() => {
            hub.tab = HubTab::Quick;
            Some(false)
        }
        keyboard::Key::Character("2") if !modifiers.alt() => {
            hub.tab = HubTab::Audio;
            Some(false)
        }
        keyboard::Key::Character("3") if !modifiers.alt() => {
            hub.tab = HubTab::Net;
            Some(false)
        }
        keyboard::Key::Character("4") if !modifiers.alt() => {
            hub.tab = HubTab::Power;
            Some(false)
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
            if modifiers.alt() {
                hub.target_pose.yaw = (hub.target_pose.yaw - 11.0).clamp(-36.0, 36.0);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
            if modifiers.alt() {
                hub.target_pose.yaw = (hub.target_pose.yaw + 11.0).clamp(-36.0, 36.0);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
            if modifiers.alt() {
                hub.target_pose.pitch = (hub.target_pose.pitch - 6.0).clamp(0.0, 30.0);
            }
            None
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
            if modifiers.alt() {
                hub.target_pose.pitch = (hub.target_pose.pitch + 6.0).clamp(0.0, 30.0);
            }
            None
        }
        keyboard::Key::Character("0") if modifiers.alt() => {
            hub.reset_pose();
            None
        }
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
    sync_launch: bool,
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
            if let Some(act) = launcher.selected_omni_action() {
                if sync_launch {
                    execute_omni_standalone(&act);
                }
                return Some(true);
            }
            if let Some(id) = launcher.selected_entry().map(|e| e.id.clone()) {
                if sync_launch {
                    let _ = rpc(&Request::LauncherLaunch { id });
                }
                return Some(true);
            }
            if let Some(act) = launcher.omni_banner().and_then(|b| b.action) {
                if sync_launch {
                    execute_omni_standalone(&act);
                }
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
        UiMode::McTablet => "mc",
        UiMode::Dock => "dock",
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

fn mc_ws_standalone() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::SinkExt;
    iced::stream::channel(
        64,
        |tx: iced::futures::channel::mpsc::Sender<Message>| async move {
            let (sync_tx, mut rx) = tokio::sync::mpsc::channel::<StreamEvent>(128);
            std::thread::spawn(move || {
                run_stream(move |ev| sync_tx.blocking_send(ev).is_ok());
            });
            let mut tx = tx;
            while let Some(ev) = rx.recv().await {
                if tx.send(Message::McStream(ev)).await.is_err() {
                    break;
                }
            }
        },
    )
}

pub(crate) fn execute_omni_standalone(act: &omni::OmniAction) {
    match act {
        omni::OmniAction::CopyAndPaste(txt) => {
            clipboard_studio::copy_text_to_clipboard(txt);
            clipboard_studio::spawn_delayed_auto_paste();
        }
        omni::OmniAction::CopyOnly(txt) => {
            clipboard_studio::copy_text_to_clipboard(txt);
        }
        omni::OmniAction::CopyClipId(id) => {
            let _ = rpc(&Request::ClipCopy { id: id.clone() });
            clipboard_studio::spawn_delayed_auto_paste();
        }
        omni::OmniAction::FocusWindow(id) => {
            let _ = rpc(&Request::NiriFocusWindow { id: *id });
        }
        omni::OmniAction::OpenUrl(url) => {
            let _ = Command::new("xdg-open").arg(url).spawn();
        }
        omni::OmniAction::QuickCmd(cmd) => run_desktop_cmd(cmd),
        omni::OmniAction::SetTheme(preset, mode_opt) => {
            let mode = mode_opt.clone().unwrap_or_else(|| "dark".into());
            let _ = rpc(&Request::ThemeSetPreset {
                preset: preset.clone(),
                mode,
                custom_colors: None,
            });
        }
        omni::OmniAction::SetDisplayBrightness(target, pct) => {
            let _ = rpc(&Request::DisplaySetColor {
                name: target.clone(),
                brightness: Some(*pct),
                delta_brightness: None,
                temp_k: None,
            });
        }
        omni::OmniAction::SetDisplayWarmth(temp_k) => {
            let _ = rpc(&Request::DisplaySetColor {
                name: "eDP-1".into(),
                brightness: None,
                delta_brightness: None,
                temp_k: Some(*temp_k),
            });
        }
        omni::OmniAction::SetWindowShader(shader) => {
            let _ = Command::new("wibu-ctl")
                .args(["config", "set", "window_shader", shader])
                .spawn();
        }
        omni::OmniAction::WallpaperStep(act) => {
            let _ = Command::new("wibu-ctl").args(["wallpaper", act]).spawn();
        }
        omni::OmniAction::SyncBoot => {
            let _ = Command::new("wibu-ctl")
                .args(["theme", "sync-boot"])
                .spawn();
        }
        omni::OmniAction::ApplyScene(id) => {
            let _ = rpc(&Request::SceneApply { id: id.clone() });
        }
        omni::OmniAction::ZapQuery(term) => {
            spawn_zap_terminal(term);
        }
        omni::OmniAction::ZapAppQuery(term) => {
            spawn_zap_app_terminal(term);
        }
    }
}

pub(crate) fn spawn_zap_terminal(term: &str) {
    let args: Vec<&str> = term.split_whitespace().collect();
    if args.is_empty() {
        return;
    }
    let _ = Command::new("alacritty")
        .args([
            "-T",
            "zap · Package Manager",
            "-e",
            "sh",
            "-c",
            "zap \"$@\"; printf '\\nPress Enter to close...'; read -r _",
            "--",
        ])
        .args(&args)
        .spawn();
}

pub(crate) fn spawn_zap_app_terminal(term: &str) {
    let mut args: Vec<&str> = vec!["app"];
    let words: Vec<&str> = term.split_whitespace().collect();
    if words.is_empty() {
        args.push("list");
    } else {
        args.push("search");
        args.extend(words);
    }
    let _ = Command::new("alacritty")
        .args([
            "-T",
            "zap · AppImage Manager",
            "-e",
            "sh",
            "-c",
            "zap \"$@\"; printf '\\nPress Enter to close...'; read -r _",
            "--",
        ])
        .args(&args)
        .spawn();
}

pub(crate) fn run_desktop_cmd(cmd: &str) {
    match cmd {
        "screenshot" => {
            let _ = Command::new("wibu-ctl").arg("screenshot").spawn();
        }
        "ocr" => {
            let _ = Command::new("wibu-ctl").args(["screenshot", "--ocr"]).spawn();
        }
        "picker" => {
            let _ = Command::new("wibu-ctl").arg("pick-color").spawn();
        }
        "record" => {
            let _ = Command::new("wibu-ctl").arg("record").spawn();
        }
        "overview" => {
            let _ = Command::new("niri").args(["msg", "action", "toggle-overview"]).spawn();
        }
        "wallpapers" => {
            let _ = Command::new("wibu-ctl").arg("wallpaper").spawn();
        }
        "updates" => {
            let _ = Command::new("wibu-ctl").args(["ui", "bar-updates"]).spawn();
        }
        "upgrade" => {
            let setup_bin = std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".local/bin/wibu-setup"))
                .filter(|p| p.is_file())
                .unwrap_or_else(|| std::path::PathBuf::from("wibu-setup"));
            let _ = Command::new("alacritty")
                .args(["-T", "Wibu-Shell · System Upgrade", "-e"])
                .arg(setup_bin)
                .args(["upgrade-system", "--pause"])
                .spawn();
        }
        "lock" => run_power_action(PowerAction::Lock),
        "monitor" => run_power_action(PowerAction::Monitor),
        _ => {}
    }
}

pub(crate) fn run_power_action(act: PowerAction) {
    match act {
        PowerAction::Lock => {
            if Command::new("wibu-lock").spawn().is_err() {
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
            let _ = Command::new("niri")
                .args(["msg", "action", "quit", "--skip-confirmation"])
                .spawn();
        }
        PowerAction::Reboot => {
            let _ = Command::new("systemctl").arg("reboot").spawn();
        }
        PowerAction::Shutdown => {
            let _ = Command::new("systemctl").arg("poweroff").spawn();
        }
        PowerAction::Firmware => {
            let _ = Command::new("systemctl")
                .args(["reboot", "--firmware-setup"])
                .spawn();
        }
        PowerAction::Monitor => {
            let _ = Command::new("alacritty").args(["-e", "btop"]).spawn();
        }
    }
}
