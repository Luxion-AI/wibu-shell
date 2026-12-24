//! SekaiPop Stash Deck — 3 persistent native Niri window scratchpad slots
//! (`Mod+Alt+S` / `wibu-ctl ui stash`) animated with `Spring1D`.
//!
//! Parking moves a window to workspace 9 with `--focus false`; summoning brings it
//! back to the currently active workspace and focuses it cleanly.

use crate::anim::Spring1D;
use crate::sekai::{
    BOLD_FONT, MED_FONT, SekaiPalette, sekai_card, sekai_chip_pill, sekai_diamond, sekai_keycap,
    sekai_pill_btn, sekai_plate,
};
use iced::widget::{Space, button, column, container, float, mouse_area, row, stack, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Vector};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;
use wibu_proto::{NiriSnapshot, ThemePalette};

const CARD_W: f32 = 620.0;
const STASH_WS_REF: &str = "9";
const SLOT_COUNT: usize = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StashSlot {
    pub slot: u8,
    pub label: String,
    pub window_id: Option<u64>,
    pub app_id: String,
    pub title: String,
    pub origin_ws_idx: Option<u8>,
}

impl StashSlot {
    fn empty(slot: u8) -> Self {
        let label = match slot {
            1 => "Quick Term".into(),
            2 => "Chat / Web".into(),
            _ => "Docs / Media".into(),
        };
        Self {
            slot,
            label,
            window_id: None,
            app_id: String::new(),
            title: String::new(),
            origin_ws_idx: None,
        }
    }

    pub fn is_occupied(&self) -> bool {
        self.window_id.is_some()
    }
}

#[derive(Debug, Clone)]
pub enum StashMsg {
    Noop,
    Close,
    StashFocused(u8),
    Summon(u8),
    ClearSlot(u8),
    ToggleSlot(u8),
}

pub struct ScratchpadState {
    pub slots: [StashSlot; SLOT_COUNT],
    pub selected: usize,
    pub status_msg: Option<(String, Instant)>,
    pub progress: f32,
    open_spring: Spring1D,
    closing: bool,
    last_tick: Option<Instant>,
}

impl Default for ScratchpadState {
    fn default() -> Self {
        Self::new()
    }
}

fn stash_file_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/wibu-shell/stash.json"))
}

fn clean_app_label(app_id: &str) -> String {
    let low = app_id.to_ascii_lowercase();
    if ["chrome-", "brave-", "vivaldi-", "chromium-"]
        .iter()
        .any(|p| low.starts_with(p))
    {
        return "Web App".into();
    }
    if app_id.trim().is_empty() {
        "App".into()
    } else {
        app_id.to_string()
    }
}

fn trim_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn run_niri_action(args: &[&str]) -> Result<(), String> {
    let out = Command::new("niri")
        .args(["msg", "action"])
        .args(args)
        .output()
        .map_err(|e| format!("niri error: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "niri action failed".into()
        } else {
            err
        })
    }
}

impl ScratchpadState {
    pub fn new() -> Self {
        Self {
            slots: [StashSlot::empty(1), StashSlot::empty(2), StashSlot::empty(3)],
            selected: 0,
            status_msg: None,
            progress: 0.0,
            open_spring: Spring1D::new(0.0, 320.0, 26.0),
            closing: false,
            last_tick: None,
        }
    }

    pub fn load() -> Self {
        let mut st = Self::new();
        if let Some(path) = stash_file_path()
            && let Ok(raw) = fs::read_to_string(path)
            && let Ok(parsed) = serde_json::from_str::<Vec<StashSlot>>(&raw)
        {
            for item in parsed {
                if (1..=3).contains(&item.slot) {
                    let idx = (item.slot - 1) as usize;
                    st.slots[idx] = item;
                }
            }
        }
        st
    }

    pub fn save(&self) {
        if cfg!(test) {
            return;
        }
        let Some(path) = stash_file_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.slots) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(tmp, path);
            }
        }
    }

    pub fn start_open(&mut self) {
        self.closing = false;
        self.last_tick = None;
        self.open_spring.stiffness = 320.0;
        self.open_spring.damping = 25.0;
        self.open_spring.snap(0.0);
        self.open_spring.set_target(1.0);
        self.progress = 0.0;
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        self.last_tick = Some(now);
    }

    pub fn start_close(&mut self) {
        self.closing = true;
        self.open_spring.stiffness = 400.0;
        self.open_spring.damping = 38.0;
        self.open_spring.set_target(0.0);
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn has_active_anim(&self) -> bool {
        !self.open_spring.is_settled()
    }

    pub fn step_anim(&mut self, now: Instant) -> bool {
        let dt = self
            .last_tick
            .map(|p| now.saturating_duration_since(p).as_secs_f32())
            .unwrap_or(0.016)
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);
        let moving = self.open_spring.step(dt);
        self.progress = self.open_spring.pos.clamp(0.0, 1.15);
        self.closing && (!moving || self.open_spring.pos <= 0.02)
    }

    pub fn step_sel(&mut self, delta: i32) {
        self.selected = (self.selected as i32 + delta).rem_euclid(SLOT_COUNT as i32) as usize;
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_msg = Some((msg.into(), Instant::now()));
    }

    /// Removes slots pointing to windows that no longer exist in Niri.
    pub fn prune_closed_windows(&mut self, niri: &NiriSnapshot) {
        let mut changed = false;
        for sl in &mut self.slots {
            if let Some(wid) = sl.window_id
                && !niri.windows.iter().any(|w| w.id == wid)
            {
                sl.window_id = None;
                sl.app_id.clear();
                sl.title.clear();
                sl.origin_ws_idx = None;
                changed = true;
            }
        }
        if changed {
            self.save();
        }
    }

    pub fn stash_focused(&mut self, slot: u8, niri: &NiriSnapshot) -> Result<String, String> {
        if !(1..=3).contains(&slot) {
            return Err("Invalid slot".into());
        }
        let win = niri
            .windows
            .iter()
            .find(|w| w.is_focused)
            .ok_or_else(|| "No focused window".to_string())?;
        let origin_ws_idx = win
            .workspace_id
            .and_then(|ws_id| niri.workspaces.iter().find(|ws| ws.id == ws_id))
            .map(|ws| ws.idx);
        let wid_s = win.id.to_string();
        run_niri_action(&[
            "move-window-to-workspace",
            "--window-id",
            &wid_s,
            "--focus",
            "false",
            STASH_WS_REF,
        ])?;
        let app = clean_app_label(win.app_id.as_deref().unwrap_or("App"));
        let title = win.title.clone().unwrap_or_else(|| app.clone());
        let sl = &mut self.slots[(slot - 1) as usize];
        sl.window_id = Some(win.id);
        sl.app_id = app.clone();
        sl.title = title;
        sl.origin_ws_idx = origin_ws_idx;
        self.save();
        let msg = format!("Parked {app} in Slot {slot}");
        self.set_status(msg.clone());
        Ok(msg)
    }

    pub fn summon_slot(&mut self, slot: u8, niri: &NiriSnapshot) -> Result<String, String> {
        if !(1..=3).contains(&slot) {
            return Err("Invalid slot".into());
        }
        let sl = &self.slots[(slot - 1) as usize];
        let Some(wid) = sl.window_id else {
            return Err(format!("Slot {slot} is empty"));
        };
        let target_ws = niri
            .workspaces
            .iter()
            .find(|ws| ws.is_focused)
            .or_else(|| niri.workspaces.iter().find(|ws| ws.is_active))
            .map(|ws| ws.idx)
            .or(sl.origin_ws_idx)
            .unwrap_or(1);
        let wid_s = wid.to_string();
        let ws_s = target_ws.to_string();
        run_niri_action(&[
            "move-window-to-workspace",
            "--window-id",
            &wid_s,
            "--focus",
            "false",
            &ws_s,
        ])?;
        run_niri_action(&["focus-window", "--id", &wid_s])?;
        let msg = format!("Summoned Slot {slot} ({})", sl.app_id);
        self.set_status(msg.clone());
        Ok(msg)
    }

    pub fn clear_slot(&mut self, slot: u8) {
        if (1..=3).contains(&slot) {
            let idx = (slot - 1) as usize;
            let keep_label = self.slots[idx].label.clone();
            self.slots[idx] = StashSlot::empty(slot);
            self.slots[idx].label = keep_label;
            self.save();
            self.set_status(format!("Cleared Slot {slot}"));
        }
    }

    pub fn view<'a>(
        &'a self,
        palette: &'a ThemePalette,
        niri: &'a NiriSnapshot,
    ) -> Element<'a, StashMsg> {
        let c = SekaiPalette::from_theme(palette);
        let p = self.progress.clamp(0.0, 1.15);
        let scrim_a = (0.48 * p.min(1.0)).clamp(0.0, 0.52);
        let dy = (1.0 - p) * -28.0;

        let occupied_n = self.slots.iter().filter(|s| s.is_occupied()).count();
        let has_focused = niri.windows.iter().any(|w| w.is_focused);

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(7.0, c.on_accent, Color::TRANSPARENT),
                        text("STASH DECK")
                            .font(BOLD_FONT)
                            .size(15.5)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text("Park & summon windows across workspaces")
                        .font(MED_FONT)
                        .size(10.5)
                        .color(Color { a: 0.85, ..c.on_accent }),
                ]
                .spacing(2)
                .width(Length::Fill),
                sekai_chip_pill(
                    text(format!("{occupied_n}/3 parked"))
                        .font(BOLD_FONT)
                        .size(10.0)
                        .color(c.ring_white)
                        .into(),
                    Background::Color(c.chip_fill),
                    11.0,
                    [4, 10],
                    c,
                ),
            ]
            .spacing(8)
            .padding([10, 14])
            .align_y(Alignment::Center)
            .into(),
            64.0,
            c.accent_mint,
            c.accent_cyan,
            15.0,
            c,
        );

        let accents = [c.accent_mint, c.yellow, c.pink];
        let mut slot_list = column![].spacing(9).width(Length::Fill);

        for (i, sl) in self.slots.iter().enumerate() {
            let rail = accents[i];
            let is_sel = self.selected == i;
            let occ = sl.is_occupied();
            let slot_num = sl.slot;

            let digit_box = container(
                text(format!("{slot_num}"))
                    .font(BOLD_FONT)
                    .size(17.0)
                    .color(if occ { c.on_accent } else { c.ink }),
            )
            .width(36.0)
            .height(36.0)
            .center_x(36.0)
            .center_y(36.0)
            .style(move |_| container::Style {
                background: Some(Background::Color(if occ { rail } else { c.chip_fill })),
                border: Border {
                    color: if is_sel { c.ring_white } else { c.line },
                    width: if is_sel { 2.0 } else { 1.4 },
                    radius: 11.0.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            });

            let stamp = container(
                container(
                    text(if occ { "PARKED" } else { "EMPTY" })
                        .font(BOLD_FONT)
                        .size(8.2)
                        .color(if occ { rail } else { c.ink_sub }),
                )
                .padding([2, 5])
                .style(move |_| container::Style {
                    border: Border {
                        color: if occ { rail } else { c.surface_divider },
                        width: 1.2,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .padding(1.2)
            .style(move |_| container::Style {
                border: Border {
                    color: if occ { c.ring_white } else { Color::TRANSPARENT },
                    width: 1.0,
                    radius: 5.5.into(),
                },
                ..Default::default()
            });

            let meta_col = if occ {
                column![
                    row![
                        text(format!("{} · {}", sl.label, trim_chars(&sl.app_id, 18)))
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(rail),
                        stamp,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(trim_chars(&sl.title, 40))
                        .font(BOLD_FONT)
                        .size(12.2)
                        .color(c.ink)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(3)
                .width(Length::Fill)
            } else {
                column![
                    row![
                        text(sl.label.as_str())
                            .font(BOLD_FONT)
                            .size(10.5)
                            .color(c.ink_sub),
                        stamp,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text("No window parked in this slot")
                        .font(MED_FONT)
                        .size(11.0)
                        .color(Color { a: 0.72, ..c.ink_sub }),
                ]
                .spacing(3)
                .width(Length::Fill)
            };

            let actions: Element<'a, StashMsg> = if occ {
                row![
                    sekai_pill_btn(
                        text("SUMMON")
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.on_accent)
                            .into(),
                        Background::Color(rail),
                        10.0,
                        [6, 12],
                        c,
                        StashMsg::Summon(slot_num),
                    ),
                    sekai_pill_btn(
                        text("CLEAR")
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(c.ring_white)
                            .into(),
                        Background::Color(c.chip_fill),
                        10.0,
                        [6, 9],
                        c,
                        StashMsg::ClearSlot(slot_num),
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            } else {
                let fg = if has_focused { c.on_accent } else { c.ink_sub };
                button(
                    container(
                        text("STASH HERE")
                            .font(BOLD_FONT)
                            .size(10.0)
                            .color(fg),
                    )
                    .padding([6, 12]),
                )
                .padding(0)
                .on_press_maybe(has_focused.then_some(StashMsg::StashFocused(slot_num)))
                .style(move |_, st| {
                    let hov = has_focused && matches!(st, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(if !has_focused {
                            c.surface_hover
                        } else if hov {
                            c.ring_white
                        } else {
                            c.accent_mint
                        })),
                        border: Border {
                            color: if has_focused { c.line } else { c.surface_divider },
                            width: 1.5,
                            radius: 10.0.into(),
                        },
                        text_color: fg,
                        ..Default::default()
                    }
                })
                .into()
            };

            let card_inner = row![
                container(Space::new().width(3.5).height(46.0)).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(rail)),
                        border: Border {
                            radius: 2.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }),
                digit_box,
                meta_col,
                actions,
            ]
            .spacing(10)
            .padding([9, 12])
            .align_y(Alignment::Center);

            slot_list = slot_list.push(
                container(card_inner)
                    .width(Length::Fill)
                    .clip(true)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if is_sel {
                            c.surface_hover
                        } else {
                            c.surface
                        })),
                        border: Border {
                            color: if is_sel { c.ring_white } else { c.surface_divider },
                            width: if is_sel { 1.8 } else { 1.2 },
                            radius: 14.0.into(),
                        },
                        shadow: Shadow {
                            color: c.line_shadow,
                            offset: Vector::new(0.0, if is_sel { 3.0 } else { 2.0 }),
                            blur_radius: 0.0,
                        },
                        ..Default::default()
                    }),
            );
        }

        let status_el: Element<'a, StashMsg> = if let Some((msg, at)) = &self.status_msg
            && at.elapsed().as_secs_f32() < 3.0
        {
            sekai_chip_pill(
                text(msg.as_str())
                    .font(BOLD_FONT)
                    .size(9.5)
                    .color(c.on_accent)
                    .into(),
                Background::Color(c.accent_mint),
                9.0,
                [3, 9],
                c,
            )
        } else {
            Space::new().width(0).height(0).into()
        };

        let footer = row![
            sekai_keycap("1–3", c),
            text("toggle").font(MED_FONT).size(10.0).color(c.ink_sub),
            sekai_keycap("↑↓", c),
            text("select").font(MED_FONT).size(10.0).color(c.ink_sub),
            sekai_keycap("Esc", c),
            text("close").font(MED_FONT).size(10.0).color(c.ink_sub),
            Space::new().width(Length::Fill),
            status_el,
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        let body = column![header, slot_list, footer]
            .spacing(12)
            .width(Length::Fill);

        let card = mouse_area(sekai_card(body.into(), CARD_W, 14, c)).on_press(StashMsg::Noop);
        let animated = float(card).translate(move |_, _| Vector::new(0.0, dy));

        let backdrop = mouse_area(
            container(
                container(animated)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color {
                    a: scrim_a,
                    ..c.line
                })),
                ..Default::default()
            }),
        )
        .on_press(StashMsg::Close);

        stack![backdrop].width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wibu_proto::NiriWindowInfo;

    #[test]
    fn stash_slot_roundtrip_and_prune() {
        let mut st = ScratchpadState::new();
        st.slots[0].window_id = Some(42);
        st.slots[0].app_id = "Alacritty".into();
        st.slots[0].title = "Notes".into();
        st.slots[0].origin_ws_idx = Some(1);

        let json = serde_json::to_string(&st.slots).unwrap_or_default();
        let back: Vec<StashSlot> = serde_json::from_str(&json).unwrap_or_default();
        assert_eq!(back.len(), 3);
        assert_eq!(back[0].window_id, Some(42));

        let snap = NiriSnapshot {
            windows: vec![NiriWindowInfo {
                id: 99,
                title: Some("Other".into()),
                app_id: Some("firefox".into()),
                workspace_id: Some(1),
                is_focused: true,
                is_floating: false,
                is_urgent: false,
                is_fullscreen: false,
                pid: None,
                width: 960,
                height: 1000,
            }],
            ..Default::default()
        };
        st.prune_closed_windows(&snap);
        assert_eq!(st.slots[0].window_id, None);
    }

    #[test]
    fn pwa_prefix_collapses_cleanly() {
        assert_eq!(clean_app_label("chrome-hnpfjnglln-Default"), "Web App");
        assert_eq!(clean_app_label("Brave-abc"), "Web App");
        assert_eq!(clean_app_label("Alacritty"), "Alacritty");
        assert_eq!(clean_app_label(""), "App");
    }
}
