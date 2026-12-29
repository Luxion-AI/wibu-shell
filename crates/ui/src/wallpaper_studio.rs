//! Native Wallpaper & Theme Studio (`wibu-ctl ui wallpapers [wallhaven|themes]`).
//! 3-Tab Dark-Enamel SekaiPop Studio:
//! - `Lokal`: cached PNG gallery, Random, 7 Matugen schemes, 4 contrast levels, RGB keyboard sync.
//! - `Wallhaven`: online Wallhaven.cc SFW browser with search, sort, categories, pagination & 1-click download + apply.
//! - `Tema`: 6 Project SEKAI Unit Themes + Wallpaper (Matugen) + Monochrome + Custom 5-Swatch + Dark/Darker/Light modes + App Sync (Vesktop/Zed/Alacritty/Fish).

use crate::anim::{Spring1D, ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_pill_btn, sekai_plate, sekai_segment_switch, sticker_text,
};
use crate::theme::hex_color;
use crate::wall_stage::{WALLPAPER_SHADERS, speed_label};
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, row, scrollable, stack, text,
    text_input,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Vector};
use std::collections::HashMap;
use std::time::Instant;
use wibu_proto::{ThemePalette, WallhavenSearchResult, WallpaperStudioSnapshot};

const OPEN_SECS: f32 = 0.28;
const CLOSE_SECS: f32 = 0.20;
const CARD_W: f32 = 668.0;

pub const WALLHAVEN_SEARCH_ID: &str = "wibu-wallhaven-search";

pub const MATUGEN_SCHEMES: &[(&str, &str)] = &[
    ("scheme-tonal-spot", "Tonal"),
    ("scheme-vibrant", "Vibrant"),
    ("scheme-expressive", "Express"),
    ("scheme-fidelity", "Fidelity"),
    ("scheme-fruit-salad", "Pastel"),
    ("scheme-rainbow", "Rainbow"),
    ("scheme-monochrome", "Mono"),
];

pub const CONTRAST_LEVELS: &[(f32, &str)] = &[
    (-0.30, "Soft"),
    (0.00, "Normal"),
    (0.40, "Crisp"),
    (0.80, "Max"),
];

pub const WALLHAVEN_SORTS: &[(&str, &str)] = &[
    ("toplist", "Toplist"),
    ("hot", "Hot"),
    ("random", "Random"),
    ("date_added", "Terbaru"),
];

pub const WALLHAVEN_CATS: &[(&str, &str)] = &[
    ("all", "All"),
    ("anime", "Anime"),
    ("general", "General"),
];

pub const THEME_MODES: &[(&str, &str)] = &[
    ("dark", "Dark"),
    ("darker", "Darker"),
    ("light", "Light"),
];

struct PresetMeta {
    id: &'static str,
    name: &'static str,
    tagline: &'static str,
    dots: [&'static str; 3],
}

const THEME_PRESETS: &[PresetMeta] = &[
    PresetMeta {
        id: "matugen",
        name: "Wallpaper",
        tagline: "Matugen Auto",
        dots: ["#007f78", "#80d5d3", "#a5e6a5"],
    },
    PresetMeta {
        id: "vs",
        name: "Virtual Singer",
        tagline: "Miku Mint",
        dots: ["#007f78", "#50c8b4", "#33ccbb"],
    },
    PresetMeta {
        id: "leoneed",
        name: "Leo/need",
        tagline: "Starlight Blue",
        dots: ["#26386e", "#6699ee", "#4455dd"],
    },
    PresetMeta {
        id: "mmj",
        name: "MORE MORE JUMP!",
        tagline: "Clover Mint",
        dots: ["#2d6b47", "#7ee081", "#66cc66"],
    },
    PresetMeta {
        id: "vbs",
        name: "Vivid BAD SQUAD",
        tagline: "Street Crimson",
        dots: ["#7a2244", "#ff6699", "#ee1166"],
    },
    PresetMeta {
        id: "wxs",
        name: "Wonderlands×Show",
        tagline: "Carnival Gold",
        dots: ["#8a4c14", "#ffbb44", "#ff9900"],
    },
    PresetMeta {
        id: "nightcord",
        name: "Nightcord at 25:00",
        tagline: "Indigo 25:00",
        dots: ["#4a326b", "#b288ee", "#884499"],
    },
    PresetMeta {
        id: "titanium",
        name: "Samsung Titanium",
        tagline: "Galaxy Z Enamel",
        dots: ["#485261", "#b8d0eb", "#7eb6f7"],
    },
    PresetMeta {
        id: "catppuccin",
        name: "Catppuccin Mocha",
        tagline: "Mauve Sapphire",
        dots: ["#45475a", "#cba6f7", "#89b4fa"],
    },
    PresetMeta {
        id: "tokyo",
        name: "Tokyo Night",
        tagline: "Neon Storm Blue",
        dots: ["#3b4261", "#7dcfff", "#7aa2f7"],
    },
    PresetMeta {
        id: "sakura",
        name: "Sakura Enamel",
        tagline: "Blossom Rose",
        dots: ["#5e334a", "#ffb7d5", "#ff85b3"],
    },
    PresetMeta {
        id: "rose",
        name: "Rosé Pine",
        tagline: "Dawn Foam",
        dots: ["#403d52", "#ebbcba", "#9ccfd8"],
    },
    PresetMeta {
        id: "mono",
        name: "Monochrome",
        tagline: "Noir Minimal",
        dots: ["#444444", "#f0f0f0", "#bdbdbd"],
    },
    PresetMeta {
        id: "matcha",
        name: "Matcha Milk",
        tagline: "Sage Cream Enamel",
        dots: ["#3f5241", "#9ed9a4", "#d8e8b8"],
    },
    PresetMeta {
        id: "nord",
        name: "Nordic Frost",
        tagline: "Glacier Slate",
        dots: ["#3b4658", "#88c0d0", "#81a1c1"],
    },
    PresetMeta {
        id: "espresso",
        name: "Mocha Latte",
        tagline: "Roasted Caramel",
        dots: ["#594539", "#e0b084", "#f0cfa8"],
    },
    PresetMeta {
        id: "gruvbox",
        name: "Retro Amber",
        tagline: "Warm Arcade",
        dots: ["#544636", "#fabd2f", "#b8bb26"],
    },
    PresetMeta {
        id: "blueprint",
        name: "Drafting Ink",
        tagline: "Cobalt Print",
        dots: ["#2e4570", "#8ec5ff", "#e2f0ff"],
    },
    PresetMeta {
        id: "sunset",
        name: "Dusk Arcade",
        tagline: "Peach Horizon",
        dots: ["#5c3747", "#ff9a76", "#ffd18a"],
    },
    PresetMeta {
        id: "custom",
        name: "Custom 5-Swatch",
        tagline: "Your Palette",
        dots: ["#107c7c", "#7ee0d8", "#f7a4c2"],
    },
];

pub const CUSTOM_PALETTE_SHUFFLES: &[&[&str]] = &[
    &["#1e3a5f", "#7cd4fd", "#38bdf8", "#f472b6", "#0b192c"],
    &["#4c1d95", "#c4b5fd", "#a78bfa", "#34d399", "#170c2e"],
    &["#7c2d12", "#fdba74", "#fb923c", "#fde047", "#230e07"],
    &["#065f46", "#6ee7b7", "#10b981", "#f9a8d4", "#042118"],
    &["#831843", "#f9a8d4", "#ec4899", "#67e8f9", "#280817"],
    &["#312e81", "#a5b4fc", "#818cf8", "#fb7185", "#0f0e29"],
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallStudioTab {
    Local,
    Wallhaven,
    Themes,
}

#[derive(Debug, Clone)]
pub enum WallStudioMsg {
    Noop,
    Close,
    Refresh,
    Random,
    ApplyWallpaper(String),
    SetScheme(String),
    SetContrast(f32),
    ToggleRgbSync,
    SetWallpaperShader(String),
    CycleWallpaperSpeed,
    OpenStageCarousel,
    SetTab(WallStudioTab),
    WallhavenQueryChanged(String),
    WallhavenSubmit,
    WallhavenSetSort(String),
    WallhavenSetCategory(String),
    WallhavenPage(u32),
    WallhavenDownload { id: String, url: String },
    SetThemePreset(String),
    SetThemeMode(String),
    ShuffleCustomPalette,
    SyncAllApps,
}

pub struct WallpaperStudioState {
    pub tab: WallStudioTab,
    pub snapshot: WallpaperStudioSnapshot,
    pub busy: bool,
    pub status_override: Option<String>,
    pub wallhaven_query: String,
    pub wallhaven_sort: String,
    pub wallhaven_category: String,
    pub wallhaven_page: u32,
    pub wallhaven_busy: bool,
    pub wallhaven: WallhavenSearchResult,
    pub theme_preset: String,
    pub theme_mode: String,
    pub custom_palette: Vec<String>,
    pub custom_shuffle_idx: usize,
    pub wallpaper_shader: String,
    pub wallpaper_duration_ms: u32,
    thumbs: HashMap<String, image::Handle>,
    wh_thumbs: HashMap<String, image::Handle>,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    peek_spring: Spring1D,
    peek_until: Option<Instant>,
    last_tick: Option<Instant>,
    pub progress: f32,
}

impl Default for WallpaperStudioState {
    fn default() -> Self {
        Self::new()
    }
}

impl WallpaperStudioState {
    pub fn new() -> Self {
        Self {
            tab: WallStudioTab::Local,
            snapshot: WallpaperStudioSnapshot::default(),
            busy: false,
            status_override: None,
            wallhaven_query: String::new(),
            wallhaven_sort: "toplist".into(),
            wallhaven_category: "all".into(),
            wallhaven_page: 1,
            wallhaven_busy: false,
            wallhaven: WallhavenSearchResult::default(),
            theme_preset: "matugen".into(),
            theme_mode: "dark".into(),
            custom_palette: CUSTOM_PALETTE_SHUFFLES[0]
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            custom_shuffle_idx: 0,
            wallpaper_shader: "chromatic-bloom".into(),
            wallpaper_duration_ms: 950,
            thumbs: HashMap::new(),
            wh_thumbs: HashMap::new(),
            open_started: None,
            close_started: None,
            peek_spring: Spring1D::new(0.0, 220.0, 24.0),
            peek_until: None,
            last_tick: None,
            progress: 0.0,
        }
    }

    pub fn sync_transition(&mut self, shader: &str, duration_ms: u32) {
        if !shader.is_empty() {
            self.wallpaper_shader = shader.to_string();
        }
        if duration_ms >= 300 {
            self.wallpaper_duration_ms = duration_ms.clamp(300, 2400);
        }
    }

    /// Smoothly ducks the studio card down out of center while a 144Hz GPU shader plays!
    pub fn trigger_peek(&mut self) {
        let secs = (self.wallpaper_duration_ms as f32 / 1000.0).clamp(0.75, 1.55);
        self.peek_until = Some(Instant::now() + std::time::Duration::from_secs_f32(secs));
        self.peek_spring.set_target(1.0);
    }

    pub fn sync_from_config(
        &mut self,
        preset: &str,
        mode: &str,
        custom_palette: &[String],
    ) {
        if !preset.is_empty() {
            self.theme_preset = preset.to_string();
        }
        if !mode.is_empty() {
            self.theme_mode = mode.to_string();
        }
        if custom_palette.len() >= 5 {
            self.custom_palette = custom_palette[..5].to_vec();
        }
    }

    pub fn start_open(&mut self) {
        self.close_started = None;
        self.open_started = Some(Instant::now());
        self.peek_until = None;
        self.peek_spring.snap(0.0);
        self.last_tick = None;
        self.progress = 0.0;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.open_started.is_some() && self.close_started.is_none() {
            self.open_started = Some(now);
            self.progress = 0.0;
        }
    }

    pub fn start_close(&mut self) -> bool {
        if self.close_started.is_some() {
            return false;
        }
        self.open_started = None;
        self.close_started = Some(Instant::now());
        true
    }

    pub fn is_closing(&self) -> bool {
        self.close_started.is_some()
    }

    pub fn has_active_anim(&self) -> bool {
        self.open_started.is_some()
            || self.close_started.is_some()
            || !self.peek_spring.is_settled()
            || self.peek_until.is_some()
    }

    pub fn step_anim(&mut self, now: Instant) -> bool {
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.016)
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);
        if let Some(until) = self.peek_until
            && now >= until
        {
            self.peek_until = None;
            self.peek_spring.set_target(0.0);
        }
        let _ = self.peek_spring.step(dt);

        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            self.progress = ease_out_back(t, 0.72).clamp(0.0, 1.06);
            if t >= 1.0 {
                self.open_started = None;
                self.progress = 1.0;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / CLOSE_SECS).clamp(0.0, 1.0);
            self.progress = (1.0 - ease_in_cubic(t)).clamp(0.0, 1.0);
            if t >= 1.0 {
                self.close_started = None;
                self.progress = 0.0;
                self.free_thumbs();
                return true;
            }
        }
        false
    }

    pub fn free_thumbs(&mut self) {
        self.thumbs.clear();
        self.wh_thumbs.clear();
    }

    /// Switches the studio tab and prunes thumbnail handles not referenced by
    /// the current tab's result set so RAM stays bounded across tab switches.
    pub fn set_tab(&mut self, tab: WallStudioTab) {
        self.tab = tab;
        self.status_override = None;
        self.prune_thumbs();
    }

    /// Drops cached thumbnail handles that are not part of the current result sets.
    pub fn prune_thumbs(&mut self) {
        self.thumbs.retain(|k, _| {
            self.snapshot
                .items
                .iter()
                .any(|it| it.thumb_path.as_deref() == Some(k.as_str()))
        });
        self.wh_thumbs.retain(|k, _| {
            self.wallhaven
                .items
                .iter()
                .any(|it| it.thumb_path.as_deref() == Some(k.as_str()))
        });
    }

    pub fn set_snapshot(&mut self, snap: WallpaperStudioSnapshot) {
        let mut next = HashMap::new();
        for item in &snap.items {
            if let Some(tp) = &item.thumb_path {
                if let Some(old) = self.thumbs.remove(tp) {
                    next.insert(tp.clone(), old);
                } else if std::path::Path::new(tp).is_file() {
                    next.insert(tp.clone(), image::Handle::from_path(tp));
                }
            }
        }
        self.thumbs = next;
        if !snap.shader.is_empty() {
            self.wallpaper_shader = snap.shader.clone();
        }
        if snap.duration_ms >= 300 {
            self.wallpaper_duration_ms = snap.duration_ms;
        }
        self.snapshot = snap;
        self.busy = false;
    }

    pub fn set_wallhaven(&mut self, res: WallhavenSearchResult) {
        let mut next = HashMap::new();
        for item in &res.items {
            if let Some(tp) = &item.thumb_path {
                if let Some(old) = self.wh_thumbs.remove(tp) {
                    next.insert(tp.clone(), old);
                } else if std::path::Path::new(tp).is_file() {
                    next.insert(tp.clone(), image::Handle::from_path(tp));
                }
            }
        }
        self.wh_thumbs = next;
        self.wallhaven_page = res.page.max(1);
        self.wallhaven = res;
        self.wallhaven_busy = false;
    }

    fn active_preset_label(&self) -> &'static str {
        THEME_PRESETS
            .iter()
            .find(|p| p.id == self.theme_preset)
            .map(|p| p.name)
            .unwrap_or("Matugen")
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, WallStudioMsg> {
        let c = SekaiPalette::from_theme(palette);
        let prog = self.progress.clamp(0.0, 1.06);
        let peek_p = self.peek_spring.pos.clamp(0.0, 1.0);
        let dim_a = 0.14 * prog.clamp(0.0, 1.0) * (1.0 - peek_p);
        let y_off = (1.0 - prog) * 40.0 + peek_p * 520.0;

        let icon_btn = |cp: &'static str, fg: Color, msg: WallStudioMsg| {
            container(sekai_pill_btn(
                text(cp).font(MS_FONT).size(16.0).color(fg).into(),
                Background::Color(c.chip_fill),
                11.0,
                [4, 4],
                c,
                msg,
            ))
            .width(34.0)
        };

        let cta_pill: Element<'a, WallStudioMsg> = match self.tab {
            WallStudioTab::Local => container(sekai_pill_btn(
                row![
                    text("\u{e043}")
                        .font(MS_FONT)
                        .size(14.0)
                        .color(c.on_accent),
                    text("RANDOM")
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.on_accent),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                Background::Color(c.accent_mint),
                11.0,
                [5, 10],
                c,
                WallStudioMsg::Random,
            ))
            .width(Length::Shrink)
            .into(),
            WallStudioTab::Wallhaven => container(sekai_pill_btn(
                row![
                    text("\u{e8b6}")
                        .font(MS_FONT)
                        .size(14.0)
                        .color(c.on_accent),
                    text(if self.wallhaven_busy { "LOADING" } else { "CARI" })
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.on_accent),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                Background::Color(c.accent_mint),
                11.0,
                [5, 10],
                c,
                WallStudioMsg::WallhavenSubmit,
            ))
            .width(Length::Shrink)
            .into(),
            WallStudioTab::Themes => container(sekai_pill_btn(
                row![
                    text("\u{e627}")
                        .font(MS_FONT)
                        .size(14.0)
                        .color(c.on_accent),
                    text("SYNC APPS")
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.on_accent),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                Background::Color(c.accent_mint),
                11.0,
                [5, 10],
                c,
                WallStudioMsg::SyncAllApps,
            ))
            .width(Length::Shrink)
            .into(),
        };

        let hero_lbl = match self.tab {
            WallStudioTab::Local => format!("{} walls", self.snapshot.items.len()),
            WallStudioTab::Wallhaven => "Wallhaven.cc".into(),
            WallStudioTab::Themes => self.active_preset_label().to_string(),
        };

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                        text("WALLPAPER & THEME STUDIO")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        hero_lbl,
                        21.0,
                        260.0,
                        32.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                cta_pill,
                icon_btn("\u{e413}", c.accent_mint, WallStudioMsg::OpenStageCarousel),
                icon_btn("\u{e5d5}", c.ring_white, WallStudioMsg::Refresh),
                icon_btn("\u{e5cd}", c.ring_white, WallStudioMsg::Close),
            ]
            .spacing(6)
            .padding([8, 12])
            .align_y(Alignment::Center)
            .into(),
            72.0,
            c.accent_mint,
            c.accent_cyan,
            16.0,
            c,
        );

        let tabs = sekai_segment_switch(
            vec![
                (
                    "Local",
                    self.tab == WallStudioTab::Local,
                    WallStudioMsg::SetTab(WallStudioTab::Local),
                ),
                (
                    "Wallhaven",
                    self.tab == WallStudioTab::Wallhaven,
                    WallStudioMsg::SetTab(WallStudioTab::Wallhaven),
                ),
                (
                    "Theme & Unit",
                    self.tab == WallStudioTab::Themes,
                    WallStudioMsg::SetTab(WallStudioTab::Themes),
                ),
            ],
            c,
        );

        let body: Element<'a, WallStudioMsg> = match self.tab {
            WallStudioTab::Local => self.view_local(palette, c),
            WallStudioTab::Wallhaven => self.view_wallhaven(c),
            WallStudioTab::Themes => self.view_themes(palette, c),
        };

        let default_status = match self.tab {
            WallStudioTab::Local => {
                if self.busy {
                    "Applying wallpaper & syncing Matugen palette..."
                } else {
                    "Click wallpaper to apply via 144Hz Vulkan Shader + Matugen · Esc close"
                }
            }
            WallStudioTab::Wallhaven => {
                if self.wallhaven_busy {
                    "Mengambil hasil & thumbnail dari Wallhaven.cc..."
                } else if self.busy {
                    "Mengunduh wallpaper full-res & menerapkan..."
                } else {
                    "Klik kartu untuk unduh ke ~/Pictures/Wallpapers & langsung pakai · SFW"
                }
            }
            WallStudioTab::Themes => {
                if self.busy {
                    "Menyinkronkan palet tema ke Shell, Vesktop, Zed, Alacritty & Fish..."
                } else {
                    "Pilih Unit Project SEKAI / Matugen / Custom & mode Dark / Darker / Light"
                }
            }
        };
        let status_txt = self.status_override.as_deref().unwrap_or(default_status);

        let footer = row![
            sekai_diamond(6.0, c.accent_mint, Color::TRANSPARENT),
            text(status_txt).font(MED_FONT).size(10.5).color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let card = sekai_card(
            column![header, tabs, body, footer].spacing(10).into(),
            CARD_W,
            14,
            c,
        );

        let dismiss_bg = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                    ..Default::default()
                }
            }),
        )
        .on_press(WallStudioMsg::Close)
        .on_right_press(WallStudioMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(WallStudioMsg::Noop))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding(Padding::from(16)),
        )
        .translate(move |_, _| Vector::new(0.0, y_off));

        stack![dismiss_bg, fg]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_local<'a>(&'a self, palette: &ThemePalette, c: SekaiPalette) -> Element<'a, WallStudioMsg> {
        let gallery: Element<'a, WallStudioMsg> = if self.snapshot.items.is_empty() {
            container(
                column![
                    text("\u{e3f4}")
                        .font(MS_FONT)
                        .size(34.0)
                        .color(c.accent_mint),
                    text("Drop wallpaper images or videos into ~/Pictures/Wallpapers")
                        .font(MED_FONT)
                        .size(12.5)
                        .color(c.ink_sub),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(250.0)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else {
            let mut grid = column![].spacing(10);
            for chunk in self.snapshot.items.chunks(3) {
                let mut r = row![].spacing(10).width(Length::Fill);
                for ent in chunk {
                    let active = ent.active;
                    let thumb_el: Element<'a, WallStudioMsg> = if let Some(tp) = &ent.thumb_path
                        && let Some(h) = self.thumbs.get(tp)
                    {
                        image(h.clone())
                            .width(Length::Fill)
                            .height(104.0)
                            .content_fit(ContentFit::Cover)
                            .into()
                    } else {
                        container(
                            text(if ent.kind == "video" { "\u{e02c}" } else { "\u{e3f4}" })
                                .font(MS_FONT)
                                .size(30.0)
                                .color(c.accent_mint),
                        )
                        .width(Length::Fill)
                        .height(104.0)
                        .center_x(Length::Fill)
                        .center_y(104.0)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            ..Default::default()
                        })
                        .into()
                    };

                    let mut badges = row![].spacing(4);
                    if active {
                        badges = badges.push(sekai_chip_pill(
                            text("ACTIVE")
                                .font(BOLD_FONT)
                                .size(8.5)
                                .color(c.on_accent)
                                .into(),
                            Background::Color(c.accent_mint),
                            8.0,
                            [2, 6],
                            c,
                        ));
                    }
                    if ent.kind == "video" {
                        badges = badges.push(sekai_chip_pill(
                            text("VIDEO")
                                .font(BOLD_FONT)
                                .size(8.5)
                                .color(c.on_accent)
                                .into(),
                            Background::Color(c.pink),
                            8.0,
                            [2, 6],
                            c,
                        ));
                    }

                    let preview_box = container(stack![thumb_el, container(badges).padding(5)])
                        .width(Length::Fill)
                        .height(104.0)
                        .clip(true)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            border: Border {
                                // Crisp white ring keeps pitch-black thumbnails
                                // (e.g. `wallpaper.png`) readable on dark enamel.
                                color: if active {
                                    c.ring_white
                                } else {
                                    Color {
                                        a: 0.5,
                                        ..c.ring_white
                                    }
                                },
                                width: if active { 2.0 } else { 1.4 },
                                radius: 11.0.into(),
                            },
                            ..Default::default()
                        });

                    let short_name: String = ent.name.chars().take(20).collect();
                    // Dark enamel caption bar: separates the label from the
                    // thumbnail and from the button hover fill.
                    let caption_bar = container(
                        text(short_name)
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(if active { c.accent_mint } else { c.ink })
                            .wrapping(text::Wrapping::None),
                    )
                    .width(Length::Fill)
                    .padding([5, 8])
                    .center_x(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        border: Border {
                            color: Color {
                                a: 0.45,
                                ..c.ring_white
                            },
                            width: 1.0,
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    });
                    let tile = button(
                        column![preview_box, caption_bar]
                            .spacing(5)
                            .align_x(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding(5)
                    .on_press(WallStudioMsg::ApplyWallpaper(ent.path.clone()))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(Background::Color(if active || hov {
                                mix_col(c.surface_hover, c.accent_cyan, 0.22)
                            } else {
                                c.surface_hover
                            })),
                            border: Border {
                                color: if active {
                                    c.ring_white
                                } else if hov {
                                    c.accent_mint
                                } else {
                                    Color {
                                        a: 0.28,
                                        ..c.surface_divider
                                    }
                                },
                                width: if active { 1.6 } else { 1.0 },
                                radius: 13.0.into(),
                            },
                            ..Default::default()
                        }
                    });
                    r = r.push(tile);
                }
                for _ in chunk.len()..3 {
                    r = r.push(Space::new().width(Length::Fill));
                }
                grid = grid.push(r);
            }
            let gallery_h = if self.snapshot.items.len() <= 3 {
                148.0
            } else {
                268.0
            };
            scrollable(grid)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(gallery_h)
                .width(Length::Fill)
                .into()
        };

        let swatches = [
            ("PRI", hex_color(&palette.primary)),
            ("ACC", hex_color(&palette.light_accent)),
            ("TER", hex_color(&palette.tertiary)),
            ("GRN", hex_color(&palette.green)),
            ("YLW", hex_color(&palette.yellow)),
            ("RED", hex_color(&palette.red)),
        ];
        let mut swatch_row = row![
            text("PALETTE")
                .font(BOLD_FONT)
                .size(10.0)
                .color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for (lbl, col) in swatches {
            swatch_row = swatch_row.push(swatch_badge(lbl, col, c));
        }

        let mut scheme_row = row![].spacing(5).width(Length::Fill);
        for &(key, lbl) in MATUGEN_SCHEMES {
            let active = self.snapshot.scheme == key;
            scheme_row = scheme_row.push(
                button(
                    container(
                        text(lbl)
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(if active { c.on_accent } else { c.ink }),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                )
                .width(Length::Fill)
                .padding([6, 4])
                .on_press(WallStudioMsg::SetScheme(key.to_string()))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if active {
                            c.accent_mint
                        } else if hov {
                            mix_col(c.surface_tile, c.accent_cyan, 0.24)
                        } else {
                            c.surface_tile
                        })),
                        border: Border {
                            color: if active {
                                c.line
                            } else {
                                c.surface_divider
                            },
                            width: if active { 1.5 } else { 1.0 },
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
        }

        let mut contrast_row = row![
            text("CONTRAST")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        for &(val, lbl) in CONTRAST_LEVELS {
            let active = (self.snapshot.contrast - val).abs() < 0.15;
            contrast_row = contrast_row.push(
                button(
                    text(lbl)
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(if active { c.on_accent } else { c.ink }),
                )
                .padding([5, 9])
                .on_press(WallStudioMsg::SetContrast(val))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if active {
                        c.accent_cyan
                    } else {
                        c.surface_tile
                    })),
                    border: Border {
                        color: if active {
                            c.line
                        } else {
                            c.surface_divider
                        },
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }

        let rgb_on = self.snapshot.rgb_sync_wallpaper;
        contrast_row = contrast_row
            .push(Space::new().width(Length::Fill))
            .push(
                button(
                    row![
                        text("\u{e312}")
                            .font(MS_FONT)
                            .size(14.0)
                            .color(if rgb_on { c.on_accent } else { c.ink }),
                        text(if rgb_on { "RGB SYNC ON" } else { "RGB SYNC OFF" })
                            .font(BOLD_FONT)
                            .size(9.5)
                            .color(if rgb_on { c.on_accent } else { c.ink }),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([5, 10])
                .on_press(WallStudioMsg::ToggleRgbSync)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if rgb_on {
                        c.green
                    } else {
                        c.surface_tile
                    })),
                    border: Border {
                        color: if rgb_on {
                            c.line
                        } else {
                            c.surface_divider
                        },
                        width: 1.2,
                        radius: 9.0.into(),
                    },
                    ..Default::default()
                }),
            );

        let style_deck = container(column![swatch_row, scheme_row, contrast_row].spacing(8))
            .width(Length::Fill)
            .padding(10)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.35,
                        ..c.surface_divider
                    },
                    width: 1.1,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

        // Active Theme Swatch Deck: live SekaiPalette sticker tiles with
        // #RRGGBB tags, plus the active wallpaper filename + total count pill.
        let palette_tiles = [
            ("PRIMARY", hex_color(&palette.primary)),
            ("ACCENT", hex_color(&palette.light_accent)),
            ("TERTIARY", hex_color(&palette.tertiary)),
            ("GREEN", hex_color(&palette.green)),
            ("YELLOW", hex_color(&palette.yellow)),
            ("CORAL", hex_color(&palette.red)),
        ];
        let mut swatch_grid = column![].spacing(6).width(Length::Fill);
        for chunk in palette_tiles.chunks(3) {
            let mut tr = row![].spacing(6).width(Length::Fill);
            for &(lbl, col) in chunk {
                let hex = hex_tag(col);
                tr = tr.push(
                    container(
                        row![
                            container(Space::new().width(26.0).height(26.0)).style(move |_| {
                                container::Style {
                                    background: Some(Background::Color(col)),
                                    border: Border {
                                        color: c.ring_white,
                                        width: 1.2,
                                        radius: 8.0.into(),
                                    },
                                    ..Default::default()
                                }
                            }),
                            column![
                                text(lbl).font(BOLD_FONT).size(9.5).color(c.ink),
                                text(hex).font(MED_FONT).size(9.0).color(c.ink_sub),
                            ]
                            .spacing(1),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([7, 9])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_tile)),
                        border: Border {
                            color: Color {
                                a: 0.4,
                                ..c.surface_divider
                            },
                            width: 1.1,
                            radius: 12.0.into(),
                        },
                        ..Default::default()
                    }),
                );
            }
            swatch_grid = swatch_grid.push(tr);
        }

        let active_name: String = {
            let file = std::path::Path::new(self.snapshot.current_path.as_str())
                .file_name()
                .map(|f| f.to_string_lossy().chars().take(26).collect::<String>());
            file.unwrap_or_else(|| "No wallpaper set".to_string())
        };
        let deck_header = row![
            text("ACTIVE THEME")
                .font(BOLD_FONT)
                .size(10.0)
                .color(c.ink_sub),
            Space::new().width(Length::Fill),
            text(active_name)
                .font(BOLD_FONT)
                .size(10.5)
                .color(c.ink)
                .wrapping(text::Wrapping::None),
            sekai_chip_pill(
                text(format!("{} WALLS", self.snapshot.items.len()))
                    .font(BOLD_FONT)
                    .size(8.5)
                    .color(c.on_accent)
                    .into(),
                Background::Color(c.accent_mint),
                8.0,
                [2, 6],
                c,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let swatch_deck = container(column![deck_header, swatch_grid].spacing(8))
            .width(Length::Fill)
            .padding(10)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.35,
                        ..c.surface_divider
                    },
                    width: 1.1,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

        // 144Hz GPU Vulkan Wallpaper Shader & Speed Deck
        let chip_ink = mix_col(c.ring_white, Color::WHITE, 0.78);
        let shader_top = row![
            sekai_diamond(6.5, c.accent_mint, Color::TRANSPARENT),
            text("144Hz GPU TRANSITION SHADER")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub),
            Space::new().width(Length::Fill),
            button(
                text(format!(
                    "{} · {}ms",
                    speed_label(self.wallpaper_duration_ms),
                    self.wallpaper_duration_ms
                ))
                .font(BOLD_FONT)
                .size(9.5)
                .color(chip_ink),
            )
            .padding([3, 9])
            .on_press(WallStudioMsg::CycleWallpaperSpeed)
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if hov {
                        mix_col(c.chip_fill, c.ring_white, 0.14)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: c.ring_white,
                        width: 1.1,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }
            }),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut sh_row_a = row![].spacing(5).width(Length::Fill);
        let mut sh_row_b = row![].spacing(5).width(Length::Fill);
        for (i, &(id, short_lbl, _)) in WALLPAPER_SHADERS.iter().enumerate() {
            let active = self.wallpaper_shader.eq_ignore_ascii_case(id);
            let btn = button(
                container(
                    text(short_lbl)
                        .font(BOLD_FONT)
                        .size(9.8)
                        .color(if active { c.on_accent } else { c.ink }),
                )
                .width(Length::Fill)
                .center_x(Length::Fill),
            )
            .width(Length::Fill)
            .padding([5, 4])
            .on_press(WallStudioMsg::SetWallpaperShader(id.to_string()))
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if active {
                        c.accent_mint
                    } else if hov {
                        mix_col(c.surface_tile, c.accent_cyan, 0.24)
                    } else {
                        c.surface_tile
                    })),
                    border: Border {
                        color: if active { c.line } else { c.surface_divider },
                        width: if active { 1.4 } else { 1.0 },
                        radius: 8.5.into(),
                    },
                    ..Default::default()
                }
            });
            if i < 5 {
                sh_row_a = sh_row_a.push(btn);
            } else {
                sh_row_b = sh_row_b.push(btn);
            }
        }
        let shader_deck = container(column![shader_top, sh_row_a, sh_row_b].spacing(6))
            .width(Length::Fill)
            .padding(9)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.35,
                        ..c.surface_divider
                    },
                    width: 1.1,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

        column![gallery, shader_deck, style_deck, swatch_deck]
            .spacing(9)
            .into()
    }

    fn view_wallhaven<'a>(&'a self, c: SekaiPalette) -> Element<'a, WallStudioMsg> {
        let search_input = text_input(
            "Cari Wallhaven (misal: anime, vocaloid, cyberpunk, landscape)...",
            &self.wallhaven_query,
        )
        .id(WALLHAVEN_SEARCH_ID)
        .on_input(WallStudioMsg::WallhavenQueryChanged)
        .on_submit(WallStudioMsg::WallhavenSubmit)
        .padding([7, 12])
        .size(12.0)
        .style(move |_, _| text_input::Style {
            background: Background::Color(c.surface_tile),
            border: Border {
                color: c.accent_mint,
                width: 1.4,
                radius: 11.0.into(),
            },
            icon: c.accent_mint,
            placeholder: c.ink_sub,
            value: c.ink,
            selection: Color {
                a: 0.35,
                ..c.accent_cyan
            },
        });

        let mut filter_row = row![].spacing(5).align_y(Alignment::Center);
        for &(key, lbl) in WALLHAVEN_SORTS {
            let act = self.wallhaven_sort == key;
            filter_row = filter_row.push(chip_toggle(
                lbl,
                act,
                self.wallhaven_busy,
                c,
                WallStudioMsg::WallhavenSetSort(key.to_string()),
            ));
        }
        filter_row = filter_row.push(Space::new().width(Length::Fill));
        for &(key, lbl) in WALLHAVEN_CATS {
            let act = self.wallhaven_category == key;
            filter_row = filter_row.push(chip_toggle(
                lbl,
                act,
                self.wallhaven_busy,
                c,
                WallStudioMsg::WallhavenSetCategory(key.to_string()),
            ));
        }

        let grid_el: Element<'a, WallStudioMsg> = if self.wallhaven_busy && self.wallhaven.items.is_empty()
        {
            container(
                column![
                    text("\u{e8b6}")
                        .font(MS_FONT)
                        .size(34.0)
                        .color(c.accent_mint),
                    text("Memuat galeri Wallhaven.cc...")
                        .font(MED_FONT)
                        .size(12.5)
                        .color(c.ink_sub),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(292.0)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if !self.wallhaven.error.is_empty() && self.wallhaven.items.is_empty() {
            container(
                column![
                    text("\u{e2c1}")
                        .font(MS_FONT)
                        .size(34.0)
                        .color(c.coral),
                    text(self.wallhaven.error.as_str())
                        .font(MED_FONT)
                        .size(12.0)
                        .color(c.ink_sub),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(292.0)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if self.wallhaven.items.is_empty() {
            container(
                column![
                    text("\u{e3f4}")
                        .font(MS_FONT)
                        .size(34.0)
                        .color(c.accent_mint),
                    text("Tidak ada hasil Wallhaven. Coba kata kunci lain atau tekan CARI.")
                        .font(MED_FONT)
                        .size(12.0)
                        .color(c.ink_sub),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(292.0)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else {
            let mut grid = column![].spacing(10);
            for chunk in self.wallhaven.items.chunks(3) {
                let mut r = row![].spacing(10).width(Length::Fill);
                for item in chunk {
                    let saved = item.downloaded;
                    let thumb_el: Element<'a, WallStudioMsg> = if let Some(tp) = &item.thumb_path
                        && let Some(h) = self.wh_thumbs.get(tp)
                    {
                        image(h.clone())
                            .width(Length::Fill)
                            .height(104.0)
                            .content_fit(ContentFit::Cover)
                            .into()
                    } else {
                        container(
                            text("\u{e3f4}")
                                .font(MS_FONT)
                                .size(28.0)
                                .color(c.accent_mint),
                        )
                        .width(Length::Fill)
                        .height(104.0)
                        .center_x(Length::Fill)
                        .center_y(104.0)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            ..Default::default()
                        })
                        .into()
                    };

                    let mut badges = row![].spacing(4);
                    if !item.resolution.is_empty() {
                        badges = badges.push(sekai_chip_pill(
                            text(item.resolution.as_str())
                                .font(BOLD_FONT)
                                .size(8.2)
                                .color(c.ring_white)
                                .into(),
                            Background::Color(Color { a: 0.88, ..c.chip_fill }),
                            7.0,
                            [2, 5],
                            c,
                        ));
                    }
                    if saved {
                        badges = badges.push(sekai_chip_pill(
                            text("SAVED")
                                .font(BOLD_FONT)
                                .size(8.2)
                                .color(c.on_accent)
                                .into(),
                            Background::Color(c.green),
                            7.0,
                            [2, 5],
                            c,
                        ));
                    }

                    let preview_box = container(stack![thumb_el, container(badges).padding(5)])
                        .width(Length::Fill)
                        .height(104.0)
                        .clip(true)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(c.chip_fill)),
                            border: Border {
                                color: if saved {
                                    c.green
                                } else {
                                    Color {
                                        a: 0.45,
                                        ..c.surface_divider
                                    }
                                },
                                width: if saved { 1.8 } else { 1.2 },
                                radius: 11.0.into(),
                            },
                            ..Default::default()
                        });

                    // Saved cards are already local, so the action reads APPLY
                    // (no re-download) instead of the download glyph.
                    let action_lbl = if saved {
                        row![
                            text("APPLY")
                                .font(BOLD_FONT)
                                .size(9.5)
                                .color(c.green),
                            text("\u{e5ca}").font(MS_FONT).size(13.5).color(c.green),
                        ]
                        .spacing(3)
                        .align_y(Alignment::Center)
                    } else {
                        row![text("\u{f090}").font(MS_FONT).size(13.5).color(c.accent_mint)]
                    };
                    let caption = row![
                        text(format!("wh-{}", item.id))
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.ink),
                        Space::new().width(Length::Fill),
                        action_lbl,
                    ]
                    .align_y(Alignment::Center)
                    .padding([0, 2]);

                    let tile = button(column![preview_box, caption].spacing(4))
                        .width(Length::Fill)
                        .padding(5)
                        .on_press(WallStudioMsg::WallhavenDownload {
                            id: item.id.clone(),
                            url: item.url.clone(),
                        })
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    mix_col(c.surface_hover, c.accent_cyan, 0.22)
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if hov {
                                        c.accent_mint
                                    } else {
                                        Color {
                                            a: 0.28,
                                            ..c.surface_divider
                                        }
                                    },
                                    width: 1.1,
                                    radius: 13.0.into(),
                                },
                                ..Default::default()
                            }
                        });
                    r = r.push(tile);
                }
                for _ in chunk.len()..3 {
                    r = r.push(Space::new().width(Length::Fill));
                }
                grid = grid.push(r);
            }
            scrollable(grid)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(292.0)
                .width(Length::Fill)
                .into()
        };

        // Page currently shown comes from the last result set; Prev must step
        // backward from it, never forward from a stale in-flight request page.
        let cur_page = self.wallhaven.page.max(1);
        let last_page = self.wallhaven.last_page.max(1);
        let prev_btn = chip_toggle(
            "← Prev",
            false,
            self.wallhaven_busy || cur_page <= 1,
            c,
            WallStudioMsg::WallhavenPage(cur_page.saturating_sub(1).max(1)),
        );
        let next_btn = chip_toggle(
            "Next →",
            false,
            self.wallhaven_busy || cur_page >= last_page,
            c,
            WallStudioMsg::WallhavenPage(cur_page + 1),
        );
        let pager = row![
            prev_btn,
            Space::new().width(Length::Fill),
            text(format!(
                "Hal {cur_page} / {last_page} · {} hasil",
                self.wallhaven.total
            ))
            .font(BOLD_FONT)
            .size(10.5)
            .color(c.ink_sub),
            Space::new().width(Length::Fill),
            next_btn,
        ]
        .align_y(Alignment::Center);

        column![search_input, filter_row, grid_el, pager]
            .spacing(8)
            .into()
    }

    fn view_themes<'a>(&'a self, palette: &ThemePalette, c: SekaiPalette) -> Element<'a, WallStudioMsg> {
        let mut mode_row = row![
            text("LUMINANSI")
                .font(BOLD_FONT)
                .size(10.0)
                .color(c.ink_sub),
            Space::new().width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for &(id, lbl) in THEME_MODES {
            let act = self.theme_mode == id;
            mode_row = mode_row.push(chip_toggle(
                lbl,
                act,
                false,
                c,
                WallStudioMsg::SetThemeMode(id.to_string()),
            ));
        }

        let mode_bar = container(mode_row)
            .width(Length::Fill)
            .padding([8, 12])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.35,
                        ..c.surface_divider
                    },
                    width: 1.1,
                    radius: 12.0.into(),
                },
                ..Default::default()
            });

        // 3x3 Theme Presets Grid (Matugen + 6 SEKAI Units + Samsung Titanium + Mono) + Custom card
        let mut grid = column![].spacing(8);
        let grid_presets = &THEME_PRESETS[..THEME_PRESETS.len().saturating_sub(1)];
        let custom_meta = THEME_PRESETS.last();
        for chunk in grid_presets.chunks(3) {
            let mut r = row![].spacing(8).width(Length::Fill);
            for meta in chunk {
                let active = self.theme_preset == meta.id;
                let dot_cols: [Color; 3] = if meta.id == "matugen" {
                    [
                        hex_color(&palette.primary),
                        hex_color(&palette.light_accent),
                        hex_color(&palette.tertiary),
                    ]
                } else {
                    [
                        hex_color(meta.dots[0]),
                        hex_color(meta.dots[1]),
                        hex_color(meta.dots[2]),
                    ]
                };

                let mut dots = row![].spacing(4).align_y(Alignment::Center);
                for col in dot_cols {
                    dots = dots.push(container(Space::new().width(12.0).height(12.0)).style(
                        move |_| container::Style {
                            background: Some(Background::Color(col)),
                            border: Border {
                                color: c.ring_white,
                                width: 1.1,
                                radius: 6.0.into(),
                            },
                            ..Default::default()
                        },
                    ));
                }

                let top_r = row![
                    dots,
                    Space::new().width(Length::Fill),
                    if active {
                        text("\u{e5ca}")
                            .font(MS_FONT)
                            .size(14.0)
                            .color(if palette.is_dark { c.accent_mint } else { c.line })
                    } else {
                        text("").size(10.0)
                    }
                ]
                .align_y(Alignment::Center);

                let card_btn = button(
                    column![
                        top_r,
                        text(meta.name)
                            .font(BOLD_FONT)
                            .size(11.5)
                            .color(if active {
                                if palette.is_dark { c.accent_mint } else { c.line }
                            } else {
                                c.ink
                            }),
                        text(meta.tagline)
                            .font(MED_FONT)
                            .size(9.5)
                            .color(c.ink_sub),
                    ]
                    .spacing(3),
                )
                .width(Length::Fill)
                .padding([9, 10])
                .on_press(WallStudioMsg::SetThemePreset(meta.id.to_string()))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if active {
                            mix_col(c.surface_hover, c.accent_mint, 0.18)
                        } else if hov {
                            mix_col(c.surface_hover, c.accent_cyan, 0.18)
                        } else {
                            c.surface_hover
                        })),
                        border: Border {
                            color: if active {
                                c.accent_mint
                            } else if hov {
                                c.ring_white
                            } else {
                                Color {
                                    a: 0.35,
                                    ..c.surface_divider
                                }
                            },
                            width: if active { 1.8 } else { 1.1 },
                            radius: 13.0.into(),
                        },
                        ..Default::default()
                    }
                });
                r = r.push(card_btn);
            }
            grid = grid.push(r);
        }
        if let Some(meta) = custom_meta {
            let active = self.theme_preset == meta.id;
            let dot_cols: [Color; 3] = if self.custom_palette.len() >= 3 {
                [
                    hex_color(&self.custom_palette[0]),
                    hex_color(&self.custom_palette[1]),
                    hex_color(&self.custom_palette[2]),
                ]
            } else {
                [
                    hex_color(meta.dots[0]),
                    hex_color(meta.dots[1]),
                    hex_color(meta.dots[2]),
                ]
            };
            let mut dots = row![].spacing(4).align_y(Alignment::Center);
            for col in dot_cols {
                dots = dots.push(container(Space::new().width(12.0).height(12.0)).style(
                    move |_| container::Style {
                        background: Some(Background::Color(col)),
                        border: Border {
                            color: c.ring_white,
                            width: 1.1,
                            radius: 6.0.into(),
                        },
                        ..Default::default()
                    },
                ));
            }
            let custom_btn = button(
                row![
                    dots,
                    text(meta.name)
                        .font(BOLD_FONT)
                        .size(11.5)
                        .color(if active {
                            if palette.is_dark { c.accent_mint } else { c.line }
                        } else {
                            c.ink
                        }),
                    text(meta.tagline)
                        .font(MED_FONT)
                        .size(9.5)
                        .color(c.ink_sub),
                    Space::new().width(Length::Fill),
                    if active {
                        text("\u{e5ca}")
                            .font(MS_FONT)
                            .size(14.0)
                            .color(if palette.is_dark { c.accent_mint } else { c.line })
                    } else {
                        text("").size(10.0)
                    },
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .on_press(WallStudioMsg::SetThemePreset(meta.id.to_string()))
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if active {
                        mix_col(c.surface_hover, c.accent_mint, 0.18)
                    } else if hov {
                        mix_col(c.surface_hover, c.accent_cyan, 0.18)
                    } else {
                        c.surface_hover
                    })),
                    border: Border {
                        color: if active {
                            c.accent_mint
                        } else if hov {
                            c.ring_white
                        } else {
                            Color {
                                a: 0.35,
                                ..c.surface_divider
                            }
                        },
                        width: if active { 1.8 } else { 1.1 },
                        radius: 13.0.into(),
                    },
                    ..Default::default()
                }
            });
            grid = grid.push(custom_btn);
        }

        // Custom 5-Swatch Deck + Shuffle Custom + Vesktop/Apps Sync indicator
        let labels = ["RIM", "ACC1", "ACC2", "TERT", "DEEP"];
        let mut custom_row = row![
            text("CUSTOM 5")
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ink_sub),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        for (i, lbl) in labels.iter().enumerate() {
            let hex = self
                .custom_palette
                .get(i)
                .map(String::as_str)
                .unwrap_or("#107c7c");
            custom_row = custom_row.push(swatch_badge(lbl, hex_color(hex), c));
        }
        custom_row = custom_row
            .push(Space::new().width(Length::Fill))
            .push(chip_toggle(
                "Acak Custom",
                self.theme_preset == "custom",
                false,
                c,
                WallStudioMsg::ShuffleCustomPalette,
            ));

        let sync_hint = row![
            text("\u{e86c}")
                .font(MS_FONT)
                .size(14.0)
                .color(c.green),
            text("Auto-sync aktif: Vesktop/Vencord CSS · Alacritty · Zed · Fish · Fuzzel · Niri")
                .font(MED_FONT)
                .size(10.0)
                .color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let custom_deck = container(column![custom_row, sync_hint].spacing(7))
            .width(Length::Fill)
            .padding([9, 11])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: Color {
                        a: 0.35,
                        ..c.surface_divider
                    },
                    width: 1.1,
                    radius: 13.0.into(),
                },
                ..Default::default()
            });

        column![mode_bar, grid, custom_deck].spacing(9).into()
    }
}

fn swatch_badge<'a>(lbl: &'static str, col: Color, c: SekaiPalette) -> Element<'a, WallStudioMsg> {
    container(
        row![
            container(Space::new().width(12.0).height(12.0)).style(move |_| container::Style {
                background: Some(Background::Color(col)),
                border: Border {
                    color: c.ring_white,
                    width: 1.1,
                    radius: 6.0.into(),
                },
                ..Default::default()
            }),
            text(lbl).font(BOLD_FONT).size(9.5).color(c.ink),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([4, 8])
    .style(move |_| container::Style {
        background: Some(Background::Color(c.surface_tile)),
        border: Border {
            color: Color {
                a: 0.45,
                ..c.surface_divider
            },
            width: 1.0,
            radius: 9.0.into(),
        },
        ..Default::default()
    })
    .into()
}

/// Formats an Iced `Color` as a crisp `#RRGGBB` sticker tag.
fn hex_tag(col: Color) -> String {
    let r = (col.r * 255.0).round().clamp(0.0, 255.0) as u8;
    let g = (col.g * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = (col.b * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn chip_toggle<'a>(
    label: &'a str,
    active: bool,
    disabled: bool,
    c: SekaiPalette,
    msg: WallStudioMsg,
) -> Element<'a, WallStudioMsg> {
    // Dimmed + inert while a Wallhaven request is in flight, so no duplicate
    // stale requests can be fired from sort/category/pager chips.
    let fg = if disabled {
        Color {
            a: 0.5,
            ..c.ink
        }
    } else if active {
        c.on_accent
    } else {
        c.ink
    };
    button(
        text(label)
            .font(BOLD_FONT)
            .size(10.0)
            .color(fg),
    )
    .padding([5, 10])
    .on_press_maybe((!disabled).then_some(msg))
    .style(move |_, st| {
        let hov = !disabled && matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if disabled {
                c.surface_tile
            } else if active {
                c.accent_mint
            } else if hov {
                mix_col(c.surface_tile, c.accent_cyan, 0.24)
            } else {
                c.surface_tile
            })),
            border: Border {
                color: if active {
                    c.line
                } else {
                    c.surface_divider
                },
                width: if active { 1.4 } else { 1.0 },
                radius: 9.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}
