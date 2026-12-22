//! Wibu Clipboard Studio — Dark-Enamel SekaiPop overlay (`Mod+V` & Dock)
//! Features:
//! - Live search (`text_input` auto-focused) + keyboard navigation (`Up`/`Down`/`Enter`/`Ctrl+P`/`Esc`)
//! - Filter tabs: `All` · `Pinned` · `Text` · `Images` · `Notes` (Kaomoji + Quick Scratchpad)
//! - Real PNG image thumbnails (cached only while open, freed on hide)
//! - Hex color swatch previews (`#RRGGBB`) + URL/Code/Pin badges
//! - 1-click Copy + Instant Auto-Paste (`wtype -M ctrl -k v -m ctrl`), plus Copy-Only button & toggle

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_keycap, sekai_pill_btn, sekai_plate, sticker_text,
};
use crate::theme::hex_color;
use iced::widget::{
    Id as WidgetId, Space, button, column, container, float, image, mouse_area, row, scrollable,
    stack, text, text_editor, text_input,
};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Padding, Shadow, Vector,
};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wibu_proto::{ClipboardItem, ClipboardSnapshot, ThemePalette};

pub const CLIP_SEARCH_ID: &str = "wibu-clip-search-input";
const OPEN_SECS: f32 = 0.28;
const CLOSE_SECS: f32 = 0.20;
const CARD_W: f32 = 560.0;

/// Crisp accented pill badge for transient status feedback (Copied! / Pinned! / ...).
fn status_pill<'a>(label: &'a str, accent: Color, c: SekaiPalette) -> Element<'a, ClipStudioMsg> {
    container(text(label).font(BOLD_FONT).size(10.0).color(c.on_accent))
        .padding([3, 9])
        .style(move |_| container::Style {
            background: Some(Background::Color(accent)),
            border: Border {
                color: c.ring_white,
                width: 1.4,
                radius: 11.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 2.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
}

const KAOMOJI_SNIPPETS: &[&str] = &[
    "(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧",
    "¯\\_(ツ)_/¯",
    "(´• ω •`)",
    "(╯°□°）╯︵ ┻━┻",
    "(づ｡◕‿‿◕｡)づ",
    "ヾ(•ω•`)o",
    "(⌐■_■)",
    "(⁄ ⁄•⁄ω⁄•⁄ ⁄)",
    "→",
    "←",
    "✓",
    "✗",
    "★",
    "♪",
    "±",
    "°C",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipFilter {
    All,
    Pinned,
    Text,
    Images,
    Notes,
}

#[derive(Debug, Clone)]
pub enum ClipStudioMsg {
    Noop,
    Close,
    Refresh,
    QueryChanged(String),
    ClearQuery,
    SetFilter(ClipFilter),
    ToggleAutoPaste,
    ClearUnpinnedClick,
    SelectIndex(usize),
    ActivateItem { id: String, force_copy_only: bool },
    PinToggle(String),
    DeleteItem(String),
    SnippetPaste(String),
    ScratchAction(text_editor::Action),
    ScratchCopyAll,
    ScratchClear,
}

pub struct ClipboardStudioState {
    pub snapshot: ClipboardSnapshot,
    pub query: String,
    pub filter: ClipFilter,
    pub auto_paste: bool,
    pub selected_idx: usize,
    pub confirm_clear_at: Option<Instant>,
    pub status_hint: Option<(String, Instant)>,
    pub scratch_content: text_editor::Content,
    pub scratch_dirty: bool,
    thumb_handles: HashMap<String, image::Handle>,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for ClipboardStudioState {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardStudioState {
    pub fn new() -> Self {
        Self {
            snapshot: ClipboardSnapshot::default(),
            query: String::new(),
            filter: ClipFilter::All,
            auto_paste: true,
            selected_idx: 0,
            confirm_clear_at: None,
            status_hint: None,
            scratch_content: text_editor::Content::new(),
            scratch_dirty: false,
            thumb_handles: HashMap::new(),
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn start_open(&mut self) {
        self.query.clear();
        self.selected_idx = 0;
        self.confirm_clear_at = None;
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

    /// Returns `true` when close animation just completed.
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
                self.free_thumbs();
                return true;
            }
        }
        false
    }

    pub fn free_thumbs(&mut self) {
        self.thumb_handles.clear();
    }

    pub fn set_snapshot(&mut self, snap: ClipboardSnapshot) {
        if !self.scratch_dirty && self.scratch_content.text() != snap.scratchpad {
            self.scratch_content = text_editor::Content::with_text(&snap.scratchpad);
        }
        let mut next_handles = HashMap::new();
        for item in &snap.items {
            if let Some(tp) = &item.thumb_path {
                if let Some(existing) = self.thumb_handles.remove(tp) {
                    next_handles.insert(tp.clone(), existing);
                } else if std::path::Path::new(tp).is_file() {
                    next_handles.insert(tp.clone(), image::Handle::from_path(tp));
                }
            }
        }
        self.thumb_handles = next_handles;
        self.snapshot = snap;
        self.clamp_selection();
    }

    pub fn set_hint(&mut self, msg: impl Into<String>) {
        self.status_hint = Some((msg.into(), Instant::now()));
    }

    pub fn filtered_items(&self) -> Vec<&ClipboardItem> {
        let q = self.query.trim().to_ascii_lowercase();
        self.snapshot
            .items
            .iter()
            .filter(|it| match self.filter {
                ClipFilter::All => true,
                ClipFilter::Pinned => it.pinned,
                ClipFilter::Text => !it.is_image,
                ClipFilter::Images => it.is_image,
                ClipFilter::Notes => false,
            })
            .filter(|it| {
                q.is_empty()
                    || it.preview.to_ascii_lowercase().contains(&q)
                    || it.kind.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn clamp_selection(&mut self) {
        let len = self.filtered_items().len();
        if len == 0 {
            self.selected_idx = 0;
        } else if self.selected_idx >= len {
            self.selected_idx = len - 1;
        }
    }

    pub fn move_selection(&mut self, delta: i32) {
        let len = self.filtered_items().len();
        if len == 0 {
            self.selected_idx = 0;
            return;
        }
        let next = (self.selected_idx as i32 + delta).clamp(0, len as i32 - 1) as usize;
        self.selected_idx = next;
    }

    pub fn selected_item_id(&self) -> Option<String> {
        let list = self.filtered_items();
        list.get(self.selected_idx).map(|it| it.id.clone())
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, ClipStudioMsg> {
        let c = SekaiPalette::from_theme(palette);
        let prog = self.progress.clamp(0.0, 1.06);
        let dim_a = 0.14 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 42.0;

        let pinned_count = self.snapshot.items.iter().filter(|i| i.pinned).count();
        let img_count = self.snapshot.items.iter().filter(|i| i.is_image).count();
        let total_count = self.snapshot.items.len();

        let confirm_clear = self
            .confirm_clear_at
            .map(|t| t.elapsed() < Duration::from_secs(4))
            .unwrap_or(false);

        let icon_btn = |cp: &'static str, fill: Color, fg: Color, msg: ClipStudioMsg| {
            container(sekai_pill_btn(
                text(cp).font(MS_FONT).size(16.0).color(fg).into(),
                Background::Color(fill),
                11.0,
                [4, 4],
                c,
                msg,
            ))
            .width(34.0)
        };

        // Fixed width so the label never truncates when toggling AUTO-PASTE/COPY.
        let paste_pill = container(sekai_pill_btn(
            row![
                text(if self.auto_paste { "\u{e14f}" } else { "\u{e14d}" })
                    .font(MS_FONT)
                    .size(13.5)
                    .color(if self.auto_paste { c.on_accent } else { c.ring_white }),
                text(if self.auto_paste { "AUTO-PASTE" } else { "COPY ONLY" })
                    .font(BOLD_FONT)
                    .size(10.0)
                    .wrapping(text::Wrapping::None)
                    .color(if self.auto_paste { c.on_accent } else { c.ring_white }),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            Background::Color(if self.auto_paste {
                c.green
            } else {
                c.chip_fill
            }),
            11.0,
            [5, 9],
            c,
            ClipStudioMsg::ToggleAutoPaste,
        ))
        .width(128.0);

        let clear_btn: Element<'a, ClipStudioMsg> = if confirm_clear {
            container(sekai_pill_btn(
                text("WIPE?")
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(c.on_accent)
                    .into(),
                Background::Color(c.coral),
                11.0,
                [5, 9],
                c,
                ClipStudioMsg::ClearUnpinnedClick,
            ))
            .width(56.0)
            .into()
        } else {
            icon_btn("\u{e16c}", c.chip_fill, c.coral, ClipStudioMsg::ClearUnpinnedClick).into()
        };

        let watch_tag = if self.snapshot.watcher_active {
            sekai_chip_pill(
                row![
                    sekai_diamond(6.0, c.green, Color::TRANSPARENT),
                    text("LIVE").font(BOLD_FONT).size(9.0).color(c.green),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                Background::Color(c.chip_fill),
                9.0,
                [2, 7],
                c,
            )
        } else {
            Space::new().width(0.0).into()
        };

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(8.0, c.on_accent, Color::TRANSPARENT),
                        text("CLIPBOARD STUDIO")
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.on_accent),
                        watch_tag,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        format!("{total_count} items"),
                        22.0,
                        156.0,
                        32.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                paste_pill,
                clear_btn,
                icon_btn("\u{e5d5}", c.chip_fill, c.ring_white, ClipStudioMsg::Refresh),
                icon_btn("\u{e5cd}", c.chip_fill, c.ring_white, ClipStudioMsg::Close),
            ]
            .spacing(6)
            .padding([8, 12])
            .align_y(Alignment::Center)
            .into(),
            74.0,
            c.accent_mint,
            c.accent_cyan,
            16.0,
            c,
        );

        // Search input row (auto-focused on open)
        let search_input = text_input(
            "Search text, URL, code, #colors...",
            &self.query,
        )
        .id(WidgetId::new(CLIP_SEARCH_ID))
        .on_input(ClipStudioMsg::QueryChanged)
        .on_submit(
            self.selected_item_id()
                .map(|id| ClipStudioMsg::ActivateItem {
                    id,
                    force_copy_only: false,
                })
                .unwrap_or(ClipStudioMsg::Noop),
        )
        .padding([9, 12])
        .size(13.0)
        .style(move |_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: Background::Color(c.chip_fill),
                border: Border {
                    color: if focused { c.accent_mint } else { c.surface_divider },
                    width: if focused { 1.8 } else { 1.2 },
                    radius: 12.0.into(),
                },
                icon: c.accent_mint,
                placeholder: c.ring_white,
                value: c.ink,
                selection: Color {
                    a: 0.35,
                    ..c.accent_cyan
                },
            }
        });

        let mut search_row = row![
            text("\u{e8b6}").font(MS_FONT).size(18.0).color(c.accent_mint),
            search_input,
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if !self.query.is_empty() {
            search_row = search_row.push(
                button(
                    text("\u{e5cd}").font(MS_FONT).size(15.0).color(c.ink_sub),
                )
                .padding([4, 6])
                .on_press(ClipStudioMsg::ClearQuery)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
        }

        // Filter bar
        let tab_btn = |label: String, tab: ClipFilter| -> Element<'a, ClipStudioMsg> {
            let active = self.filter == tab;
            button(
                text(label)
                    .font(BOLD_FONT)
                    .size(11.0)
                    .color(if active { c.on_accent } else { c.ink }),
            )
            .padding([6, 11])
            .on_press(ClipStudioMsg::SetFilter(tab))
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered);
                button::Style {
                    background: Some(Background::Color(if active {
                        c.accent_mint
                    } else if hov {
                        mix_col(c.surface_hover, c.accent_cyan, 0.22)
                    } else {
                        c.chip_fill
                    })),
                    border: Border {
                        color: if active { c.ring_white } else { c.surface_divider },
                        width: if active { 1.5 } else { 1.0 },
                        radius: 11.0.into(),
                    },
                    ..Default::default()
                }
            })
            .into()
        };

        let filter_row = row![
            tab_btn(format!("All ({total_count})"), ClipFilter::All),
            tab_btn(format!("Pinned ({pinned_count})"), ClipFilter::Pinned),
            tab_btn("Text".into(), ClipFilter::Text),
            tab_btn(format!("Images ({img_count})"), ClipFilter::Images),
            tab_btn("Notes & Kaomoji".into(), ClipFilter::Notes),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Main Body
        let body: Element<'a, ClipStudioMsg> = if self.filter == ClipFilter::Notes {
            self.view_notes_tab(c)
        } else {
            self.view_history_list(c)
        };

        // Footer hint bar: crisp keycap legend on the left; transient status
        // feedback pops as an accented pill badge on the right while active.
        let active_hint = self
            .status_hint
            .as_ref()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(3))
            .map(|(s, _)| s.as_str());

        let mut footer = row![
            sekai_diamond(6.0, c.accent_cyan, Color::TRANSPARENT),
            row![
                row![sekai_keycap("Enter", c), text("Paste").font(MED_FONT).size(10.0).color(c.ink_sub),].spacing(4).align_y(Alignment::Center),
                text("·").font(MED_FONT).size(10.0).color(c.surface_divider),
                row![sekai_keycap("↑↓", c), text("Move").font(MED_FONT).size(10.0).color(c.ink_sub),].spacing(4).align_y(Alignment::Center),
                text("·").font(MED_FONT).size(10.0).color(c.surface_divider),
                row![sekai_keycap("Ctrl+P", c), text("Pin").font(MED_FONT).size(10.0).color(c.ink_sub),].spacing(4).align_y(Alignment::Center),
                text("·").font(MED_FONT).size(10.0).color(c.surface_divider),
                row![sekai_keycap("Esc", c), text("Close").font(MED_FONT).size(10.0).color(c.ink_sub),].spacing(4).align_y(Alignment::Center),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            Space::new().width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        match active_hint {
            Some(hint) => {
                footer = footer.push(status_pill(hint, c.accent_mint, c));
            }
            None => {
                footer = footer.push(sekai_keycap("Mod+V", c));
            }
        }

        let inner_col = column![header, search_row, filter_row, body, footer].spacing(10);
        let card = sekai_card(inner_col.into(), CARD_W, 14, c);

        let dismiss_bg = mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, dim_a))),
                    ..Default::default()
                }
            }),
        )
        .on_press(ClipStudioMsg::Close)
        .on_right_press(ClipStudioMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(ClipStudioMsg::Noop))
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

    fn view_history_list<'a>(&'a self, c: SekaiPalette) -> Element<'a, ClipStudioMsg> {
        let items = self.filtered_items();
        if items.is_empty() {
            let empty_msg = if !self.query.trim().is_empty() {
                "No clipboard entries match your search."
            } else if self.filter == ClipFilter::Pinned {
                "No pinned items yet. Use the pin icon or Ctrl+P on an entry."
            } else if self.filter == ClipFilter::Images {
                "No images in your clipboard history yet."
            } else {
                "Clipboard history is empty. Copy some text or a screenshot!"
            };
            return container(
                column![
                    text("\u{e14f}").font(MS_FONT).size(34.0).color(c.accent_mint),
                    text(empty_msg).font(MED_FONT).size(12.5).color(c.ink_sub),
                ]
                .spacing(8)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(376.0)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
        }

        let mut list_col = column![].spacing(6).padding(Padding {
            top: 2.0,
            right: 0.0,
            bottom: 4.0,
            left: 0.0,
        });

        for (idx, item) in items.iter().take(60).enumerate() {
            let selected = idx == self.selected_idx;
            let leading: Element<'a, ClipStudioMsg> = if item.is_image {
                if let Some(tp) = &item.thumb_path
                    && let Some(handle) = self.thumb_handles.get(tp)
                {
                    container(
                        image(handle.clone())
                            .width(62.0)
                            .height(40.0)
                            .content_fit(ContentFit::Cover),
                    )
                    .width(64.0)
                    .height(42.0)
                    .clip(true)
                    .center_x(64.0)
                    .center_y(42.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.chip_fill)),
                        border: Border {
                            color: c.ring_white,
                            width: 1.5,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    })
                    .into()
                } else {
                    badge_box("\u{e3f4}", c.pink, c)
                }
            } else if item.kind == "color" {
                let sw = parse_hex_swatch(&item.preview).unwrap_or(c.accent_mint);
                container(Space::new().width(30.0).height(30.0))
                    .width(34.0)
                    .height(34.0)
                    .center_x(34.0)
                    .center_y(34.0)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(sw)),
                        border: Border {
                            color: c.ring_white,
                            width: 2.0,
                            radius: 9.0.into(),
                        },
                        shadow: Shadow {
                            color: c.line_shadow,
                            offset: Vector::new(0.0, 2.0),
                            blur_radius: 0.0,
                        },
                        ..Default::default()
                    })
                    .into()
            } else {
                let (glyph, col) = match item.kind.as_str() {
                    "url" => ("\u{e157}", c.accent_cyan),
                    "code" => ("\u{e86f}", c.lavender),
                    _ => ("\u{e14f}", c.accent_mint),
                };
                badge_box(glyph, col, c)
            };

            let tag_lbl = if item.pinned {
                ("PINNED", c.yellow)
            } else {
                match item.kind.as_str() {
                    "image" => ("IMAGE", c.pink),
                    "url" => ("URL", c.accent_cyan),
                    "code" => ("CODE", c.lavender),
                    "color" => ("COLOR", c.green),
                    _ => ("TEXT", c.accent_mint),
                }
            };

            let tag_chip = container(
                text(tag_lbl.0)
                    .font(BOLD_FONT)
                    .size(8.5)
                    .color(tag_lbl.1),
            )
            .padding([1, 6])
            .style(move |_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.16,
                    ..tag_lbl.1
                })),
                border: Border {
                    color: Color {
                        a: 0.45,
                        ..tag_lbl.1
                    },
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..Default::default()
            });

            // Quiet meta chip right next to the type tag: hex value for
            // colors, character count for text-ish clips, real size token for
            // images (parsed from the preview only — never invented).
            let mut meta_chips: Vec<Element<'_, ClipStudioMsg>> = Vec::new();
            match item.kind.as_str() {
                "color" => {
                    let hex_lbl = parse_hex_swatch(&item.preview).map_or_else(
                        || item.preview.trim().to_uppercase(),
                        |sw| {
                            format!(
                                "#{:02X}{:02X}{:02X}",
                                (sw.r * 255.0).round() as u8,
                                (sw.g * 255.0).round() as u8,
                                (sw.b * 255.0).round() as u8
                            )
                        },
                    );
                    meta_chips.push(
                        text(hex_lbl)
                            .font(BOLD_FONT)
                            .size(9.0)
                            .color(c.accent_mint)
                            .into(),
                    );
                }
                "image" => {
                    meta_chips.push(
                        text("PNG").font(BOLD_FONT).size(8.5).color(c.pink).into(),
                    );
                    if let Some(tok) = size_token(&item.preview) {
                        meta_chips.push(
                            text(tok)
                                .font(MED_FONT)
                                .size(9.0)
                                .color(c.ink_sub)
                                .into(),
                        );
                    }
                }
                _ => {
                    let n = item.preview.chars().count();
                    meta_chips.push(
                        text(format!("{n} ch"))
                            .font(MED_FONT)
                            .size(9.0)
                            .color(c.ink_sub)
                            .into(),
                    );
                }
            }

            let preview_str = trim_preview(&item.preview, 56);
            let main_btn = button(
                row![
                    leading,
                    container(
                        column![
                            row![tag_chip]
                                .spacing(5)
                                .align_y(Alignment::Center)
                                .extend(meta_chips),
                            text(preview_str)
                                .font(MED_FONT)
                                .size(11.8)
                                .color(c.ink)
                                .line_height(1.2)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                    )
                    .width(Length::Fill)
                    .clip(true),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([5, 9])
            .on_press(ClipStudioMsg::ActivateItem {
                id: item.id.clone(),
                force_copy_only: false,
            })
            .style(move |_, st| {
                let hov = matches!(st, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if selected || hov {
                        mix_col(c.surface_hover, c.accent_cyan, if selected { 0.30 } else { 0.20 })
                    } else {
                        c.surface_hover
                    })),
                    border: Border {
                        color: if selected {
                            c.accent_mint
                        } else if hov {
                            c.ring_white
                        } else {
                            Color {
                                a: 0.30,
                                ..c.surface_divider
                            }
                        },
                        width: if selected { 1.8 } else { 1.1 },
                        radius: 12.0.into(),
                    },
                    text_color: c.ink,
                    ..Default::default()
                }
            });

            let is_pinned = item.pinned;
            let pin_btn = mini_action_btn(
                "\u{f10d}",
                if is_pinned { c.yellow } else { c.ink_sub },
                if is_pinned {
                    Color { a: 0.20, ..c.yellow }
                } else {
                    c.chip_fill
                },
                c,
                ClipStudioMsg::PinToggle(item.id.clone()),
            );
            let copy_only_btn = mini_action_btn(
                "\u{e14d}",
                c.accent_mint,
                c.chip_fill,
                c,
                ClipStudioMsg::ActivateItem {
                    id: item.id.clone(),
                    force_copy_only: true,
                },
            );
            let del_btn = mini_action_btn(
                "\u{e5cd}",
                c.ring_white,
                c.chip_fill,
                c,
                ClipStudioMsg::DeleteItem(item.id.clone()),
            );

            // Subtle mint accent rail on the selected row so keyboard
            // navigation reads instantly.
            let sel_bar: Element<'a, ClipStudioMsg> = if selected {
                container(Space::new().width(3.0).height(26.0)).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(c.accent_mint)),
                        border: Border {
                            radius: 3.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .into()
            } else {
                Space::new().width(0.0).into()
            };

            let row_w = row![sel_bar, main_btn, pin_btn, copy_only_btn, del_btn]
                .spacing(5)
                .align_y(Alignment::Center);
            list_col = list_col.push(
                mouse_area(row_w).on_enter(ClipStudioMsg::SelectIndex(idx)),
            );
        }

        scrollable(list_col)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(4.0)
                    .margin(1.0)
                    .scroller_width(4.0),
            ))
            .height(376.0)
            .width(Length::Fill)
            .style(move |_, _| scrollable::Style {
                container: container::Style {
                    border: Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                vertical_rail: scrollable::Rail {
                    background: Some(Background::Color(c.surface_tile)),
                    border: Border::default().rounded(3.0),
                    scroller: scrollable::Scroller {
                        background: Background::Color(c.accent_mint),
                        border: Border::default().rounded(3.0),
                    },
                },
                horizontal_rail: scrollable::Rail {
                    background: Some(Background::Color(c.surface_tile)),
                    border: Border::default().rounded(3.0),
                    scroller: scrollable::Scroller {
                        background: Background::Color(c.accent_mint),
                        border: Border::default().rounded(3.0),
                    },
                },
                gap: None,
                auto_scroll: scrollable::AutoScroll {
                    background: Background::Color(c.surface),
                    border: Border::default(),
                    shadow: iced::Shadow::default(),
                    icon: c.ink,
                },
            })
            .into()
    }

    fn view_notes_tab<'a>(&'a self, c: SekaiPalette) -> Element<'a, ClipStudioMsg> {
        let mut kao_col = column![
            row![
                sekai_diamond(7.0, c.pink, Color::TRANSPARENT),
                text("QUICK KAOMOJI & SYMBOLS (ONE-CLICK PASTE)")
                    .font(BOLD_FONT)
                    .size(10.0)
                    .color(c.ink_sub),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        for chunk in KAOMOJI_SNIPPETS.chunks(4) {
            let mut r = row![].spacing(6).width(Length::Fill);
            for &snip in chunk {
                let s_owned = snip.to_string();
                let btn = button(
                    container(text(snip).font(MED_FONT).size(11.5).color(c.ink))
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                )
                .width(Length::Fill)
                .padding([6, 6])
                .on_press(ClipStudioMsg::SnippetPaste(s_owned))
                .style(move |_, st| {
                    let hov = matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if hov {
                            mix_col(c.surface_hover, c.accent_cyan, 0.28)
                        } else {
                            c.chip_fill
                        })),
                        border: Border {
                            color: if hov { c.accent_mint } else { c.surface_divider },
                            width: 1.1,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    }
                });
                r = r.push(btn);
            }
            kao_col = kao_col.push(r);
        }

        // Tighter height keeps the bottom border safely inside the 376px tab.
        let editor = text_editor(&self.scratch_content)
            .placeholder("Quick Scratchpad — notes, commands, links, todos (auto-saved)...")
            .on_action(ClipStudioMsg::ScratchAction)
            .height(148.0)
            .padding(10)
            .style(move |_, status| {
                let focused = matches!(status, text_editor::Status::Focused { .. });
                text_editor::Style {
                    background: Background::Color(c.chip_fill),
                    border: Border {
                        color: if focused { c.accent_mint } else { c.surface_divider },
                        width: if focused { 1.8 } else { 1.2 },
                        radius: 12.0.into(),
                    },
                    placeholder: c.ring_white,
                    value: c.ink,
                    selection: Color {
                        a: 0.35,
                        ..c.accent_cyan
                    },
                }
            });

        let scratch_hdr = row![
            sekai_diamond(7.0, c.yellow, Color::TRANSPARENT),
            text("QUICK SCRATCHPAD (AUTO-SAVE)")
                .font(BOLD_FONT)
                .size(10.0)
                .color(c.ink_sub),
            Space::new().width(Length::Fill),
            sekai_pill_btn(
                text("Copy All").font(BOLD_FONT).size(10.0).color(c.on_accent).into(),
                Background::Color(c.accent_mint),
                9.0,
                [4, 10],
                c,
                ClipStudioMsg::ScratchCopyAll,
            ),
            sekai_pill_btn(
                text("Clear").font(BOLD_FONT).size(10.0).color(c.coral).into(),
                Background::Color(c.chip_fill),
                9.0,
                [4, 10],
                c,
                ClipStudioMsg::ScratchClear,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        column![kao_col, scratch_hdr, editor]
            .spacing(10)
            .height(376.0)
            .into()
    }
}

fn badge_box<'a>(glyph: &'static str, col: Color, c: SekaiPalette) -> Element<'a, ClipStudioMsg> {
    container(text(glyph).font(MS_FONT).size(17.0).color(col))
        .width(34.0)
        .height(34.0)
        .center_x(34.0)
        .center_y(34.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.chip_fill)),
            border: Border {
                color: Color { a: 0.45, ..col },
                width: 1.2,
                radius: 9.0.into(),
            },
            ..Default::default()
        })
        .into()
}

fn mini_action_btn<'a>(
    glyph: &'static str,
    fg: Color,
    bg: Color,
    c: SekaiPalette,
    msg: ClipStudioMsg,
) -> Element<'a, ClipStudioMsg> {
    button(
        container(text(glyph).font(MS_FONT).size(15.0).color(fg))
            .width(28.0)
            .height(32.0)
            .center_x(28.0)
            .center_y(32.0),
    )
    .padding(0)
    .on_press(msg)
    .style(move |_, st| {
        let hov = matches!(st, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if hov {
                mix_col(bg, fg, 0.25)
            } else {
                bg
            })),
            border: Border {
                color: if hov { fg } else { c.surface_divider },
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

/// Extracts the real size token from an image preview string
/// (e.g. `binary data 10 KiB png 103x166` -> `10 KiB`) without inventing numbers.
fn size_token(preview: &str) -> Option<String> {
    let toks: Vec<&str> = preview.split_whitespace().collect();
    for pair in toks.windows(2) {
        let num = pair[0];
        let unit = pair[1];
        if num.chars().next().is_some_and(|ch| ch.is_ascii_digit())
            && matches!(unit, "B" | "KB" | "KiB" | "MB" | "MiB" | "GB" | "GiB")
        {
            return Some(format!("{num} {unit}"));
        }
    }
    toks.into_iter()
        .find(|t| t.ends_with('B') && t.chars().next().is_some_and(|ch| ch.is_ascii_digit()))
        .map(str::to_string)
}

fn trim_preview(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (n, ch) in s.chars().enumerate() {
        let ch = if ch == '\n' || ch == '\r' || ch == '\t' {
            ' '
        } else {
            ch
        };
        if n >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

pub fn parse_hex_swatch(raw: &str) -> Option<Color> {
    let t = raw.trim();
    let hex = t.strip_prefix('#')?;
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(hex_color(t));
    }
    if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let expanded = format!(
            "#{0}{0}{1}{1}{2}{2}",
            &hex[0..1],
            &hex[1..2],
            &hex[2..3]
        );
        return Some(hex_color(&expanded));
    }
    None
}

/// Copies plain text directly to Wayland clipboard via `wl-copy`.
pub fn copy_text_to_clipboard(text: &str) {
    if let Ok(mut ch) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = ch.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = ch.wait();
    }
}

/// Sends `Ctrl+V` via `wtype` after a brief focus-return delay so the previously focused window receives the paste.
pub fn spawn_delayed_auto_paste() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(85));
        let _ = Command::new("wtype")
            .args(["-M", "ctrl", "-k", "v", "-m", "ctrl"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state() -> ClipboardStudioState {
        let mut st = ClipboardStudioState::new();
        st.set_snapshot(ClipboardSnapshot {
            items: vec![
                ClipboardItem {
                    id: "pin:abc".into(),
                    preview: "https://github.com/Luxion-AI/wibu-shell".into(),
                    is_image: false,
                    pinned: true,
                    kind: "url".into(),
                    thumb_path: None,
                },
                ClipboardItem {
                    id: "287".into(),
                    preview: "binary data 10 KiB png".into(),
                    is_image: true,
                    pinned: false,
                    kind: "image".into(),
                    thumb_path: None,
                },
                ClipboardItem {
                    id: "286".into(),
                    preview: "#45d2c4".into(),
                    is_image: false,
                    pinned: false,
                    kind: "color".into(),
                    thumb_path: None,
                },
            ],
            watcher_active: true,
            scratchpad: "hello".into(),
        });
        st
    }

    #[test]
    fn filters_and_searches_clipboard_items() {
        let mut st = sample_state();
        assert_eq!(st.filtered_items().len(), 3);
        st.filter = ClipFilter::Pinned;
        assert_eq!(st.filtered_items().len(), 1);
        assert_eq!(st.filtered_items()[0].id, "pin:abc");

        st.filter = ClipFilter::Images;
        assert_eq!(st.filtered_items().len(), 1);
        assert_eq!(st.filtered_items()[0].id, "287");

        st.filter = ClipFilter::All;
        st.query = "45d2".into();
        assert_eq!(st.filtered_items().len(), 1);
        assert_eq!(st.filtered_items()[0].id, "286");
    }

    #[test]
    fn parses_3_and_6_digit_hex_swatches() {
        assert!(parse_hex_swatch("#45d2c4").is_some());
        assert!(parse_hex_swatch("#0af").is_some());
        assert!(parse_hex_swatch("not-a-color").is_none());
    }

    #[test]
    fn size_token_extracts_real_image_size() {
        assert_eq!(size_token("binary data 10 KiB png 103x166").as_deref(), Some("10 KiB"));
        assert_eq!(size_token("binary data 1.2 MiB png").as_deref(), Some("1.2 MiB"));
        assert_eq!(size_token("binary data png"), None);
        assert_eq!(size_token("hello world"), None);
    }

    #[test]
    fn keyboard_selection_clamps_within_bounds() {
        let mut st = sample_state();
        st.move_selection(-5);
        assert_eq!(st.selected_idx, 0);
        st.move_selection(99);
        assert_eq!(st.selected_idx, 2);
        assert_eq!(st.selected_item_id().as_deref(), Some("286"));
    }
}
