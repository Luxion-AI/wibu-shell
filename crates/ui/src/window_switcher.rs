//! Wave G — Visual `Alt+Tab` Window Switcher (`wibu-ctl ui switcher [prev]` / `Alt+Tab`).
//!
//! Displays an MRU-ordered horizontal strip of live Niri windows across workspaces and monitors,
//! complete with real desktop app icons, workspace/output badges, floating/urgent tags, and
//! instant keyboard (`Tab`/`←`/`→`/`Enter`/`Delete`/`Esc`) + mouse control.

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::config::{ActiveAppIcon, load_app_icon_handle, match_app_icon_path};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_pill_btn, sekai_plate, sticker_text,
};
use iced::widget::{
    Space, button, column, container, float, image, mouse_area, row, scrollable, stack, svg, text,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Vector};
use std::collections::HashMap;
use std::time::Instant;
use wibu_proto::{AppEntry, NiriSnapshot, NiriWindowInfo, ThemePalette};

const OPEN_SECS: f32 = 0.20;
const CLOSE_SECS: f32 = 0.15;

#[derive(Debug, Clone)]
pub enum SwitcherMsg {
    Noop,
    Close,
    Activate(u64),
    ActivateSelected,
    CloseWindow(u64),
    CloseSelected,
}

#[derive(Debug, Clone)]
pub struct SwitcherEntry {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub ws_label: String,
    pub is_focused: bool,
    pub is_floating: bool,
    pub is_urgent: bool,
}

pub struct WindowSwitcherState {
    pub entries: Vec<SwitcherEntry>,
    pub selected: usize,
    pub icons: HashMap<String, ActiveAppIcon>,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for WindowSwitcherState {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowSwitcherState {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            selected: 0,
            icons: HashMap::new(),
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    /// Rebuilds the ordered window list using MRU focus history and populates real app icons.
    pub fn sync_windows(
        &mut self,
        niri: &NiriSnapshot,
        mru: &[u64],
        apps: &[AppEntry],
        select_second: bool,
    ) {
        let prev_sel_id = self.entries.get(self.selected).map(|e| e.id);
        let ordered = build_mru_entries(niri, mru);
        for e in &ordered {
            let key = e.app_id.to_ascii_lowercase();
            if !key.is_empty() && !self.icons.contains_key(&key) {
                // Only cache resolved Png/Svg icons; never cache None so a
                // later app-list refresh can still resolve the icon.
                if let Some(path) = match_app_icon_path(apps, &e.app_id) {
                    let icon = load_app_icon_handle(&path);
                    if matches!(icon, ActiveAppIcon::Png(_) | ActiveAppIcon::Svg(_)) {
                        self.icons.insert(key, icon);
                    }
                }
            }
        }
        self.entries = ordered;
        if self.entries.is_empty() {
            self.selected = 0;
        } else if select_second {
            self.selected = if self.entries.len() > 1 { 1 } else { 0 };
        } else if let Some(pid) = prev_sel_id
            && let Some(idx) = self.entries.iter().position(|e| e.id == pid)
        {
            self.selected = idx;
        } else {
            self.selected = self.selected.min(self.entries.len() - 1);
        }
    }

    /// Drops the cached app-icon handles (mirrors the Dock API) so the daemon
    /// can force a fresh icon resolution after an app-list refresh.
    pub fn clear_icon_cache(&mut self) {
        self.icons.clear();
    }

    pub fn start_open(&mut self) {
        self.close_started = None;
        self.open_started = Some(Instant::now());
        self.progress = 0.0;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.progress == 0.0 && self.open_started.is_some() && self.close_started.is_none() {
            self.open_started = Some(now);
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
        self.open_started.is_some() || self.close_started.is_some()
    }

    pub fn step_anim(&mut self, now: Instant) -> bool {
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OPEN_SECS).clamp(0.0, 1.0);
            self.progress = ease_out_back(t, 0.72).clamp(0.0, 1.05);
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
                return true;
            }
        }
        false
    }

    pub fn step(&mut self, delta: i8) {
        if self.entries.is_empty() {
            self.selected = 0;
            return;
        }
        let n = self.entries.len() as isize;
        self.selected = ((self.selected as isize + isize::from(delta)).rem_euclid(n)) as usize;
    }

    pub fn selected_window_id(&self) -> Option<u64> {
        self.entries.get(self.selected).map(|e| e.id)
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, SwitcherMsg> {
        let c = SekaiPalette::from_theme(palette);
        let prog = self.progress.clamp(0.0, 1.05);
        let dim_a = 0.22 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 32.0;

        let card_w = ((self.entries.len().clamp(3, 5) as f32) * 182.0 + 48.0).clamp(580.0, 960.0);

        let close_btn = container(sekai_pill_btn(
            text("\u{e5cd}")
                .font(MS_FONT)
                .size(15.0)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            10.0,
            [4, 4],
            c,
            SwitcherMsg::Close,
        ))
        .width(32.0);

        let count_pill = sekai_chip_pill(
            text(format!("{} WINDOWS", self.entries.len()))
                .font(BOLD_FONT)
                .size(9.5)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            10.0,
            [3, 10],
            c,
        );

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                        text("WIBU WINDOW SWITCHER")
                            .font(BOLD_FONT)
                            .size(9.8)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        "Alt+Tab",
                        20.0,
                        126.0,
                        28.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                count_pill,
                close_btn,
            ]
            .spacing(8)
            .padding([6, 12])
            .align_y(Alignment::Center)
            .into(),
            64.0,
            c.accent_mint,
            c.accent_cyan,
            15.0,
            c,
        );

        let body: Element<'a, SwitcherMsg> = if self.entries.is_empty() {
            container(
                column![
                    text("\u{e069}").font(MS_FONT).size(30.0).color(c.ink_sub),
                    text("No open windows on this Niri workspace")
                        .font(BOLD_FONT)
                        .size(12.5)
                        .color(c.ink),
                ]
                .spacing(6)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([30, 16])
            .center_x(Length::Fill)
            .into()
        } else {
            let mut strip = row![].spacing(10).padding([4, 2]);
            for (idx, item) in self.entries.iter().enumerate() {
                let sel = idx == self.selected;
                let key = item.app_id.to_ascii_lowercase();
                let icon_el: Element<'a, SwitcherMsg> = match self.icons.get(&key) {
                    Some(ActiveAppIcon::Png(h)) => image(h.clone())
                        .width(42.0)
                        .height(42.0)
                        .content_fit(ContentFit::Contain)
                        .into(),
                    Some(ActiveAppIcon::Svg(h)) => svg(h.clone())
                        .width(42.0)
                        .height(42.0)
                        .content_fit(ContentFit::Contain)
                        .into(),
                    _ => container(
                        text(
                            item.app_id
                                .chars()
                                .next()
                                .unwrap_or('W')
                                .to_ascii_uppercase()
                                .to_string(),
                        )
                        .font(BOLD_FONT)
                        .size(19.0)
                        .color(if sel {
                            c.on_accent
                        } else {
                            c.accent_mint
                        }),
                    )
                    .width(42.0)
                    .height(42.0)
                    .center_x(42.0)
                    .center_y(42.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if sel {
                            c.accent_mint
                        } else {
                            c.chip_fill
                        })),
                        border: Border {
                            color: c.ring_white,
                            width: 1.4,
                            radius: 12.0.into(),
                        },
                        ..Default::default()
                    })
                    .into(),
                };

                let mut badge_row = row![
                    container(
                        text(item.ws_label.as_str())
                            .font(BOLD_FONT)
                            .size(8.6)
                            .color(if sel { c.on_accent } else { c.ink_sub }),
                    )
                    .padding([2, 6])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if sel {
                            c.accent_mint
                        } else {
                            c.surface_tile
                        })),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                ]
                .spacing(4)
                .align_y(Alignment::Center);

                if item.is_urgent {
                    badge_row = badge_row.push(
                        // `on_accent` keeps crisp contrast on coral in mono theme.
                        container(text("!").font(BOLD_FONT).size(8.6).color(c.on_accent))
                            .padding([2, 5])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.coral)),
                                border: Border {
                                    radius: 6.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                    );
                } else if item.is_focused {
                    badge_row = badge_row.push(
                        container(text("ACTIVE").font(BOLD_FONT).size(8.0).color(c.on_accent))
                            .padding([2, 5])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(c.green)),
                                border: Border {
                                    radius: 6.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                    );
                } else if item.is_floating {
                    badge_row = badge_row.push(
                        text("\u{e2c0}")
                            .font(MS_FONT)
                            .size(12.0)
                            .color(c.accent_cyan),
                    );
                }

                let close_win_btn = button(
                    text("\u{e5cd}").font(MS_FONT).size(12.0).color(if sel {
                        c.ink_sub
                    } else {
                        Color { a: 0.42, ..c.ink_sub }
                    }),
                )
                    .padding([2, 4])
                    .on_press(SwitcherMsg::CloseWindow(item.id))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(Background::Color(if hov {
                                mix_col(c.surface_tile, c.coral, 0.28)
                            } else {
                                Color::TRANSPARENT
                            })),
                            border: Border {
                                radius: 6.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    });

                let top_meta = row![badge_row, Space::new().width(Length::Fill), close_win_btn]
                    .align_y(Alignment::Center);

                let app_short = nice_app_name(&item.app_id, &item.title);
                let title_short = truncate_s(&item.title, 22);
                let win_id = item.id;

                let tile = button(
                    column![
                        top_meta,
                        container(icon_el)
                            .width(Length::Fill)
                            .padding([4, 0])
                            .center_x(Length::Fill),
                        text(truncate_s(&app_short, 16))
                            .font(BOLD_FONT)
                            .size(11.2)
                            .wrapping(text::Wrapping::None)
                            .color(c.ink),
                        text(title_short)
                            .font(MED_FONT)
                            .size(9.5)
                            .wrapping(text::Wrapping::None)
                            .color(c.ink_sub),
                    ]
                    .spacing(3)
                    .align_x(Alignment::Center),
                )
                .width(170.0)
                .height(134.0)
                .padding([8, 10])
                .on_press(SwitcherMsg::Activate(win_id))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if sel {
                            mix_col(c.surface_hover, c.accent_mint, 0.22)
                        } else if hov {
                            mix_col(c.surface_hover, c.accent_cyan, 0.14)
                        } else {
                            c.surface_hover
                        })),
                        border: Border {
                            color: if sel {
                                c.ring_white
                            } else if hov {
                                c.accent_cyan
                            } else {
                                c.line
                            },
                            width: if sel { 2.2 } else { 1.4 },
                            radius: 14.0.into(),
                        },
                        shadow: iced::Shadow {
                            color: c.line_shadow,
                            offset: Vector::new(0.0, if sel { 4.0 } else { 2.0 }),
                            blur_radius: 0.0,
                        },
                        ..Default::default()
                    }
                });

                strip = strip.push(tile);
            }

            scrollable(strip)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(5).scroller_width(5),
                ))
                .width(Length::Fill)
                .into()
        };

        let active_caption = self
            .entries
            .get(self.selected)
            .map(|e| {
                let app = nice_app_name(&e.app_id, &e.title);
                if app.eq_ignore_ascii_case(&e.title) {
                    truncate_s(&e.title, 66)
                } else {
                    format!("{app} — {}", truncate_s(&e.title, 58))
                }
            })
            .unwrap_or_else(|| "Nothing selected".into());

        let footer = row![
            sekai_diamond(6.0, c.accent_mint, Color::TRANSPARENT),
            text(active_caption).font(BOLD_FONT).size(10.5).color(c.ink),
            Space::new().width(Length::Fill),
            crate::sekai::sekai_keycap("Tab", c),
            text("select").font(MED_FONT).size(9.2).color(c.ink_sub),
            crate::sekai::sekai_keycap("Enter", c),
            text("focus").font(MED_FONT).size(9.2).color(c.ink_sub),
            crate::sekai::sekai_keycap("Del", c),
            text("close").font(MED_FONT).size(9.2).color(c.ink_sub),
            crate::sekai::sekai_keycap("Esc", c),
            text("exit").font(MED_FONT).size(9.2).color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let card = sekai_card(
            column![header, body, footer].spacing(10).into(),
            card_w,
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
        .on_press(SwitcherMsg::Close)
        .on_right_press(SwitcherMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(SwitcherMsg::Noop))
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
}

pub fn build_mru_entries(niri: &NiriSnapshot, mru: &[u64]) -> Vec<SwitcherEntry> {
    let ws_map: HashMap<u64, String> = niri
        .workspaces
        .iter()
        .map(|w| {
            let out = w.output.as_deref().unwrap_or("WS");
            (w.id, format!("WS {} · {}", w.idx, out))
        })
        .collect();

    let mut wins: Vec<&NiriWindowInfo> = niri.windows.iter().collect();
    wins.sort_by_key(|w| {
        let mru_rank = mru.iter().position(|&id| id == w.id).unwrap_or(usize::MAX);
        (
            !w.is_focused,
            mru_rank,
            w.workspace_id.unwrap_or(u64::MAX),
            w.id,
        )
    });

    wins.into_iter()
        .map(|w| {
            let app_id = w.app_id.clone().unwrap_or_else(|| "window".into());
            let title = w
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| nice_app_name(&app_id, ""));
            let ws_label = w
                .workspace_id
                .and_then(|id| ws_map.get(&id).cloned())
                .unwrap_or_else(|| "WS".into());
            SwitcherEntry {
                id: w.id,
                app_id,
                title,
                ws_label,
                is_focused: w.is_focused,
                is_floating: w.is_floating,
                is_urgent: w.is_urgent,
            }
        })
        .collect()
}

fn nice_app_name(app_id: &str, title: &str) -> String {
    let low = app_id.trim().to_ascii_lowercase();
    // Browser-PWA app IDs are raw hash namespaces (chrome-<hash>, brave-*,
    // vivaldi-*, chromium-*): collapse them to a clean "Web App" label —
    // the window title carries identity.
    if ["chrome-", "brave-", "vivaldi-", "chromium-"]
        .iter()
        .any(|p| low.starts_with(p))
        && !title.trim().is_empty()
    {
        return "Web App".to_string();
    }
    let raw = app_id.rsplit('.').next().unwrap_or(app_id).trim();
    if raw.is_empty() {
        return "App".into();
    }
    let mut chars = raw.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
        None => "App".into(),
    }
}

fn truncate_s(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wibu_proto::NiriWorkspaceInfo;

    #[test]
    fn orders_windows_by_focused_and_mru_and_wraps_selection() {
        let snap = NiriSnapshot {
            connected: true,
            focused_output: Some("eDP-1".into()),
            overview_open: false,
            workspaces: vec![NiriWorkspaceInfo {
                id: 1,
                idx: 1,
                name: None,
                output: Some("eDP-1".into()),
                is_active: true,
                is_focused: true,
            }],
            windows: vec![
                NiriWindowInfo {
                    id: 10,
                    title: Some("Alpha".into()),
                    app_id: Some("alacritty".into()),
                    workspace_id: Some(1),
                    is_focused: false,
                    ..Default::default()
                },
                NiriWindowInfo {
                    id: 20,
                    title: Some("Beta".into()),
                    app_id: Some("firefox".into()),
                    workspace_id: Some(1),
                    is_focused: true,
                    ..Default::default()
                },
                NiriWindowInfo {
                    id: 30,
                    title: Some("Gamma".into()),
                    app_id: Some("vesktop".into()),
                    workspace_id: Some(1),
                    is_focused: false,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut st = WindowSwitcherState::new();
        st.sync_windows(&snap, &[20, 30, 10], &[], true);
        assert_eq!(
            st.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
            vec![20, 30, 10]
        );
        assert_eq!(st.selected, 1);
        assert_eq!(st.selected_window_id(), Some(30));
        st.step(1);
        assert_eq!(st.selected_window_id(), Some(10));
        st.step(1);
        assert_eq!(st.selected_window_id(), Some(20));
        st.step(-1);
        assert_eq!(st.selected_window_id(), Some(10));
    }
}
