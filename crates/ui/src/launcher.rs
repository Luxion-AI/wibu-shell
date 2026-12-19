use crate::calc::evaluate_calc;
use crate::config::local_clock_string;
use crate::theme::{Bezel25D, hex_color};
use iced::widget::canvas::{self, Canvas};
use iced::widget::{
    Column, Row, Space, button, column, container, image, row, scrollable, svg, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use std::collections::HashMap;
use wibu_proto::{AppEntry, AppKind, ThemePalette};

pub const GRID_COLS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherFilter {
    All,
    Desktop,
    Web,
    Panel,
}

impl LauncherFilter {
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Desktop,
            Self::Desktop => Self::Web,
            Self::Web => Self::Panel,
            Self::Panel => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Desktop => "Apps",
            Self::Web => "Web",
            Self::Panel => "Niri",
        }
    }
}

#[derive(Debug, Clone)]
pub enum CachedIcon {
    Raster(image::Handle),
    Vector(svg::Handle),
}

#[derive(Debug, Clone)]
pub enum LauncherAction {
    QueryChanged(String),
    FilterSelected(LauncherFilter),
    ActivateIndex(usize),
    LaunchSelected,
    CopyCalc(String),
    Tilt(f32),
    Close,
}

pub struct LauncherState {
    pub apps: Vec<AppEntry>,
    pub icons: HashMap<String, CachedIcon>,
    pub query: String,
    pub filter: LauncherFilter,
    pub selected_idx: usize,
    pub input_id: iced::widget::Id,
}

impl LauncherState {
    pub fn new(apps: Vec<AppEntry>) -> Self {
        let icons = build_icon_cache(&apps);
        Self {
            apps,
            icons,
            query: String::new(),
            filter: LauncherFilter::All,
            selected_idx: 0,
            input_id: iced::widget::Id::unique(),
        }
    }

    pub fn set_apps(&mut self, apps: Vec<AppEntry>) {
        self.icons = build_icon_cache(&apps);
        self.apps = apps;
        self.clamp_selection();
    }

    pub fn filtered(&self) -> Vec<&AppEntry> {
        let q = self.query.trim().to_ascii_lowercase();
        let terms: Vec<&str> = q.split_whitespace().collect();

        let mut scored: Vec<(i32, &AppEntry)> = self
            .apps
            .iter()
            .filter(|app| match self.filter {
                LauncherFilter::All => true,
                LauncherFilter::Desktop => app.kind == AppKind::Desktop,
                LauncherFilter::Web => app.kind == AppKind::Web,
                LauncherFilter::Panel => app.kind == AppKind::Panel,
            })
            .filter_map(|app| {
                if terms.is_empty() {
                    return Some((0, app));
                }
                let score = score_entry(app, &q, &terms)?;
                Some((score, app))
            })
            .collect();

        if !terms.is_empty() {
            scored.sort_by(|(sa, a), (sb, b)| {
                sb.cmp(sa)
                    .then_with(|| b.launch_count.cmp(&a.launch_count))
                    .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            });
        }
        scored.into_iter().map(|(_, e)| e).collect()
    }

    pub fn clamp_selection(&mut self) {
        let len = self.filtered().len();
        if len == 0 {
            self.selected_idx = 0;
        } else if self.selected_idx >= len {
            self.selected_idx = len - 1;
        }
    }

    pub fn move_selection(&mut self, dx: isize, dy: isize) {
        let len = self.filtered().len();
        if len == 0 {
            self.selected_idx = 0;
            return;
        }
        let delta = dx + dy * (GRID_COLS as isize);
        let cur = self.selected_idx as isize;
        let next = cur + delta;
        if next >= 0 && (next as usize) < len {
            self.selected_idx = next as usize;
        } else if delta > 0 && dy != 0 {
            self.selected_idx = len - 1;
        }
    }

    pub fn selected_entry(&self) -> Option<&AppEntry> {
        let items = self.filtered();
        items.get(self.selected_idx).copied()
    }
}

fn build_icon_cache(apps: &[AppEntry]) -> HashMap<String, CachedIcon> {
    let mut map = HashMap::with_capacity(apps.len());
    for app in apps {
        if let Some(path) = &app.icon_path {
            let low = path.to_ascii_lowercase();
            let handle = if low.ends_with(".svg") {
                CachedIcon::Vector(svg::Handle::from_path(path))
            } else {
                CachedIcon::Raster(image::Handle::from_path(path))
            };
            map.insert(app.id.clone(), handle);
        }
    }
    map
}

fn score_entry(app: &AppEntry, full_q: &str, terms: &[&str]) -> Option<i32> {
    let name_low = app.name.to_ascii_lowercase();
    let kw_low = app.keywords.to_ascii_lowercase();
    for term in terms {
        if !name_low.contains(term) && !kw_low.contains(term) {
            return None;
        }
    }
    let mut score = 10;
    if name_low == full_q {
        score += 500;
    } else if name_low.starts_with(full_q) {
        score += 240;
    } else if name_low.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(full_q)) {
        score += 140;
    } else if name_low.contains(full_q) {
        score += 80;
    }
    if app.kind == AppKind::Panel {
        score += 6;
    }
    Some(score)
}

fn compact_name(name: &str, max_chars: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max_chars {
        name.to_string()
    } else {
        let mut s: String = chars.into_iter().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn filter_chip<'a>(
    filter: LauncherFilter,
    active: bool,
    mint: Color,
    surf_var: Color,
    ink: Color,
    border: Color,
) -> Element<'a, LauncherAction> {
    button(text(filter.label()).size(12).color(ink))
        .padding([5, 12])
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if active {
                mint
            } else if hovered {
                Color::from_rgba(mint.r, mint.g, mint.b, 0.35)
            } else {
                surf_var
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: ink,
                border: Border {
                    color: border,
                    width: if active { 2.2 } else { 1.6 },
                    radius: 999.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(LauncherAction::FilterSelected(filter))
        .into()
}

fn kind_badge_label(kind: AppKind) -> &'static str {
    match kind {
        AppKind::Desktop => "App",
        AppKind::Web => "Web",
        AppKind::Panel => "Niri",
    }
}

fn render_tile_icon<'a>(
    app: &'a AppEntry,
    cached: Option<&'a CachedIcon>,
    mint: Color,
    surf_var: Color,
    ink: Color,
    border: Color,
) -> Element<'a, LauncherAction> {
    if let Some(icon) = cached {
        return match icon {
            CachedIcon::Raster(h) => container(image(h.clone()).width(40).height(40))
                .width(44)
                .height(44)
                .center_x(Length::Fixed(44.0))
                .center_y(Length::Fixed(44.0))
                .into(),
            CachedIcon::Vector(h) => container(svg(h.clone()).width(38).height(38))
                .width(44)
                .height(44)
                .center_x(Length::Fixed(44.0))
                .center_y(Length::Fixed(44.0))
                .into(),
        };
    }

    let initial = app
        .name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('W');
    let fill = match app.kind {
        AppKind::Desktop => surf_var,
        AppKind::Web => mint,
        AppKind::Panel => Color::from_rgb8(0xfd, 0xe6, 0x8a),
    };
    container(text(initial.to_string()).size(20).color(ink))
        .width(42)
        .height(42)
        .center_x(Length::Fixed(42.0))
        .center_y(Length::Fixed(42.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: border,
                width: 1.8,
                radius: 13.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub fn view_launcher<'a>(
    state: &'a LauncherState,
    palette: &ThemePalette,
    depth_tilt: f32,
    depth_mode: &str,
    cache: &'a canvas::Cache,
) -> Element<'a, LauncherAction> {
    let border_col = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let body_col = hex_color(&palette.deep);
    let screen_col = hex_color(&palette.light_surface);
    let surf_var = hex_color(&palette.light_surface_var);
    let mint = hex_color(&palette.primary);
    let ink = border_col;

    let tilt = if depth_mode == "flat" { 0.0 } else { depth_tilt };
    let side_w = if tilt.abs() < 0.01 {
        0.0
    } else {
        (tilt.abs() * 14.0).max(5.0)
    };
    let left_pad = 26.0 + if tilt > 0.0 { side_w } else { 0.0 };
    let right_pad = 28.0 + if tilt < 0.0 { side_w } else { 0.0 };

    let filtered = state.filtered();
    let calc_result = evaluate_calc(&state.query);
    let clock = local_clock_string();

    let bg = Canvas::new(Bezel25D {
        tilt,
        body_col,
        screen_col,
        border_col,
        shadow_col,
        accent_col: mint,
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    // Top ROG status strip
    let close_btn = button(text("✕").size(13).color(ink))
        .padding([4, 10])
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered { mint } else { surf_var })),
                text_color: ink,
                border: Border {
                    color: border_col,
                    width: 1.8,
                    radius: 999.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(LauncherAction::Close);

    let top_bar = row![
        container(text(format!("APPS · {}", filtered.len())).size(11).color(ink))
            .padding([4, 10])
            .style(move |_| container::Style {
                background: Some(Background::Color(mint)),
                border: Border {
                    color: border_col,
                    width: 1.8,
                    radius: 999.0.into(),
                },
                ..Default::default()
            }),
        container(text(clock).size(12).color(ink))
            .width(Length::Fill)
            .center_x(Length::Fill),
        button(text("◁").size(11).color(ink))
            .padding([4, 7])
            .style(move |_, _| button::Style {
                background: Some(Background::Color(surf_var)),
                text_color: ink,
                border: Border {
                    color: border_col,
                    width: 1.5,
                    radius: 999.0.into(),
                },
                ..Default::default()
            })
            .on_press(LauncherAction::Tilt(depth_tilt - 0.35)),
        button(text("▷").size(11).color(ink))
            .padding([4, 7])
            .style(move |_, _| button::Style {
                background: Some(Background::Color(surf_var)),
                text_color: ink,
                border: Border {
                    color: border_col,
                    width: 1.5,
                    radius: 999.0.into(),
                },
                ..Default::default()
            })
            .on_press(LauncherAction::Tilt(depth_tilt + 0.35)),
        close_btn,
    ]
    .spacing(5)
    .align_y(Alignment::Center);

    // Search input pill
    let search_input = text_input("Search apps, =math, web, niri...", &state.query)
        .id(state.input_id.clone())
        .on_input(LauncherAction::QueryChanged)
        .on_submit(LauncherAction::LaunchSelected)
        .size(14)
        .padding([8, 12])
        .style(move |_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: Background::Color(if focused { Color::WHITE } else { surf_var }),
                border: Border {
                    color: border_col,
                    width: if focused { 2.4 } else { 1.8 },
                    radius: 999.0.into(),
                },
                icon: ink,
                placeholder: Color::from_rgba(ink.r, ink.g, ink.b, 0.55),
                value: ink,
                selection: mint,
            }
        });

    // Category filter pills
    let filters = row![
        filter_chip(LauncherFilter::All, state.filter == LauncherFilter::All, mint, surf_var, ink, border_col),
        filter_chip(LauncherFilter::Desktop, state.filter == LauncherFilter::Desktop, mint, surf_var, ink, border_col),
        filter_chip(LauncherFilter::Web, state.filter == LauncherFilter::Web, mint, surf_var, ink, border_col),
        filter_chip(LauncherFilter::Panel, state.filter == LauncherFilter::Panel, mint, surf_var, ink, border_col),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut header_col = column![top_bar, search_input, filters].spacing(9);

    if let Some(res) = calc_result {
        let copy_res = res.clone();
        let calc_card = button(
            row![
                text("CALC").size(11).color(ink),
                text(format!("= {res}")).size(15).color(ink).width(Length::Fill),
                text("Copy").size(11).color(ink),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 14])
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hovered { Color::WHITE } else { mint })),
                text_color: ink,
                border: Border {
                    color: border_col,
                    width: 2.2,
                    radius: 16.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(LauncherAction::CopyCalc(copy_res));
        header_col = header_col.push(calc_card);
    }

    // 4-column app grid
    let grid: Element<'a, LauncherAction> = if filtered.is_empty() {
        container(
            column![
                text("No matching apps").size(15).color(ink),
                text("Try another keyword or clear search").size(12).color(Color::from_rgba(ink.r, ink.g, ink.b, 0.65)),
            ]
            .spacing(4)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    } else {
        let mut grid_col = Column::new().spacing(8).width(Length::Fill);
        let mut idx = 0usize;
        for chunk in filtered.chunks(GRID_COLS) {
            let mut r = Row::new().spacing(8).width(Length::Fill);
            for app in chunk {
                let tile_idx = idx;
                let selected = tile_idx == state.selected_idx;
                let icon_elem = render_tile_icon(
                    app,
                    state.icons.get(&app.id),
                    mint,
                    surf_var,
                    ink,
                    border_col,
                );
                let label = text(compact_name(&app.name, 13))
                    .size(11)
                    .color(ink);

                let tile = button(
                    column![icon_elem, label]
                        .spacing(5)
                        .align_x(Alignment::Center),
                )
                .width(Length::FillPortion(1))
                .height(84)
                .padding([8, 4])
                .style(move |_, status| {
                    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    let bg = if selected {
                        mint
                    } else if hovered {
                        surf_var
                    } else {
                        Color::from_rgba(surf_var.r, surf_var.g, surf_var.b, 0.48)
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: ink,
                        border: Border {
                            color: if selected || hovered {
                                border_col
                            } else {
                                Color::from_rgba(border_col.r, border_col.g, border_col.b, 0.35)
                            },
                            width: if selected { 2.4 } else { 1.4 },
                            radius: 18.0.into(),
                        },
                        ..Default::default()
                    }
                })
                .on_press(LauncherAction::ActivateIndex(tile_idx));

                r = r.push(tile);
                idx += 1;
            }
            for _ in chunk.len()..GRID_COLS {
                r = r.push(Space::new().width(Length::FillPortion(1)));
            }
            grid_col = grid_col.push(r);
        }

        scrollable(container(grid_col).padding([2, 4]))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    // Footer status preview
    let footer_text = if let Some(sel) = filtered.get(state.selected_idx) {
        if sel.launch_count > 0 {
            format!("{} · {} · {} launches", sel.name, kind_badge_label(sel.kind), sel.launch_count)
        } else {
            format!("{} · {}", sel.name, kind_badge_label(sel.kind))
        }
    } else {
        "Enter to launch · Esc to close".to_string()
    };

    let footer = container(
        row![
            text(compact_name(&footer_text, 44)).size(11).color(ink).width(Length::Fill),
            text("↑↓←→ Enter").size(10).color(Color::from_rgba(ink.r, ink.g, ink.b, 0.65)),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([6, 12])
    .style(move |_| container::Style {
        background: Some(Background::Color(surf_var)),
        border: Border {
            color: border_col,
            width: 1.5,
            radius: 999.0.into(),
        },
        ..Default::default()
    });

    let content = container(column![header_col, grid, footer].spacing(10).height(Length::Fill))
        .padding(Padding {
            top: 34.0,
            right: right_pad,
            bottom: 22.0,
            left: left_pad,
        })
        .width(Length::Fill)
        .height(Length::Fill);

    iced::widget::stack![bg, content].into()
}
