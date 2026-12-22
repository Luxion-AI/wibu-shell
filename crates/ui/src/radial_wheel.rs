//! SekaiPop Arcade Sticker Wheel: an 8-slice radial quick-menu featuring:
//! - Double-ring outer arcade bumper + 48 micro-tick dial marks & boundary diamonds
//! - Radial halftone `DotField` across the dark-enamel backing disc
//! - Double-outlined enamel wedges with slanted glossy bands on the active slice
//! - Animated `Spring1D` rotating compass reticle needle pointing at the selected sector
//! - Center enamel medallion showcasing the active icon badge, title, subtitle & keycap

use crate::anim::Spring1D;
use crate::sekai::{BOLD_FONT, MED_FONT, MS_FONT, SekaiPalette, mix_col, sekai_keycap};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Fill, Frame, Path, Stroke};
use iced::widget::{Space, container, row, stack, text};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Length, Point, Rectangle, Shadow, Size,
    Vector,
};
use std::time::Instant;
use wibu_proto::ThemePalette;

const WHEEL_SIZE: f32 = 600.0;
const SECTORS: usize = 8;
const TAU: f32 = std::f32::consts::TAU;
const FRAC_PI_2: f32 = std::f32::consts::FRAC_PI_2;
const ANGLE_PER: f32 = TAU / SECTORS as f32;
const WEDGE_INNER: f32 = 90.0;
const WEDGE_OUTER: f32 = 228.0;
const WEDGE_GAP: f32 = 0.042;
const HUB_RADIUS: f32 = 79.0;
const HUB_DEAD_RADIUS: f32 = 80.0;
const WHEEL_DEAD_RADIUS: f32 = 278.0;
const POP_OFFSET: f32 = 16.0;
const ARC_STEPS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WheelAction {
    Snip,
    Ocr,
    Picker,
    Wallpapers,
    ControlHub,
    EqPad,
    Clipboard,
    Lock,
}

impl WheelAction {
    pub const ALL: [Self; SECTORS] = [
        Self::Snip,
        Self::Ocr,
        Self::Picker,
        Self::Wallpapers,
        Self::ControlHub,
        Self::EqPad,
        Self::Clipboard,
        Self::Lock,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Snip => "Snip",
            Self::Ocr => "OCR",
            Self::Picker => "Picker",
            Self::Wallpapers => "Walls",
            Self::ControlHub => "Hub",
            Self::EqPad => "EQ Pad",
            Self::Clipboard => "Clips",
            Self::Lock => "Lock",
        }
    }

    pub const fn full_label(self) -> &'static str {
        match self {
            Self::Snip => "Snip Region",
            Self::Ocr => "OCR Text",
            Self::Picker => "Color Picker",
            Self::Wallpapers => "Wallpapers",
            Self::ControlHub => "Armoury Hub",
            Self::EqPad => "EQ Pad",
            Self::Clipboard => "Clipboard",
            Self::Lock => "Lock Screen",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Snip => "Capture screen area",
            Self::Ocr => "Extract text live",
            Self::Picker => "Zoom pixel loupe",
            Self::Wallpapers => "Walls & Matugen",
            Self::ControlHub => "System controls",
            Self::EqPad => "ROG Audio DSP",
            Self::Clipboard => "History & pins",
            Self::Lock => "Secure session",
        }
    }

    /// Codepoints verified present in `MaterialSymbolsRounded` (`MS_FONT`).
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Snip => "\u{e3b0}",
            Self::Ocr => "\u{e412}",
            Self::Picker => "\u{e3b8}",
            Self::Wallpapers => "\u{e3f4}",
            Self::ControlHub => "\u{e429}",
            Self::EqPad => "\u{e01d}",
            Self::Clipboard => "\u{e14f}",
            Self::Lock => "\u{e897}",
        }
    }

    pub const fn key_digit(self) -> &'static str {
        match self {
            Self::Snip => "1",
            Self::Ocr => "2",
            Self::Picker => "3",
            Self::Wallpapers => "4",
            Self::ControlHub => "5",
            Self::EqPad => "6",
            Self::Clipboard => "7",
            Self::Lock => "8",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum WheelMsg {
    Hover(Option<usize>),
    Cancel,
    Activate(WheelAction),
}

pub struct RadialWheelState {
    pub selected: Option<usize>,
    closing: bool,
    open_spring: Spring1D,
    slice_pops: [Spring1D; SECTORS],
    needle_spring: Spring1D,
    last_tick: Option<Instant>,
}

impl Default for RadialWheelState {
    fn default() -> Self {
        Self::new()
    }
}

fn sector_mid_angle(idx: usize) -> f32 {
    -FRAC_PI_2 + ANGLE_PER * (idx as f32 + 0.5)
}

fn shortest_angle_target(current: f32, target: f32) -> f32 {
    let diff = (target - current + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
    current + diff
}

impl RadialWheelState {
    pub fn new() -> Self {
        let init_angle = sector_mid_angle(0);
        Self {
            selected: Some(0),
            closing: false,
            open_spring: Spring1D::new(0.0, 320.0, 24.0),
            slice_pops: [Spring1D::new(0.0, 420.0, 27.0); SECTORS],
            needle_spring: Spring1D::new(init_angle, 440.0, 28.0),
            last_tick: None,
        }
    }

    pub fn start_open(&mut self) {
        self.closing = false;
        self.selected = Some(0);
        self.last_tick = None;
        self.open_spring.stiffness = 320.0;
        self.open_spring.damping = 23.0;
        self.open_spring.snap(0.0);
        self.open_spring.set_target(1.0);
        self.needle_spring.snap(sector_mid_angle(0));
        for (i, sp) in self.slice_pops.iter_mut().enumerate() {
            sp.snap(0.0);
            sp.set_target(if i == 0 { 1.0 } else { 0.0 });
        }
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        self.last_tick = Some(now);
    }

    pub fn start_close(&mut self) {
        self.closing = true;
        self.open_spring.stiffness = 420.0;
        self.open_spring.damping = 38.0;
        self.open_spring.set_target(0.0);
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn has_active_anim(&self) -> bool {
        !self.open_spring.is_settled()
            || !self.needle_spring.is_settled()
            || self.slice_pops.iter().any(|s| !s.is_settled())
    }

    /// Advances all springs. Returns `true` when a close animation finished.
    pub fn step_anim(&mut self, now: Instant) -> bool {
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.016)
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);
        let moving_open = self.open_spring.step(dt);
        let _ = self.needle_spring.step(dt);
        for (i, sp) in self.slice_pops.iter_mut().enumerate() {
            sp.set_target(if self.selected == Some(i) { 1.0 } else { 0.0 });
            let _ = sp.step(dt);
        }
        self.closing && (!moving_open || self.open_spring.pos <= 0.02)
    }

    pub fn step_sel(&mut self, delta: i32) {
        let cur = self.selected.unwrap_or(0) as i32;
        let next = (cur + delta).rem_euclid(SECTORS as i32) as usize;
        self.selected = Some(next);
        self.sync_slice_targets();
    }

    pub fn select_index(&mut self, idx: usize) {
        if idx < SECTORS {
            self.selected = Some(idx);
            self.sync_slice_targets();
        }
    }

    fn sync_slice_targets(&mut self) {
        for (i, sp) in self.slice_pops.iter_mut().enumerate() {
            sp.set_target(if self.selected == Some(i) { 1.0 } else { 0.0 });
        }
        if let Some(i) = self.selected {
            let tgt = shortest_angle_target(self.needle_spring.pos, sector_mid_angle(i));
            self.needle_spring.set_target(tgt);
        }
    }

    pub fn selected_action(&self) -> Option<WheelAction> {
        self.selected.and_then(|i| WheelAction::ALL.get(i).copied())
    }

    /// Sector under a wheel-space cursor, clockwise from top (`-PI/2`).
    pub fn sector_from_cursor(p: Point) -> Option<usize> {
        let c = WHEEL_SIZE * 0.5;
        let dx = p.x - c;
        let dy = p.y - c;
        let dist = dx.hypot(dy);
        if !(HUB_DEAD_RADIUS..=WHEEL_DEAD_RADIUS).contains(&dist) {
            return None;
        }
        let theta = dy.atan2(dx) + FRAC_PI_2;
        let sector = (theta / ANGLE_PER).rem_euclid(SECTORS as f32).floor() as usize;
        Some(sector % SECTORS)
    }

    pub fn view<'a>(&'a self, palette: &'a ThemePalette) -> Element<'a, WheelMsg> {
        let c = SekaiPalette::from_theme(palette);
        let p = self.open_spring.pos.clamp(0.0, 1.15);
        let scrim_a = (0.54 * p.min(1.0)).clamp(0.0, 0.58);

        let wheel = Canvas::new(WheelCanvas {
            c,
            open_p: p,
            selected: self.selected,
            pops: self.slice_pops.map(|s| s.pos),
            needle_angle: self.needle_spring.pos,
        })
        .width(Length::Fixed(WHEEL_SIZE))
        .height(Length::Fixed(WHEEL_SIZE));

        let hint = container(
            row![
                sekai_keycap("1–8", c),
                text("run").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("↑↓←→", c),
                text("move").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Enter", c),
                text("open").font(MED_FONT).size(10.5).color(c.ink_sub),
                Space::new().width(6),
                sekai_keycap("Esc", c),
                text("close").font(MED_FONT).size(10.5).color(c.ink_sub),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 16])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface)),
            border: Border {
                color: c.ring_white,
                width: 2.0,
                radius: 15.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 4.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        });

        let scrim = container(
            container(
                iced::widget::column![wheel, Space::new().height(8), hint]
                    .align_x(Alignment::Center),
            )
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
        });

        stack![scrim].width(Length::Fill).height(Length::Fill).into()
    }
}

fn wedge_path(center: Point, idx: usize, inner: f32, outer: f32) -> Path {
    let start = -FRAC_PI_2 + ANGLE_PER * (idx as f32) + WEDGE_GAP * 0.5;
    let end = start + ANGLE_PER - WEDGE_GAP;
    let pt = |a: f32, r: f32| Point::new(center.x + a.cos() * r, center.y + a.sin() * r);
    Path::new(|b| {
        b.move_to(pt(start, outer));
        for s in 1..=ARC_STEPS {
            let t = s as f32 / ARC_STEPS as f32;
            b.line_to(pt(start + (end - start) * t, outer));
        }
        for s in (0..=ARC_STEPS).rev() {
            let t = s as f32 / ARC_STEPS as f32;
            b.line_to(pt(start + (end - start) * t, inner));
        }
        b.close();
    })
}

fn arc_stroke_path(center: Point, radius: f32, start: f32, end: f32) -> Path {
    Path::new(|b| {
        for s in 0..=14 {
            let t = s as f32 / 14.0;
            let a = start + (end - start) * t;
            let p = Point::new(center.x + a.cos() * radius, center.y + a.sin() * radius);
            if s == 0 {
                b.move_to(p);
            } else {
                b.line_to(p);
            }
        }
    })
}

fn diamond_path(center: Point, r: f32) -> Path {
    Path::new(|b| {
        b.move_to(Point::new(center.x, center.y - r));
        b.line_to(Point::new(center.x + r, center.y));
        b.line_to(Point::new(center.x, center.y + r));
        b.line_to(Point::new(center.x - r, center.y));
        b.close();
    })
}

fn draw_centered_text(
    frame: &mut Frame,
    content: String,
    position: Point,
    size: f32,
    font: iced::Font,
    color: Color,
) {
    frame.fill_text(canvas::Text {
        content,
        position,
        color,
        size: size.into(),
        font,
        align_x: Alignment::Center.into(),
        align_y: iced::alignment::Vertical::Center,
        ..Default::default()
    });
}

/// Draw chunky sticker-style outlined text inside Canvas (dark halo + crisp foreground).
fn draw_sticker_label(
    frame: &mut Frame,
    content: String,
    position: Point,
    size: f32,
    font: iced::Font,
    fg: Color,
    outline: Color,
) {
    for (ox, oy) in [(-1.3, 0.0), (1.3, 0.0), (0.0, -1.3), (0.0, 1.3), (0.0, 1.8)] {
        draw_centered_text(
            frame,
            content.clone(),
            Point::new(position.x + ox, position.y + oy),
            size,
            font,
            outline,
        );
    }
    draw_centered_text(frame, content, position, size, font, fg);
}

struct WheelCanvas {
    c: SekaiPalette,
    open_p: f32,
    selected: Option<usize>,
    pops: [f32; SECTORS],
    needle_angle: f32,
}

impl canvas::Program<WheelMsg> for WheelCanvas {
    type State = Option<usize>;

    fn update(
        &self,
        last_hover: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<WheelMsg>> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let next = cursor
                    .position_in(bounds)
                    .and_then(RadialWheelState::sector_from_cursor);
                if next != *last_hover {
                    *last_hover = next;
                    return Some(canvas::Action::publish(WheelMsg::Hover(next)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let msg = match cursor
                    .position_in(bounds)
                    .and_then(RadialWheelState::sector_from_cursor)
                {
                    Some(i) => WheelMsg::Activate(WheelAction::ALL[i]),
                    None => WheelMsg::Cancel,
                };
                Some(canvas::Action::publish(msg).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                Some(canvas::Action::publish(WheelMsg::Cancel).and_capture())
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor
            .position_in(bounds)
            .and_then(RadialWheelState::sector_from_cursor)
            .is_some()
        {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Idle
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = self.c;
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let scale = (0.72 + 0.28 * self.open_p).max(0.1);
        let inner = WEDGE_INNER * scale;
        let outer = WEDGE_OUTER * scale;

        // 1. Double-ring outer arcade bumper + recessed enamel dial track.
        let bumper_r = (WEDGE_OUTER + 31.0) * scale;
        let ring_r = (WEDGE_OUTER + 24.0) * scale;
        let dial_r = (WEDGE_OUTER + 16.0) * scale;
        frame.fill(
            &Path::circle(Point::new(center.x + 4.0, center.y + 8.0), bumper_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(center, bumper_r), c.surface_hover);
        frame.stroke(
            &Path::circle(center, bumper_r),
            Stroke::default().with_color(c.line).with_width(3.6),
        );
        frame.stroke(
            &Path::circle(center, bumper_r - 3.6),
            Stroke::default().with_color(c.ring_white).with_width(2.0),
        );
        frame.fill(&Path::circle(center, dial_r), c.surface);
        frame.stroke(
            &Path::circle(center, dial_r),
            Stroke::default()
                .with_color(Color {
                    a: 0.45,
                    ..c.surface_divider
                })
                .with_width(1.4),
        );

        // 2. Radial halftone DotField across the backing track (SekaiPop DNA).
        let dot_rings = [104.0, 128.0, 154.0, 180.0, 206.0, 236.0];
        for (ri, &rr) in dot_rings.iter().enumerate() {
            let r = rr * scale;
            let count = 24 + ri * 8;
            let a = (0.14 - ri as f32 * 0.015).max(0.05);
            let dot_col = Color { a, ..c.ring_white };
            let phase = if ri % 2 == 1 {
                TAU / (count as f32 * 2.0)
            } else {
                0.0
            };
            for k in 0..count {
                let ang = phase + TAU * (k as f32 / count as f32);
                let pt = Point::new(center.x + ang.cos() * r, center.y + ang.sin() * r);
                frame.fill(&Path::circle(pt, 1.55 * scale), dot_col);
            }
        }

        // 3. 48 radial micro-tick dial marks + sector boundary diamonds.
        for t in 0..48 {
            let ang = -FRAC_PI_2 + TAU * (t as f32 / 48.0);
            let is_boundary = t % 6 == 0;
            let r0 = ring_r - if is_boundary { 2.0 } else { 1.0 } * scale;
            let r1 = bumper_r - 7.0 * scale;
            if is_boundary {
                let dp = Point::new(center.x + ang.cos() * (ring_r + 0.5 * scale), center.y + ang.sin() * (ring_r + 0.5 * scale));
                frame.fill(&diamond_path(dp, 3.6 * scale), c.ring_white);
            } else {
                let tick = Path::line(
                    Point::new(center.x + ang.cos() * r0, center.y + ang.sin() * r0),
                    Point::new(center.x + ang.cos() * r1, center.y + ang.sin() * r1),
                );
                frame.stroke(
                    &tick,
                    Stroke::default()
                        .with_color(Color {
                            a: 0.42,
                            ..c.surface_divider
                        })
                        .with_width(1.2 * scale),
                );
            }
        }

        let slice_accents = [
            c.accent_mint,
            c.yellow,
            c.pink,
            c.accent_cyan,
            c.accent_alt,
            c.green,
            c.lavender,
            c.coral,
        ];

        // 4. 8 tactile double-outlined enamel wedges.
        for i in 0..SECTORS {
            let action = WheelAction::ALL[i];
            let selected = self.selected == Some(i);
            let pop = self.pops[i].max(0.0);
            let mid = sector_mid_angle(i);
            let start = -FRAC_PI_2 + ANGLE_PER * (i as f32) + WEDGE_GAP * 0.5;
            let end = start + ANGLE_PER - WEDGE_GAP;
            let off = POP_OFFSET * pop * scale;
            let popped = Point::new(center.x + mid.cos() * off, center.y + mid.sin() * off);

            let wedge = wedge_path(popped, i, inner, outer);
            let accent = slice_accents[i];

            // Hard offset shadow (always present slightly for tactile enamel depth!)
            let sh_off = if pop > 0.04 { 5.5 } else { 3.0 };
            let sh = wedge_path(
                Point::new(popped.x + 2.0, popped.y + sh_off),
                i,
                inner,
                outer,
            );
            frame.fill(&sh, c.line_shadow);

            let fill_style = if selected {
                let top_pt = Point::new(popped.x + mid.cos() * outer, popped.y + mid.sin() * outer);
                let bot_pt = Point::new(popped.x + mid.cos() * inner, popped.y + mid.sin() * inner);
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(accent, c.ring_white, 0.24))
                    .add_stop(1.0, accent);
                Fill::from(canvas::Gradient::Linear(grad))
            } else {
                let top_pt = Point::new(popped.x + mid.cos() * outer, popped.y + mid.sin() * outer);
                let bot_pt = Point::new(popped.x + mid.cos() * inner, popped.y + mid.sin() * inner);
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(c.surface_hover, c.surface, 0.3))
                    .add_stop(1.0, c.surface);
                Fill::from(canvas::Gradient::Linear(grad))
            };
            frame.fill(&wedge, fill_style);

            // Clipped slanted glossy stage-light band & halftone sparkle on active slice!
            if selected {
                let band_a = start + (end - start) * 0.22;
                let band_b = start + (end - start) * 0.42;
                let glossy = Path::new(|b| {
                    b.move_to(Point::new(
                        popped.x + band_a.cos() * (inner + 4.0 * scale),
                        popped.y + band_a.sin() * (inner + 4.0 * scale),
                    ));
                    b.line_to(Point::new(
                        popped.x + band_b.cos() * (outer - 4.0 * scale),
                        popped.y + band_b.sin() * (outer - 4.0 * scale),
                    ));
                    let band_c = band_b + 0.08;
                    b.line_to(Point::new(
                        popped.x + band_c.cos() * (outer - 4.0 * scale),
                        popped.y + band_c.sin() * (outer - 4.0 * scale),
                    ));
                    let band_d = band_a + 0.08;
                    b.line_to(Point::new(
                        popped.x + band_d.cos() * (inner + 4.0 * scale),
                        popped.y + band_d.sin() * (inner + 4.0 * scale),
                    ));
                    b.close();
                });
                frame.fill(
                    &glossy,
                    Color {
                        a: 0.24,
                        ..c.ring_white
                    },
                );
            } else {
                // Subtle accent arc hint along outer rim of inactive wedge
                let spec_arc = arc_stroke_path(
                    popped,
                    outer - 5.0 * scale,
                    start + 0.05,
                    end - 0.05,
                );
                frame.stroke(
                    &spec_arc,
                    Stroke::default()
                        .with_color(Color { a: 0.55, ..accent })
                        .with_width(3.0 * scale),
                );
            }

            // Double-ring wedge border (SekaiPop dark outer + crisp white inner).
            frame.stroke(
                &wedge,
                Stroke::default()
                    .with_color(c.line)
                    .with_width(if selected { 3.0 } else { 2.0 }),
            );
            let inner_rim = wedge_path(popped, i, inner + 2.6, outer - 2.6);
            frame.stroke(
                &inner_rim,
                Stroke::default()
                    .with_color(if selected {
                        c.ring_white
                    } else {
                        Color {
                            a: 0.32,
                            ..c.ring_white
                        }
                    })
                    .with_width(if selected { 1.9 } else { 1.0 }),
            );

            // Icon + label + double-outlined keycap digit pill along bisector.
            let label_r = (inner + outer) * 0.5;
            let icon_pt = Point::new(
                popped.x + mid.cos() * (label_r - 17.0 * scale),
                popped.y + mid.sin() * (label_r - 17.0 * scale),
            );
            let txt_pt = Point::new(
                popped.x + mid.cos() * (label_r + 17.0 * scale),
                popped.y + mid.sin() * (label_r + 17.0 * scale),
            );
            let digit_pt = Point::new(
                popped.x + mid.cos() * (outer - 22.0 * scale),
                popped.y + mid.sin() * (outer - 22.0 * scale),
            );

            if selected {
                draw_centered_text(
                    &mut frame,
                    action.icon().to_string(),
                    Point::new(icon_pt.x, icon_pt.y + 1.4),
                    26.0 * scale,
                    MS_FONT,
                    Color { a: 0.35, ..c.line },
                );
                draw_centered_text(
                    &mut frame,
                    action.icon().to_string(),
                    icon_pt,
                    26.0 * scale,
                    MS_FONT,
                    c.on_accent,
                );
                draw_sticker_label(
                    &mut frame,
                    action.label().to_string(),
                    txt_pt,
                    11.2 * scale,
                    BOLD_FONT,
                    c.ring_white,
                    c.line,
                );
            } else {
                draw_centered_text(
                    &mut frame,
                    action.icon().to_string(),
                    icon_pt,
                    23.5 * scale,
                    MS_FONT,
                    mix_col(c.ink, accent, 0.28),
                );
                draw_centered_text(
                    &mut frame,
                    action.label().to_string(),
                    txt_pt,
                    10.6 * scale,
                    BOLD_FONT,
                    c.ink_sub,
                );
            }

            let chip_sz = Size::new(20.0 * scale, 16.0 * scale);
            let chip_pos = Point::new(
                digit_pt.x - chip_sz.width * 0.5,
                digit_pt.y - chip_sz.height * 0.5,
            );
            let chip_rect = Path::rounded_rectangle(chip_pos, chip_sz, 6.0.into());
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(chip_pos.x, chip_pos.y + 1.8),
                    chip_sz,
                    6.0.into(),
                ),
                c.line_shadow,
            );
            frame.fill(&chip_rect, if selected { c.line } else { c.chip_fill });
            frame.stroke(
                &chip_rect,
                Stroke::default()
                    .with_color(if selected {
                        c.ring_white
                    } else {
                        Color { a: 0.65, ..accent }
                    })
                    .with_width(1.3),
            );
            draw_centered_text(
                &mut frame,
                action.key_digit().to_string(),
                digit_pt,
                9.2 * scale,
                BOLD_FONT,
                if selected { c.ring_white } else { c.ink },
            );
        }

        // 5. Animated rotating compass reticle needle pointing at active slice!
        let active_idx = self.selected.unwrap_or(0);
        let active_accent = slice_accents[active_idx];
        let hub_r = HUB_RADIUS * scale;
        let na = self.needle_angle;
        let perp = na + FRAC_PI_2;
        let tip = Point::new(
            center.x + na.cos() * (hub_r + 14.0 * scale),
            center.y + na.sin() * (hub_r + 14.0 * scale),
        );
        let base_l = Point::new(
            center.x + na.cos() * (hub_r - 2.0 * scale) + perp.cos() * 9.5 * scale,
            center.y + na.sin() * (hub_r - 2.0 * scale) + perp.sin() * 9.5 * scale,
        );
        let base_r = Point::new(
            center.x + na.cos() * (hub_r - 2.0 * scale) - perp.cos() * 9.5 * scale,
            center.y + na.sin() * (hub_r - 2.0 * scale) - perp.sin() * 9.5 * scale,
        );
        let needle = Path::new(|b| {
            b.move_to(tip);
            b.line_to(base_l);
            b.line_to(base_r);
            b.close();
        });
        frame.fill(&needle, active_accent);
        frame.stroke(
            &needle,
            Stroke::default().with_color(c.line).with_width(2.0),
        );

        // 6. Center double-ring enamel medallion hub with active icon badge + keycap.
        frame.fill(
            &Path::circle(Point::new(center.x + 2.5, center.y + 5.5), hub_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(center, hub_r), c.surface);
        frame.stroke(
            &Path::circle(center, hub_r),
            Stroke::default().with_color(c.line).with_width(3.2),
        );
        frame.stroke(
            &Path::circle(center, hub_r - 3.6),
            Stroke::default().with_color(c.ring_white).with_width(2.0),
        );

        let (hub_icon, hub_title, hub_sub, hub_key) =
            match self.selected.and_then(|i| WheelAction::ALL.get(i)) {
                Some(act) => (act.icon(), act.full_label(), act.subtitle(), act.key_digit()),
                None => ("\u{e5c3}", "Quick Wheel", "Pick an action", "1–8"),
            };

        let badge_c = Point::new(center.x, center.y - 31.0 * scale);
        let badge_r = 21.0 * scale;
        frame.fill(
            &Path::circle(Point::new(badge_c.x, badge_c.y + 2.2), badge_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(badge_c, badge_r), active_accent);
        frame.stroke(
            &Path::circle(badge_c, badge_r),
            Stroke::default().with_color(c.ring_white).with_width(1.8),
        );
        draw_centered_text(
            &mut frame,
            hub_icon.to_string(),
            badge_c,
            21.0 * scale,
            MS_FONT,
            c.on_accent,
        );

        draw_centered_text(
            &mut frame,
            hub_title.to_string(),
            Point::new(center.x, center.y + 4.0 * scale),
            13.6 * scale,
            BOLD_FONT,
            c.ink,
        );
        draw_centered_text(
            &mut frame,
            hub_sub.to_string(),
            Point::new(center.x, center.y + 22.0 * scale),
            9.2 * scale,
            MED_FONT,
            c.ink_sub,
        );

        // Bevelled keycap pill inside bottom of hub medallion
        let kc_sz = Size::new(28.0 * scale, 17.0 * scale);
        let kc_pos = Point::new(center.x - kc_sz.width * 0.5, center.y + 37.0 * scale);
        let kc_path = Path::rounded_rectangle(kc_pos, kc_sz, 6.0.into());
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(kc_pos.x, kc_pos.y + 2.0),
                kc_sz,
                6.0.into(),
            ),
            c.line_shadow,
        );
        frame.fill(&kc_path, c.chip_fill);
        frame.stroke(
            &kc_path,
            Stroke::default().with_color(c.ring_white).with_width(1.2),
        );
        draw_centered_text(
            &mut frame,
            hub_key.to_string(),
            Point::new(center.x, kc_pos.y + kc_sz.height * 0.5),
            9.5 * scale,
            BOLD_FONT,
            c.ring_white,
        );

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sector_from_cursor_maps_clockwise_from_top() {
        let c = WHEEL_SIZE * 0.5;
        let r = (WEDGE_INNER + WEDGE_OUTER) * 0.5;
        assert_eq!(RadialWheelState::sector_from_cursor(Point::new(c, c)), None);
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c + 400.0, c)),
            None
        );
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c + 8.0, c - r)),
            Some(0)
        );
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c + r, c + 8.0)),
            Some(2)
        );
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c - 8.0, c + r)),
            Some(4)
        );
        assert_eq!(
            RadialWheelState::sector_from_cursor(Point::new(c - r, c - 8.0)),
            Some(6)
        );
    }

    #[test]
    fn wheel_spring_opens_cycles_and_closes() {
        let mut st = RadialWheelState::new();
        let t0 = Instant::now();
        st.start_open();
        st.notify_surface_ready(t0);
        assert!(!st.is_closing());
        assert_eq!(st.selected_action(), Some(WheelAction::Snip));

        st.step_sel(-1);
        assert_eq!(st.selected, Some(7));
        assert_eq!(st.selected_action(), Some(WheelAction::Lock));
        st.step_sel(2);
        assert_eq!(st.selected, Some(1));

        for i in 1..=60 {
            let _ = st.step_anim(t0 + Duration::from_millis(i * 16));
        }
        assert!(st.open_spring.pos > 0.95);

        st.start_close();
        assert!(st.is_closing());
        let mut closed = false;
        for i in 61..=140 {
            if st.step_anim(t0 + Duration::from_millis(i * 16)) {
                closed = true;
                break;
            }
        }
        assert!(closed);
    }
}
