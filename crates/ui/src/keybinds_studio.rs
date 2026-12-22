//! Wave D — Live Niri Keybind Cheatsheet (`Mod+Slash` / `wibu-ctl ui keybinds`).
//! Parses `~/.config/niri/cfg/keybinds.kdl` (with `~/.config/niri/config.kdl` fallback),
//! groups bindings by section, supports instant search + modifier filter chips, and
//! can execute any binding directly in 1 click!

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_diamond, sekai_pill_btn,
    sekai_plate, sticker_text,
};
use iced::widget::{
    Space, button, column, container, float, mouse_area, row, scrollable, stack, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Vector};
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;
use wibu_proto::ThemePalette;

const OPEN_SECS: f32 = 0.26;
const CLOSE_SECS: f32 = 0.18;
const CARD_W: f32 = 820.0;
pub const KEYBINDS_SEARCH_ID: &str = "wibu-keybinds-search";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeybindsViewMode {
    List,
    VisualMap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModFilter {
    All,
    Mod,
    Shift,
    Alt,
    Ctrl,
    Media,
}

impl ModFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Mod,
        Self::Shift,
        Self::Alt,
        Self::Ctrl,
        Self::Media,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Semua",
            Self::Mod => "Mod",
            Self::Shift => "Shift",
            Self::Alt => "Alt",
            Self::Ctrl => "Ctrl",
            Self::Media => "XF86 / Media",
        }
    }

    pub fn matches(self, combo: &str) -> bool {
        let low = combo.to_ascii_lowercase();
        let tokens: Vec<&str> = low.split('+').map(str::trim).collect();
        match self {
            Self::All => true,
            Self::Mod => tokens.contains(&"mod"),
            Self::Shift => tokens.contains(&"shift"),
            Self::Alt => tokens.contains(&"alt"),
            Self::Ctrl => tokens.contains(&"ctrl"),
            Self::Media => tokens.first().is_some_and(|t| t.starts_with("xf86")),
        }
    }
}

fn truncate_chars(s: &str, max: usize, ellipsis: &str) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push_str(ellipsis);
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindAction {
    Spawn(Vec<String>),
    NiriAction(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeybindEntry {
    pub category: String,
    pub combo: String,
    pub keys: Vec<String>,
    pub title: String,
    pub raw_action: String,
    pub action: Option<BindAction>,
}

#[derive(Debug, Clone)]
pub enum KeybindsMsg {
    Noop,
    Close,
    Refresh,
    QueryChanged(String),
    SetFilter(ModFilter),
    SetViewMode(KeybindsViewMode),
    SelectVisualKey(Option<String>),
    RunBind(usize),
}

pub struct KeybindsStudioState {
    pub entries: Vec<KeybindEntry>,
    pub query: String,
    pub filter: ModFilter,
    pub view_mode: KeybindsViewMode,
    pub selected_key: Option<String>,
    pub source_label: String,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for KeybindsStudioState {
    fn default() -> Self {
        Self::new()
    }
}

fn keybinds_kdl_paths() -> Vec<PathBuf> {
    let cfg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    vec![
        cfg.join("niri/cfg/keybinds.kdl"),
        cfg.join("niri/config.kdl"),
    ]
}

fn unquote_kdl_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            if !in_quotes {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if in_quotes {
            cur.push(ch);
        } else if ch.is_whitespace() || ch == ';' {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn prettify_action(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(';').trim();
    if let Some(rest) = trimmed.strip_prefix("spawn ") {
        let parts = unquote_kdl_args(rest);
        if !parts.is_empty() {
            return parts.join(" ");
        }
    }
    let clean = trimmed.replace('-', " ");
    let mut chars = clean.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
        None => "Action".into(),
    }
}

pub fn parse_niri_keybinds_kdl(raw: &str) -> Vec<KeybindEntry> {
    let mut out = Vec::new();
    let mut category = "Umum".to_string();
    let mut in_binds = !raw.contains("binds {");

    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() {
            continue;
        }
        if s.starts_with("binds") && s.contains('{') {
            in_binds = true;
            continue;
        }
        if !in_binds {
            continue;
        }
        if s == "}" {
            break;
        }
        if let Some(comment) = s.strip_prefix("//") {
            let cleaned = comment
                .trim()
                .trim_matches(|c: char| c == '─' || c == '-' || c == '=' || c == ' ')
                .trim();
            if !cleaned.is_empty()
                && !cleaned.starts_with("http")
                && !cleaned.eq_ignore_ascii_case("keybindings")
                && cleaned.chars().count() <= 46
            {
                category = cleaned.to_string();
            }
            continue;
        }

        let Some((lhs, rhs_full)) = s.split_once('{') else {
            continue;
        };
        let Some((action_inner, _)) = rhs_full.rsplit_once('}') else {
            continue;
        };
        let mut lhs_tokens = lhs.split_whitespace();
        let Some(combo) = lhs_tokens.next() else {
            continue;
        };
        if combo.starts_with("//") || combo == "binds" {
            continue;
        }

        // Extract optional hotkey-overlay-title="..."
        let title = if let Some(idx) = lhs.find("hotkey-overlay-title=\"") {
            let rest = &lhs[idx + "hotkey-overlay-title=\"".len()..];
            // Split at the terminating quote only — a backslash escapes the next
            // char so `\"` inside the string must not end the title.
            let mut escaped = false;
            let mut title = String::new();
            for ch in rest.chars() {
                if escaped {
                    escaped = false;
                    title.push(ch);
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    break;
                } else {
                    title.push(ch);
                }
            }
            let trimmed = title.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        } else {
            None
        };

        let raw_action = action_inner.trim().trim_end_matches(';').trim().to_string();
        if raw_action.is_empty() {
            continue;
        }

        let action = if let Some(rest) = raw_action.strip_prefix("spawn-sh ") {
            let parts = unquote_kdl_args(rest);
            parts
                .first()
                .map(|cmd| BindAction::Spawn(vec!["sh".into(), "-c".into(), cmd.clone()]))
        } else if let Some(rest) = raw_action.strip_prefix("spawn ") {
            let parts = unquote_kdl_args(rest);
            if parts.is_empty() {
                None
            } else {
                Some(BindAction::Spawn(parts))
            }
        } else {
            let parts = unquote_kdl_args(&raw_action);
            if parts.is_empty() {
                None
            } else {
                Some(BindAction::NiriAction(parts))
            }
        };

        let keys: Vec<String> = combo.split('+').map(str::to_string).collect();
        let display_title = title.unwrap_or_else(|| prettify_action(&raw_action));

        out.push(KeybindEntry {
            category: category.clone(),
            combo: combo.to_string(),
            keys,
            title: display_title,
            raw_action,
            action,
        });
    }
    out
}

pub fn execute_keybind(entry: &KeybindEntry) {
    let Some(act) = &entry.action else {
        return;
    };
    match act {
        BindAction::Spawn(args) => {
            if let Some((bin, rest)) = args.split_first() {
                let _ = Command::new(bin).args(rest).spawn();
            }
        }
        BindAction::NiriAction(args) => {
            let mut cmd = Command::new("niri");
            cmd.args(["msg", "action"]);
            cmd.args(args);
            let _ = cmd.spawn();
        }
    }
}

impl KeybindsStudioState {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            query: String::new(),
            filter: ModFilter::All,
            view_mode: KeybindsViewMode::List,
            selected_key: None,
            source_label: "~/.config/niri/cfg/keybinds.kdl".into(),
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn reload(&mut self) {
        for p in keybinds_kdl_paths() {
            if let Ok(raw) = std::fs::read_to_string(&p) {
                let parsed = parse_niri_keybinds_kdl(&raw);
                self.entries = parsed;
                self.source_label = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "keybinds.kdl".into());
                return;
            }
        }
    }

    pub fn start_open(&mut self) {
        self.reload();
        self.query.clear();
        self.filter = ModFilter::All;
        self.close_started = None;
        self.open_started = Some(Instant::now());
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
        self.open_started.is_some() || self.close_started.is_some()
    }

    pub fn step_anim(&mut self, now: Instant) -> bool {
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
                return true;
            }
        }
        false
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        let q = self.query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                self.filter.matches(&e.combo)
                    && (q.is_empty()
                        || e.combo.to_ascii_lowercase().contains(&q)
                        || e.title.to_ascii_lowercase().contains(&q)
                        || e.category.to_ascii_lowercase().contains(&q)
                        || e.raw_action.to_ascii_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, KeybindsMsg> {
        let c = SekaiPalette::from_theme(palette);
        let prog = self.progress.clamp(0.0, 1.06);
        let dim_a = 0.16 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 38.0;

        let filtered = self.filtered_indices();
        let count_lbl = format!("{} binds", filtered.len());

        let icon_btn = |cp: &'static str, msg: KeybindsMsg| {
            container(sekai_pill_btn(
                text(cp).font(MS_FONT).size(16.0).color(c.ring_white).into(),
                Background::Color(c.chip_fill),
                11.0,
                [4, 4],
                c,
                msg,
            ))
            .width(34.0)
        };

        let mode_btn = |lbl: &'static str, mode: KeybindsViewMode| {
            let act = self.view_mode == mode;
            button(text(lbl).font(BOLD_FONT).size(9.8).color(if act {
                c.on_accent
            } else {
                c.ring_white
            }))
            .padding([5, 11])
            .on_press(KeybindsMsg::SetViewMode(mode))
            .style(move |_, _| button::Style {
                background: Some(Background::Color(if act {
                    c.accent_mint
                } else {
                    c.chip_fill
                })),
                border: Border {
                    color: if act { c.line } else { c.ring_white },
                    width: 1.2,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
        };

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                        text("NIRI KEYBIND CHEATSHEET")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        count_lbl,
                        22.0,
                        180.0,
                        32.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                mode_btn("Daftar", KeybindsViewMode::List),
                mode_btn("Keyboard Visual", KeybindsViewMode::VisualMap),
                icon_btn("\u{e5d5}", KeybindsMsg::Refresh),
                icon_btn("\u{e5cd}", KeybindsMsg::Close),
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

        let search = text_input(
            "Cari shortcut, aplikasi, atau aksi Niri (misal: screenshot, lock, workspace)...",
            &self.query,
        )
        .id(KEYBINDS_SEARCH_ID)
        .on_input(KeybindsMsg::QueryChanged)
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

        let mut filters = row![].spacing(6).align_y(Alignment::Center);
        for f in ModFilter::ALL {
            let act = self.filter == f;
            filters = filters.push(
                button(text(f.label()).font(BOLD_FONT).size(10.0).color(if act {
                    c.on_accent
                } else {
                    c.ink
                }))
                .padding([5, 10])
                .on_press(KeybindsMsg::SetFilter(f))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if act {
                            c.accent_mint
                        } else if hov {
                            mix_col(c.surface_tile, c.accent_cyan, 0.24)
                        } else {
                            c.surface_tile
                        })),
                        border: Border {
                            color: if act { c.line } else { c.surface_divider },
                            width: if act { 1.4 } else { 1.0 },
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
        }

        // Group filtered items preserving file category order, rendered in crisp 2-column grid per category
        let mut board = column![].spacing(10).width(Length::Fill);
        if filtered.is_empty() {
            board = board.push(
                container(
                    column![
                        text("\u{e312}")
                            .font(MS_FONT)
                            .size(32.0)
                            .color(c.accent_mint),
                        text("Tidak ada keybind yang cocok dengan pencarian.")
                            .font(BOLD_FONT)
                            .size(12.5)
                            .color(c.ink),
                        text("Coba kata kunci lain atau reset filter modifier.")
                            .font(MED_FONT)
                            .size(10.5)
                            .color(c.ink_sub),
                        sekai_pill_btn(
                            text("Reset Filter")
                                .font(BOLD_FONT)
                                .size(11.0)
                                .color(c.on_accent)
                                .into(),
                            Background::Color(c.accent_mint),
                            11.0,
                            [6, 14],
                            c,
                            KeybindsMsg::SetFilter(ModFilter::All),
                        ),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(220.0)
                .center_x(Length::Fill)
                .center_y(220.0),
            );
        } else {
            let mut cat_order: Vec<&str> = Vec::new();
            for &idx in &filtered {
                let cat = self.entries[idx].category.as_str();
                if !cat_order.contains(&cat) {
                    cat_order.push(cat);
                }
            }

            for cat in cat_order {
                let cat_indices: Vec<usize> = filtered
                    .iter()
                    .copied()
                    .filter(|&i| self.entries[i].category == cat)
                    .collect();

                board = board.push(
                    row![
                        sekai_diamond(6.5, c.accent_mint, Color::TRANSPARENT),
                        text(cat.to_ascii_uppercase())
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(if palette.is_dark {
                                c.accent_mint
                            } else {
                                c.line
                            }),
                        text(format!("({})", cat_indices.len()))
                            .font(MED_FONT)
                            .size(9.5)
                            .color(c.ink_sub),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );

                for pair in cat_indices.chunks(2) {
                    let mut r = row![].spacing(8).width(Length::Fill);
                    for &idx in pair {
                        let e = &self.entries[idx];
                        let mut caps = row![].spacing(3).align_y(Alignment::Center);
                        for (ki, k) in e.keys.iter().enumerate() {
                            if ki > 0 {
                                caps =
                                    caps.push(text("+").font(BOLD_FONT).size(9.0).color(c.ink_sub));
                            }
                            let is_mod =
                                matches!(k.as_str(), "Mod" | "Ctrl" | "Alt" | "Shift" | "Super");
                            caps = caps.push(
                                container(
                                    text(k.as_str()).font(BOLD_FONT).size(9.2).color(if is_mod {
                                        c.on_accent
                                    } else {
                                        c.ink
                                    }),
                                )
                                .padding([2, 6])
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(if is_mod {
                                        c.accent_mint
                                    } else {
                                        c.surface_tile
                                    })),
                                    border: Border {
                                        color: if is_mod { c.line } else { c.surface_divider },
                                        width: 1.1,
                                        radius: 6.0.into(),
                                    },
                                    ..Default::default()
                                }),
                            );
                        }

                        let short_title: String = truncate_chars(&e.title, 34, "…");
                        let short_act: String = truncate_chars(&e.raw_action, 40, "…");

                        let item_btn = button(
                            row![
                                column![
                                    caps,
                                    text(short_title).font(BOLD_FONT).size(11.0).color(c.ink),
                                    text(short_act).font(MED_FONT).size(9.2).color(c.ink_sub),
                                ]
                                .spacing(3)
                                .width(Length::Fill),
                                container(
                                    text("\u{e037}")
                                        .font(MS_FONT)
                                        .size(16.0)
                                        .color(c.accent_mint),
                                )
                                .padding([0, 2]),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([8, 10])
                        .on_press(KeybindsMsg::RunBind(idx))
                        .style(move |_, st| {
                            let hov = matches!(st, button::Status::Hovered);
                            button::Style {
                                background: Some(Background::Color(if hov {
                                    mix_col(c.surface_hover, c.accent_cyan, 0.20)
                                } else {
                                    c.surface_hover
                                })),
                                border: Border {
                                    color: if hov {
                                        c.accent_mint
                                    } else {
                                        Color {
                                            a: 0.35,
                                            ..c.surface_divider
                                        }
                                    },
                                    width: 1.1,
                                    radius: 11.0.into(),
                                },
                                ..Default::default()
                            }
                        });
                        r = r.push(item_btn);
                    }
                    if pair.len() == 1 {
                        r = r.push(Space::new().width(Length::Fill));
                    }
                    board = board.push(r);
                }
            }
        }

        let main_view: Element<'a, KeybindsMsg> = if self.view_mode == KeybindsViewMode::VisualMap {
            self.view_visual_keyboard(&filtered, c)
        } else {
            scrollable(board)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(412.0)
                .width(Length::Fill)
                .into()
        };

        let footer = row![
            sekai_diamond(6.0, c.accent_cyan, Color::TRANSPARENT),
            text(format!(
                "Sumber live: {} · Klik kartu / keycap untuk lihat & jalankan · Esc: Tutup",
                self.source_label
            ))
            .font(MED_FONT)
            .size(10.0)
            .color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let card = sekai_card(
            column![header, search, filters, main_view, footer]
                .spacing(9)
                .into(),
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
        .on_press(KeybindsMsg::Close)
        .on_right_press(KeybindsMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(KeybindsMsg::Noop))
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

    fn view_visual_keyboard<'a>(
        &'a self,
        filtered: &[usize],
        c: SekaiPalette,
    ) -> Element<'a, KeybindsMsg> {
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for &idx in filtered {
            if let Some(e) = self.entries.get(idx) {
                for k in &e.keys {
                    let norm = normalize_key_token(k);
                    *counts.entry(norm).or_insert(0) += 1;
                }
            }
        }

        let rows_spec: [&[(&str, &str, f32)]; 5] = [
            &[
                ("ESC", "Esc", 1.15),
                ("1", "1", 1.0),
                ("2", "2", 1.0),
                ("3", "3", 1.0),
                ("4", "4", 1.0),
                ("5", "5", 1.0),
                ("6", "6", 1.0),
                ("7", "7", 1.0),
                ("8", "8", 1.0),
                ("9", "9", 1.0),
                ("0", "0", 1.0),
                ("-", "-", 1.0),
                ("=", "=", 1.0),
                ("BKSP", "Bksp", 1.75),
            ],
            &[
                ("TAB", "Tab", 1.45),
                ("Q", "Q", 1.0),
                ("W", "W", 1.0),
                ("E", "E", 1.0),
                ("R", "R", 1.0),
                ("T", "T", 1.0),
                ("Y", "Y", 1.0),
                ("U", "U", 1.0),
                ("I", "I", 1.0),
                ("O", "O", 1.0),
                ("P", "P", 1.0),
                ("[", "[", 1.0),
                ("]", "]", 1.0),
                ("PRTSC", "Prt", 1.45),
            ],
            &[
                ("CAPS", "Caps", 1.70),
                ("A", "A", 1.0),
                ("S", "S", 1.0),
                ("D", "D", 1.0),
                ("F", "F", 1.0),
                ("G", "G", 1.0),
                ("H", "H", 1.0),
                ("J", "J", 1.0),
                ("K", "K", 1.0),
                ("L", "L", 1.0),
                (";", ";", 1.0),
                ("'", "'", 1.0),
                ("ENTER", "Enter", 2.20),
            ],
            &[
                ("SHIFT", "Shift", 2.15),
                ("Z", "Z", 1.0),
                ("X", "X", 1.0),
                ("C", "C", 1.0),
                ("V", "V", 1.0),
                ("B", "B", 1.0),
                ("N", "N", 1.0),
                ("M", "M", 1.0),
                (",", ",", 1.0),
                (".", ".", 1.0),
                ("/", "/", 1.0),
                ("UP", "↑", 1.15),
                ("DEL", "Del", 1.60),
            ],
            &[
                ("CTRL", "Ctrl", 1.4),
                ("MOD", "Mod", 1.5),
                ("ALT", "Alt", 1.4),
                ("SPACE", "Space", 5.6),
                ("LEFT", "←", 1.3),
                ("DOWN", "↓", 1.3),
                ("RIGHT", "→", 1.3),
            ],
        ];

        let mut kb_col = column![].spacing(5).width(Length::Fill);
        for spec in rows_spec {
            let mut r = row![].spacing(4).width(Length::Fill);
            for &(tok, label, weight) in spec {
                let cnt = counts.get(tok).copied().unwrap_or(0);
                let is_sel = self.selected_key.as_deref() == Some(tok);
                let is_bound = cnt > 0;
                let next_sel = if is_sel { None } else { Some(tok.to_string()) };
                let portion = (weight * 10.0).round() as u16;
                let cap_col = column![
                    text(label)
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(if is_sel || is_bound {
                            c.on_accent
                        } else {
                            c.ink_sub
                        }),
                    text(if is_bound {
                        format!("{cnt}")
                    } else {
                        String::new()
                    })
                    .font(BOLD_FONT)
                    .size(7.6)
                    .color(if is_sel || is_bound {
                        c.on_accent
                    } else {
                        c.ink_sub
                    }),
                ]
                .spacing(0)
                .align_x(Alignment::Center);

                let key_btn = button(
                    container(cap_col)
                        .width(Length::Fill)
                        .height(34.0)
                        .center_x(Length::Fill)
                        .center_y(34.0),
                )
                .width(Length::FillPortion(portion))
                .padding(0)
                .on_press(KeybindsMsg::SelectVisualKey(next_sel))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if is_sel {
                            c.yellow
                        } else if is_bound {
                            if hov { c.accent_cyan } else { c.accent_mint }
                        } else if hov {
                            mix_col(c.surface_tile, c.accent_cyan, 0.16)
                        } else {
                            c.surface_tile
                        })),
                        border: Border {
                            color: if is_sel {
                                c.ring_white
                            } else if is_bound {
                                c.line
                            } else {
                                c.surface_divider
                            },
                            width: if is_sel { 1.8 } else { 1.1 },
                            radius: 7.0.into(),
                        },
                        ..Default::default()
                    }
                });
                r = r.push(key_btn);
            }
            kb_col = kb_col.push(r);
        }

        let kb_board = container(kb_col)
            .width(Length::Fill)
            .padding(10)
            .style(move |_| container::Style {
                background: Some(Background::Color(c.surface_hover)),
                border: Border {
                    color: c.surface_divider,
                    width: 1.2,
                    radius: 14.0.into(),
                },
                ..Default::default()
            });

        let sel_indices: Vec<usize> = filtered
            .iter()
            .copied()
            .filter(|&idx| {
                let Some(ref target) = self.selected_key else {
                    return true;
                };
                self.entries
                    .get(idx)
                    .is_some_and(|e| e.keys.iter().any(|k| normalize_key_token(k) == *target))
            })
            .take(18)
            .collect();

        let sub_hdr = row![
            sekai_diamond(6.0, c.accent_mint, Color::TRANSPARENT),
            text(match &self.selected_key {
                Some(k) => format!("Binding untuk tombol [{k}] ({})", sel_indices.len()),
                None => format!(
                    "Klik tombol mana saja di keyboard untuk memfilter ({} aktif)",
                    filtered.len()
                ),
            })
            .font(BOLD_FONT)
            .size(10.5)
            .color(c.ink),
            Space::new().width(Length::Fill),
            if self.selected_key.is_some() {
                Element::from(
                    button(text("Reset Pilihan").font(BOLD_FONT).size(9.2).color(c.ink))
                        .padding([3, 8])
                        .on_press(KeybindsMsg::SelectVisualKey(None))
                        .style(move |_, _| button::Style {
                            background: Some(Background::Color(c.surface_tile)),
                            border: Border {
                                color: c.surface_divider,
                                width: 1.0,
                                radius: 7.0.into(),
                            },
                            ..Default::default()
                        }),
                )
            } else {
                Space::new().width(0.0).into()
            },
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut list_col = column![].spacing(5).width(Length::Fill);
        for pair in sel_indices.chunks(2) {
            let mut r = row![].spacing(6).width(Length::Fill);
            for &idx in pair {
                let e = &self.entries[idx];
                let btn = button(
                    row![
                        column![
                            text(e.combo.as_str())
                                .font(BOLD_FONT)
                                .size(10.0)
                                .color(c.accent_mint),
                            text(e.title.as_str())
                                .font(MED_FONT)
                                .size(10.5)
                                .color(c.ink),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                        text("\u{e037}")
                            .font(MS_FONT)
                            .size(15.0)
                            .color(c.accent_cyan),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 10])
                .on_press(KeybindsMsg::RunBind(idx))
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
                                c.surface_divider
                            },
                            width: 1.0,
                            radius: 9.0.into(),
                        },
                        ..Default::default()
                    }
                });
                r = r.push(btn);
            }
            if pair.len() == 1 {
                r = r.push(Space::new().width(Length::Fill));
            }
            list_col = list_col.push(r);
        }

        let detail_scroll = scrollable(list_col)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .height(176.0)
            .width(Length::Fill);

        column![kb_board, sub_hdr, detail_scroll]
            .spacing(8)
            .width(Length::Fill)
            .into()
    }
}

pub fn normalize_key_token(k: &str) -> String {
    match k.trim().to_ascii_lowercase().as_str() {
        "return" | "enter" => "ENTER".into(),
        "backspace" | "bksp" => "BKSP".into(),
        "escape" | "esc" => "ESC".into(),
        "slash" => "/".into(),
        "period" => ".".into(),
        "comma" => ",".into(),
        "minus" => "-".into(),
        "equal" | "plus" => "=".into(),
        "bracketleft" => "[".into(),
        "bracketright" => "]".into(),
        "semicolon" => ";".into(),
        "apostrophe" => "'".into(),
        "space" => "SPACE".into(),
        "tab" => "TAB".into(),
        "print" => "PRTSC".into(),
        "delete" => "DEL".into(),
        "left" => "LEFT".into(),
        "right" => "RIGHT".into(),
        "up" => "UP".into(),
        "down" => "DOWN".into(),
        "super" | "mod" => "MOD".into(),
        "ctrl" | "control" => "CTRL".into(),
        "alt" => "ALT".into(),
        "shift" => "SHIFT".into(),
        other => other.to_ascii_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_niri_kdl_sections_titles_and_actions() {
        let sample = r#"
binds {
    // ─── Aplikasi Utama ───
    Mod+Return hotkey-overlay-title="Terminal (Alacritty)" { spawn "alacritty"; }
    // ─── Wibu-Shell ───
    Mod+Space hotkey-overlay-title="Wibu App Launcher" { spawn "wibu-ctl" "ui" "launcher"; }
    Mod+Q { close-window; }
    XF86AudioRaiseVolume allow-when-locked=true { spawn "wibu-ctl" "osd" "volume-up"; }
}
"#;
        let parsed = parse_niri_keybinds_kdl(sample);
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].category, "Aplikasi Utama");
        assert_eq!(parsed[0].title, "Terminal (Alacritty)");
        assert_eq!(parsed[0].keys, vec!["Mod", "Return"]);
        assert_eq!(
            parsed[1].action,
            Some(BindAction::Spawn(vec![
                "wibu-ctl".into(),
                "ui".into(),
                "launcher".into()
            ]))
        );
        assert_eq!(parsed[2].title, "Close window");
        assert_eq!(
            parsed[2].action,
            Some(BindAction::NiriAction(vec!["close-window".into()]))
        );
        assert!(ModFilter::Media.matches(&parsed[3].combo));
        assert!(ModFilter::Mod.matches(&parsed[0].combo));
        assert_eq!(normalize_key_token("Return"), "ENTER");
        assert_eq!(normalize_key_token("Slash"), "/");
        assert_eq!(normalize_key_token("Period"), ".");
        assert_eq!(normalize_key_token("Space"), "SPACE");
    }

    #[test]
    fn mod_filter_matches_exact_tokens() {
        assert!(ModFilter::Ctrl.matches("Ctrl+Mod+Q"));
        assert!(ModFilter::Mod.matches("Ctrl+Mod+Q"));
        assert!(!ModFilter::Alt.matches("AltGr+X"));
        assert!(ModFilter::Alt.matches("Alt+X"));
        assert!(ModFilter::Media.matches("XF86AudioRaiseVolume"));
        assert!(!ModFilter::Mod.matches("XF86AudioRaiseVolume"));
    }
}
