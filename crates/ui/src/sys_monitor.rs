//! Wave G — Mini System Monitor & Safe Task Manager Overlay (`Mod+Shift+Escape` / `wibu-ctl ui monitor`).
//!
//! Displays live 60-second CPU%, RAM%, and GPU/Thermal sparkline charts plus a searchable,
//! sortable table of top processes with safe 1-click `SIGTERM` (`End`) and 2-step confirmed
//! `SIGKILL` (`Kill`) restricted strictly to user-owned PIDs.

use crate::anim::{ease_in_cubic, ease_out_back};
use crate::sekai::{
    BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_card, sekai_chip_pill,
    sekai_diamond, sekai_pill_btn, sekai_plate, sticker_text,
};
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::widget::{
    Space, button, column, container, float, mouse_area, row, scrollable, stack, text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Shadow, Size,
    Vector,
};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use wibu_proto::{ProcessEntry, SysMonitorSnapshot, ThemePalette};

const OPEN_SECS: f32 = 0.26;
const CLOSE_SECS: f32 = 0.18;
const CARD_W: f32 = 800.0;
const HISTORY_LEN: usize = 60;
pub const SYSMON_SEARCH_ID: &str = "wibu-sysmon-search";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcSort {
    Cpu,
    Ram,
    Name,
}

impl ProcSort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU %",
            Self::Ram => "RAM",
            Self::Name => "Nama",
        }
    }
}

#[derive(Debug, Clone)]
pub enum SysMonMsg {
    Noop,
    Close,
    Refresh,
    QueryChanged(String),
    SetSort(ProcSort),
    TerminatePid(u32),
    ArmKillPid(u32),
    ConfirmKillPid(u32),
}

pub struct SysMonitorState {
    pub snapshot: SysMonitorSnapshot,
    pub cpu_hist: VecDeque<f32>,
    pub ram_hist: VecDeque<f32>,
    pub gpu_hist: VecDeque<f32>,
    pub query: String,
    pub sort: ProcSort,
    pub armed_kill: Option<(u32, Instant)>,
    pub status_msg: Option<(String, Instant)>,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    pub progress: f32,
}

impl Default for SysMonitorState {
    fn default() -> Self {
        Self::new()
    }
}

impl SysMonitorState {
    pub fn new() -> Self {
        Self {
            snapshot: SysMonitorSnapshot::default(),
            cpu_hist: VecDeque::with_capacity(HISTORY_LEN),
            ram_hist: VecDeque::with_capacity(HISTORY_LEN),
            gpu_hist: VecDeque::with_capacity(HISTORY_LEN),
            query: String::new(),
            sort: ProcSort::Cpu,
            armed_kill: None,
            status_msg: None,
            open_started: None,
            close_started: None,
            progress: 0.0,
        }
    }

    pub fn push_snapshot(&mut self, snap: SysMonitorSnapshot) {
        let ram_pct = if snap.mem_total_mb > 0 {
            (snap.mem_used_mb as f32 / snap.mem_total_mb as f32 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        push_ring(&mut self.cpu_hist, snap.cpu_pct.clamp(0.0, 100.0));
        push_ring(&mut self.ram_hist, ram_pct);
        // When the GPU reports no utilization, carry the last known sample
        // forward instead of pushing a fake 0.0 spike.
        if let Some(pct) = snap.gpu_util_pct.map(f32::from) {
            push_ring(&mut self.gpu_hist, pct.clamp(0.0, 100.0));
        }
        self.snapshot = snap;
    }

    pub fn set_status(&mut self, msg: String) {
        self.status_msg = Some((msg, Instant::now()));
    }

    pub fn start_open(&mut self) {
        self.close_started = None;
        self.open_started = Some(Instant::now());
        self.armed_kill = None;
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
        if let Some((_, at)) = self.armed_kill
            && at.elapsed() > Duration::from_secs(4)
        {
            self.armed_kill = None;
        }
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

    pub fn filtered_processes(&self) -> Vec<&ProcessEntry> {
        let q = self.query.trim().to_ascii_lowercase();
        let mut list: Vec<&ProcessEntry> = self
            .snapshot
            .processes
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.name.to_ascii_lowercase().contains(&q)
                    || p.cmd.to_ascii_lowercase().contains(&q)
                    || p.pid.to_string().contains(&q)
            })
            .collect();
        match self.sort {
            ProcSort::Cpu => list.sort_by(|a, b| {
                b.cpu_pct
                    .partial_cmp(&a.cpu_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| {
                        b.mem_mb
                            .partial_cmp(&a.mem_mb)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
            }),
            ProcSort::Ram => list.sort_by(|a, b| {
                b.mem_mb
                    .partial_cmp(&a.mem_mb)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
            ProcSort::Name => list.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            }),
        }
        list
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, SysMonMsg> {
        let c = SekaiPalette::from_theme(palette);
        let s = &self.snapshot;
        let prog = self.progress.clamp(0.0, 1.05);
        let dim_a = 0.20 * prog.clamp(0.0, 1.0);
        let y_off = (1.0 - prog) * 38.0;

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
            SysMonMsg::Close,
        ))
        .width(32.0);

        let uptime_h = s.uptime_secs / 3600;
        let uptime_m = (s.uptime_secs % 3600) / 60;
        let up_pill = container(sekai_chip_pill(
            text(format!("UP {uptime_h}h {uptime_m:02}m"))
                .font(BOLD_FONT)
                .size(9.6)
                .wrapping(text::Wrapping::None)
                .color(c.ring_white)
                .into(),
            Background::Color(c.chip_fill),
            10.0,
            [4, 12],
            c,
        ))
        .width(Length::Shrink);

        let header = sekai_plate(
            row![
                column![
                    row![
                        sekai_diamond(7.5, c.on_accent, Color::TRANSPARENT),
                        text("WIBU SYSTEM MONITOR & TASK MANAGER")
                            .font(BOLD_FONT)
                            .size(9.8)
                            .color(c.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    sticker_text(
                        "Telemetry",
                        20.0,
                        152.0,
                        28.0,
                        c.number_fill,
                        c.ring_white,
                        c.line,
                        iced::alignment::Horizontal::Left,
                    ),
                ]
                .spacing(1),
                Space::new().width(Length::Fill),
                up_pill,
                close_btn,
            ]
            .spacing(8)
            .padding([6, 12])
            .align_y(Alignment::Center)
            .into(),
            66.0,
            c.accent_mint,
            c.accent_cyan,
            15.0,
            c,
        );

        // 3 Live Sparkline Telemetry Cards (CPU, RAM, GPU/Fan)
        let cpu_sub = match s.cpu_temp_c {
            Some(t) => format!("{} cores · {:.0}°C", s.per_core.len().max(1), t),
            None => format!("{} cores", s.per_core.len().max(1)),
        };
        let cpu_card = sparkline_card(
            "CPU LOAD",
            format!("{:.1}%", s.cpu_pct),
            cpu_sub,
            &self.cpu_hist,
            c.accent_mint,
            c,
        );

        let ram_pct = if s.mem_total_mb > 0 {
            (s.mem_used_mb as f32 / s.mem_total_mb as f32) * 100.0
        } else {
            0.0
        };
        let ram_gb_u = s.mem_used_mb as f32 / 1024.0;
        let ram_gb_t = s.mem_total_mb as f32 / 1024.0;
        let ram_sub = if s.swap_total_mb > 0 {
            format!(
                "{ram_gb_u:.1} / {ram_gb_t:.1} GB · Swap {:.1}G",
                s.swap_used_mb as f32 / 1024.0
            )
        } else {
            format!("{ram_gb_u:.1} / {ram_gb_t:.1} GB")
        };
        let ram_card = sparkline_card(
            "MEMORY",
            format!("{ram_pct:.0}%"),
            ram_sub,
            &self.ram_hist,
            c.accent_cyan,
            c,
        );

        let gpu_main = match (s.gpu_util_pct, s.gpu_freq_mhz) {
            (Some(u), _) => format!("{u}%"),
            (None, Some(mhz)) => format!("{mhz} MHz"),
            _ => "IDLE".into(),
        };
        let mut gpu_parts = Vec::new();
        if let Some(mhz) = s.gpu_freq_mhz {
            gpu_parts.push(format!("{mhz} MHz"));
        }
        if let Some(t) = s.gpu_temp_c {
            gpu_parts.push(format!("{t:.0}°C"));
        }
        if let (Some(u), Some(tot)) = (s.gpu_vram_used_mb, s.gpu_vram_total_mb) {
            gpu_parts.push(format!("{u}/{tot}M"));
        }
        if let Some(rpm) = s.fan_rpm {
            gpu_parts.push(format!("{rpm} RPM"));
        }
        let gpu_sub = if gpu_parts.is_empty() {
            truncate_s(&s.gpu_name, 26)
        } else {
            gpu_parts.join(" · ")
        };
        let gpu_card = sparkline_card(
            &truncate_s(
                if s.gpu_name.is_empty() {
                    "GPU"
                } else {
                    &s.gpu_name
                },
                18,
            ),
            gpu_main,
            gpu_sub,
            &self.gpu_hist,
            c.pink,
            c,
        );

        let cards_row = row![cpu_card, ram_card, gpu_card].spacing(10);

        // Search & Sort Controls
        let search = text_input("Cari proses atau PID...", &self.query)
            .id(iced::widget::Id::new(SYSMON_SEARCH_ID))
            .on_input(SysMonMsg::QueryChanged)
            .padding([7, 11])
            .size(11.5)
            .width(Length::Fill)
            .style(move |_, status| {
                let focused = matches!(status, text_input::Status::Focused { .. });
                text_input::Style {
                    background: Background::Color(c.surface_hover),
                    border: Border {
                        color: if focused { c.accent_mint } else { c.surface_divider },
                        width: if focused { 1.6 } else { 1.1 },
                        radius: 9.0.into(),
                    },
                    icon: c.accent_mint,
                    placeholder: c.ink_sub,
                    value: c.ink,
                    selection: Color {
                        a: 0.35,
                        ..c.accent_mint
                    },
                }
            });

        let sort_btn = |mode: ProcSort| {
            let act = self.sort == mode;
            button(
                text(mode.label())
                    .font(BOLD_FONT)
                    .size(9.8)
                    .color(if act { c.on_accent } else { c.ink }),
            )
            .padding([5, 10])
            .on_press(SysMonMsg::SetSort(mode))
            .style(move |_, _| button::Style {
                background: Some(Background::Color(if act {
                    c.accent_mint
                } else {
                    c.surface_tile
                })),
                border: Border {
                    color: if act { c.line } else { c.surface_divider },
                    width: 1.1,
                    radius: 8.0.into(),
                },
                ..Default::default()
            })
        };

        let controls_row = row![
            search,
            sort_btn(ProcSort::Cpu),
            sort_btn(ProcSort::Ram),
            sort_btn(ProcSort::Name),
            button(text("\u{e5d5}").font(MS_FONT).size(15.0).color(c.ink))
                .padding([4, 8])
                .on_press(SysMonMsg::Refresh)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(c.surface_tile)),
                    border: Border {
                        color: c.surface_divider,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                }),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        // Process Table Header
        let tbl_hdr = row![
            text("PROSES").font(BOLD_FONT).size(9.2).color(c.ink_sub).width(Length::FillPortion(4)),
            text("PID").font(BOLD_FONT).size(9.2).color(c.ink_sub).width(Length::Fixed(62.0)),
            text("CPU").font(BOLD_FONT).size(9.2).color(c.ink_sub).width(Length::Fixed(64.0)),
            text("RAM").font(BOLD_FONT).size(9.2).color(c.ink_sub).width(Length::Fixed(78.0)),
            text("AKSI").font(BOLD_FONT).size(9.2).color(c.ink_sub).width(Length::Fixed(106.0)),
        ]
        .padding([2, 10])
        .spacing(6);

        let procs = self.filtered_processes();
        let mut proc_col = column![].spacing(4).width(Length::Fill);
        if procs.is_empty() {
            let (icon_cp, empty_msg) = if self.query.trim().is_empty() {
                ("\u{e8b8}", "Memuat daftar proses aktif…")
            } else {
                ("\u{e8b6}", "Tidak ada proses yang cocok.")
            };
            proc_col = proc_col.push(
                container(
                    column![
                        text(icon_cp)
                            .font(MS_FONT)
                            .size(26.0)
                            .color(c.accent_cyan),
                        text(empty_msg)
                            .font(MED_FONT)
                            .size(11.0)
                            .color(c.ink_sub),
                    ]
                    .spacing(6)
                    .align_x(Alignment::Center),
                )
                .padding([28, 10])
                .width(Length::Fill)
                .center_x(Length::Fill),
            );
        } else {
            for p in procs {
                let is_armed = self
                    .armed_kill
                    .is_some_and(|(pid, at)| pid == p.pid && at.elapsed() <= Duration::from_secs(4));
                let pid = p.pid;
                let cpu_col = if p.cpu_pct >= 50.0 {
                    c.coral
                } else if p.cpu_pct >= 15.0 {
                    c.yellow
                } else {
                    c.ink
                };

                let actions: Element<'a, SysMonMsg> = if !p.user_owned {
                    container(
                        text("SYS")
                            .font(BOLD_FONT)
                            .size(8.8)
                            .color(c.ink_sub),
                    )
                    .padding([3, 8])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(c.surface_tile)),
                        border: Border {
                            radius: 6.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .into()
                } else {
                    let end_btn = button(
                        text("End").font(BOLD_FONT).size(9.2).color(c.ink),
                    )
                    .padding([3, 8])
                    .on_press(SysMonMsg::TerminatePid(pid))
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(Background::Color(if hov {
                                mix_col(c.surface_tile, c.yellow, 0.35)
                            } else {
                                c.surface_tile
                            })),
                            border: Border {
                                color: if hov { c.yellow } else { c.line },
                                width: 1.3,
                                radius: 7.0.into(),
                            },
                            shadow: Shadow {
                                color: c.line_shadow,
                                offset: Vector::new(0.0, 1.5),
                                blur_radius: 0.0,
                            },
                            ..Default::default()
                        }
                    });

                    let kill_btn = button(
                        text(if is_armed { "Yakin?" } else { "Kill" })
                            .font(BOLD_FONT)
                            .size(9.2)
                            .color(if is_armed { c.on_accent } else { c.coral }),
                    )
                    .padding([3, 8])
                    .on_press(if is_armed {
                        SysMonMsg::ConfirmKillPid(pid)
                    } else {
                        SysMonMsg::ArmKillPid(pid)
                    })
                    .style(move |_, st| {
                        let hov = matches!(st, button::Status::Hovered);
                        button::Style {
                            background: Some(Background::Color(if is_armed {
                                c.coral
                            } else if hov {
                                mix_col(c.surface_tile, c.coral, 0.25)
                            } else {
                                c.surface_tile
                            })),
                            border: Border {
                                color: if is_armed { c.ring_white } else { c.coral },
                                width: 1.3,
                                radius: 7.0.into(),
                            },
                            shadow: Shadow {
                                color: c.line_shadow,
                                offset: Vector::new(0.0, 1.5),
                                blur_radius: 0.0,
                            },
                            ..Default::default()
                        }
                    });

                    row![end_btn, kill_btn].spacing(4).into()
                };

                let row_el = container(
                    row![
                        column![
                            text(truncate_s(&p.name, 28))
                                .font(BOLD_FONT)
                                .size(11.0)
                                .color(c.ink),
                            text(truncate_s(&p.cmd, 46))
                                .font(MED_FONT)
                                .size(8.8)
                                .color(c.ink_sub),
                        ]
                        .spacing(1)
                        .width(Length::FillPortion(4)),
                        text(format!("{}", p.pid))
                            .font(MED_FONT)
                            .size(10.2)
                            .color(c.ink_sub)
                            .width(Length::Fixed(62.0)),
                        text(format!("{:.1}%", p.cpu_pct))
                            .font(BOLD_FONT)
                            .size(10.4)
                            .color(cpu_col)
                            .width(Length::Fixed(64.0)),
                        text(format_mem_mb(p.mem_mb))
                            .font(MED_FONT)
                            .size(10.2)
                            .color(c.ink)
                            .width(Length::Fixed(78.0)),
                        container(actions).width(Length::Fixed(106.0)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([5, 10])
                .style(move |_| container::Style {
                    background: Some(Background::Color(c.surface_hover)),
                    border: Border {
                        color: Color {
                            a: 0.25,
                            ..c.surface_divider
                        },
                        width: 1.0,
                        radius: 9.0.into(),
                    },
                    ..Default::default()
                });

                proc_col = proc_col.push(row_el);
            }
        }

        let proc_scroll = scrollable(proc_col)
            .height(Length::Fixed(242.0))
            .width(Length::Fill);

        let hint = self
            .status_msg
            .as_ref()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(4))
            .map(|(m, _)| m.as_str())
            .unwrap_or("Refresh live 1Hz · Hanya proses user yang bisa di-End/Kill · Esc: Tutup");

        let footer = row![
            sekai_diamond(6.0, c.accent_cyan, Color::TRANSPARENT),
            text(hint).font(MED_FONT).size(10.0).color(c.ink_sub),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let card = sekai_card(
            column![header, cards_row, controls_row, tbl_hdr, proc_scroll, footer]
                .spacing(8)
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
        .on_press(SysMonMsg::Close)
        .on_right_press(SysMonMsg::Close);

        let fg = float(
            container(mouse_area(card).on_press(SysMonMsg::Noop))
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

fn push_ring(ring: &mut VecDeque<f32>, val: f32) {
    if ring.len() >= HISTORY_LEN {
        ring.pop_front();
    }
    ring.push_back(val);
}

fn format_mem_mb(mb: f32) -> String {
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{:.0} MB", mb)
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

fn sparkline_card<'a>(
    title: &str,
    big_val: String,
    subtitle: String,
    hist: &VecDeque<f32>,
    accent: Color,
    c: SekaiPalette,
) -> Element<'a, SysMonMsg> {
    let vals: Vec<f32> = hist.iter().copied().collect();
    let chart = Canvas::new(SparklineProgram { vals, accent, c })
        .width(Length::Fill)
        .height(Length::Fixed(48.0));

    container(
        column![
            row![
                sekai_diamond(6.0, accent, Color::TRANSPARENT),
                text(title.to_string())
                    .font(BOLD_FONT)
                    .size(9.4)
                    .color(c.ink_sub),
                Space::new().width(Length::Fill),
                text(big_val)
                    .font(BOLD_FONT)
                    .size(15.5)
                    .color(accent),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            chart,
            text(subtitle)
                .font(MED_FONT)
                .size(9.2)
                .color(c.ink_sub),
        ]
        .spacing(4),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .style(move |_| container::Style {
        background: Some(Background::Color(c.surface_hover)),
        border: Border {
            color: c.line,
            width: 1.5,
            radius: 13.0.into(),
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

struct SparklineProgram {
    vals: Vec<f32>,
    accent: Color,
    c: SekaiPalette,
}

impl canvas::Program<SysMonMsg> for SparklineProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(10.0);
        let h = bounds.height.max(10.0);

        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), 8.0.into()),
            Color {
                a: 0.22,
                ..self.c.line_shadow
            },
        );
        // Subtle 50% dashed reference line
        frame.stroke(
            &Path::line(Point::new(4.0, h * 0.5), Point::new(w - 4.0, h * 0.5)),
            Stroke::default()
                .with_color(Color {
                    a: 0.14,
                    ..self.c.surface_divider
                })
                .with_width(1.0),
        );

        if self.vals.len() >= 2 {
            let n = self.vals.len();
            let step = (w - 8.0) / ((HISTORY_LEN - 1).max(1) as f32);
            let x_start = w - 4.0 - step * ((n - 1) as f32);
            let pts: Vec<Point> = self
                .vals
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let x = x_start + (i as f32) * step;
                    let y = (h - 4.0) - (v.clamp(0.0, 100.0) / 100.0) * (h - 8.0);
                    Point::new(x, y)
                })
                .collect();

            let area = Path::new(|b| {
                b.move_to(Point::new(pts[0].x, h - 3.0));
                for &p in &pts {
                    b.line_to(p);
                }
                b.line_to(Point::new(pts[pts.len() - 1].x, h - 3.0));
                b.close();
            });
            let grad = canvas::gradient::Linear::new(Point::new(0.0, 2.0), Point::new(0.0, h))
                .add_stop(0.0, Color { a: 0.36, ..self.accent })
                .add_stop(1.0, Color { a: 0.02, ..self.accent });
            frame.fill(&area, grad);

            let line = Path::new(|b| {
                b.move_to(pts[0]);
                for &p in &pts[1..] {
                    b.line_to(p);
                }
            });
            frame.stroke(
                &line,
                Stroke::default().with_color(self.accent).with_width(1.9),
            );
            if let Some(&last) = pts.last() {
                frame.fill(&Path::circle(last, 2.8), self.accent);
            }
        }

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_and_sorts_processes_and_bounds_history_ring() {
        let mut st = SysMonitorState::new();
        for i in 0..80 {
            st.push_snapshot(SysMonitorSnapshot {
                cpu_pct: (i % 100) as f32,
                mem_used_mb: 4000,
                mem_total_mb: 16000,
                processes: vec![
                    ProcessEntry {
                        pid: 101,
                        name: "firefox".into(),
                        cmd: "/usr/bin/firefox".into(),
                        cpu_pct: 12.0,
                        mem_mb: 950.0,
                        user_owned: true,
                    },
                    ProcessEntry {
                        pid: 102,
                        name: "alacritty".into(),
                        cmd: "alacritty".into(),
                        cpu_pct: 25.0,
                        mem_mb: 120.0,
                        user_owned: true,
                    },
                ],
                ..Default::default()
            });
        }
        assert_eq!(st.cpu_hist.len(), HISTORY_LEN);
        st.sort = ProcSort::Cpu;
        assert_eq!(st.filtered_processes()[0].pid, 102);
        st.sort = ProcSort::Ram;
        assert_eq!(st.filtered_processes()[0].pid, 101);
        st.query = "fire".into();
        assert_eq!(st.filtered_processes().len(), 1);
    }
}
