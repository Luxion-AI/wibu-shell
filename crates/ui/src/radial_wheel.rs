//! SekaiPop Radial Quick-Wheel: an 8-slice tactile arcade pie menu rendered on a
//! centered Canvas over a dark-enamel scrim. Wedges pop radially outward with
//! `Spring1D` physics, active slices use the palette accent gradient with dark ink,
//! inactive slices use dark enamel plates, and the center medallion previews the
//! selected action with a diamond reticle.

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

const WHEEL_SIZE: f32 = 560.0;
const SECTORS: usize = 8;
const TAU: f32 = std::f32::consts::TAU;
const FRAC_PI_2: f32 = std::f32::consts::FRAC_PI_2;
const ANGLE_PER: f32 = TAU / SECTORS as f32;
const WEDGE_INNER: f32 = 84.0;
const WEDGE_OUTER: f32 = 224.0;
const WEDGE_GAP: f32 = 0.036;
const HUB_RADIUS: f32 = 74.0;
const HUB_DEAD_RADIUS: f32 = 76.0;
const WHEEL_DEAD_RADIUS: f32 = 260.0;
const POP_OFFSET: f32 = 14.0;
const ARC_STEPS: usize = 18;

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
            Self::Wallpapers => "Wallpapers",
            Self::ControlHub => "Hub",
            Self::EqPad => "EQ Pad",
            Self::Clipboard => "Clipboard",
            Self::Lock => "Lock",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Snip => "Capture region",
            Self::Ocr => "Extract screen text",
            Self::Picker => "Pick pixel color",
            Self::Wallpapers => "Walls & themes",
            Self::ControlHub => "Armoury Control Hub",
            Self::EqPad => "ROG Audio EQ Pad",
            Self::Clipboard => "Clipboard history",
            Self::Lock => "Lock session",
        }
    }

    /// All codepoints verified present in `MaterialSymbolsRounded` (`MS_FONT`).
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
    last_tick: Option<Instant>,
}

impl Default for RadialWheelState {
    fn default() -> Self {
        Self::new()
    }
}

impl RadialWheelState {
    pub fn new() -> Self {
        Self {
            selected: Some(0),
            closing: false,
            open_spring: Spring1D::new(0.0, 320.0, 25.0),
            slice_pops: [Spring1D::new(0.0, 420.0, 28.0); SECTORS],
            last_tick: None,
        }
    }

    pub fn start_open(&mut self) {
        self.closing = false;
        self.selected = Some(0);
        self.last_tick = None;
        self.open_spring.stiffness = 320.0;
        self.open_spring.damping = 24.0;
        self.open_spring.snap(0.0);
        self.open_spring.set_target(1.0);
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
        self.open_spring.stiffness = 400.0;
        self.open_spring.damping = 38.0;
        self.open_spring.set_target(0.0);
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn has_active_anim(&self) -> bool {
        !self.open_spring.is_settled() || self.slice_pops.iter().any(|s| !s.is_settled())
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
        let scrim_a = (0.50 * p.min(1.0)).clamp(0.0, 0.55);

        let wheel = Canvas::new(WheelCanvas {
            c,
            open_p: p,
            selected: self.selected,
            pops: self.slice_pops.map(|s| s.pos),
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
        .padding([7, 14])
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface)),
            border: Border {
                color: c.ring_white,
                width: 1.8,
                radius: 14.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 3.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        });

        let scrim = container(
            container(
                iced::widget::column![
                    wheel,
                    Space::new().height(10),
                    hint,
                ]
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
            background: Some(Background::Color(Color { a: scrim_a, ..c.line })),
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

struct WheelCanvas {
    c: SekaiPalette,
    open_p: f32,
    selected: Option<usize>,
    pops: [f32; SECTORS],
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

        // Outer enamel backing shadow & ring.
        let backing_r = (WEDGE_OUTER + 18.0) * scale;
        frame.fill(
            &Path::circle(Point::new(center.x + 3.0, center.y + 6.0), backing_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(center, backing_r), c.surface);
        frame.stroke(
            &Path::circle(center, backing_r),
            Stroke::default().with_color(c.line).with_width(3.0),
        );
        frame.stroke(
            &Path::circle(center, backing_r - 3.0),
            Stroke::default().with_color(c.ring_white).with_width(1.8),
        );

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

        for i in 0..SECTORS {
            let action = WheelAction::ALL[i];
            let selected = self.selected == Some(i);
            let pop = self.pops[i].max(0.0);
            let mid = -FRAC_PI_2 + ANGLE_PER * (i as f32 + 0.5);
            let off = POP_OFFSET * pop * scale;
            let popped = Point::new(center.x + mid.cos() * off, center.y + mid.sin() * off);

            let wedge = wedge_path(popped, i, inner, outer);
            if pop > 0.04 {
                let sh = wedge_path(
                    Point::new(popped.x + 2.0, popped.y + 4.5),
                    i,
                    inner,
                    outer,
                );
                frame.fill(&sh, c.line_shadow);
            }

            let fill_style = if selected {
                let top_pt = Point::new(popped.x + mid.cos() * outer, popped.y + mid.sin() * outer);
                let bot_pt = Point::new(popped.x + mid.cos() * inner, popped.y + mid.sin() * inner);
                let grad = canvas::gradient::Linear::new(top_pt, bot_pt)
                    .add_stop(0.0, mix_col(slice_accents[i], c.ring_white, 0.14))
                    .add_stop(1.0, slice_accents[i]);
                Fill::from(canvas::Gradient::Linear(grad))
            } else {
                Fill::from(mix_col(c.surface, c.surface_hover, 0.55))
            };
            frame.fill(&wedge, fill_style);

            frame.stroke(
                &wedge,
                Stroke::default()
                    .with_color(if selected { c.line } else { c.surface_divider })
                    .with_width(if selected { 2.4 } else { 1.3 }),
            );
            if selected {
                let rim = wedge_path(popped, i, inner + 2.5, outer - 2.5);
                frame.stroke(
                    &rim,
                    Stroke::default().with_color(c.ring_white).with_width(1.6),
                );
            }

            // Icon + label + digit chip along slice bisector (extra separation prevents brush).
            let label_r = (inner + outer) * 0.5;
            let icon_pt = Point::new(
                popped.x + mid.cos() * (label_r - 16.0 * scale),
                popped.y + mid.sin() * (label_r - 16.0 * scale),
            );
            let txt_pt = Point::new(
                popped.x + mid.cos() * (label_r + 20.0 * scale),
                popped.y + mid.sin() * (label_r + 20.0 * scale),
            );
            let digit_pt = Point::new(
                popped.x + mid.cos() * (outer - 21.0 * scale),
                popped.y + mid.sin() * (outer - 21.0 * scale),
            );

            let fg = if selected { c.on_accent } else { c.ink };
            let sub_fg = if selected { c.on_accent } else { c.ink_sub };

            draw_centered_text(
                &mut frame,
                action.icon().to_string(),
                icon_pt,
                24.0 * scale,
                MS_FONT,
                fg,
            );
            draw_centered_text(
                &mut frame,
                action.label().to_string(),
                txt_pt,
                10.8 * scale,
                BOLD_FONT,
                sub_fg,
            );

            let chip_sz = Size::new(18.0 * scale, 15.0 * scale);
            let chip_rect = Path::rounded_rectangle(
                Point::new(digit_pt.x - chip_sz.width * 0.5, digit_pt.y - chip_sz.height * 0.5),
                chip_sz,
                5.0.into(),
            );
            frame.fill(&chip_rect, if selected { c.line } else { c.chip_fill });
            frame.stroke(
                &chip_rect,
                Stroke::default()
                    .with_color(if selected { c.ring_white } else { c.surface_divider })
                    .with_width(1.1),
            );
            draw_centered_text(
                &mut frame,
                action.key_digit().to_string(),
                digit_pt,
                9.0 * scale,
                BOLD_FONT,
                if selected { c.ring_white } else { c.ink_sub },
            );
        }

        // Center double-ring enamel hub medallion.
        let hub_r = HUB_RADIUS * scale;
        frame.fill(
            &Path::circle(Point::new(center.x + 2.0, center.y + 4.0), hub_r),
            c.line_shadow,
        );
        frame.fill(&Path::circle(center, hub_r), c.surface);
        frame.stroke(
            &Path::circle(center, hub_r),
            Stroke::default().with_color(c.line).with_width(2.8),
        );
        frame.stroke(
            &Path::circle(center, hub_r - 3.2),
            Stroke::default().with_color(c.ring_white).with_width(1.8),
        );

        let accent_dot = self
            .selected
            .map(|i| slice_accents[i])
            .unwrap_or(c.accent_mint);
        frame.fill(
            &diamond_path(Point::new(center.x, center.y - 24.0 * scale), 6.0 * scale),
            accent_dot,
        );

        let (hub_title, hub_sub) = match self.selected.and_then(|i| WheelAction::ALL.get(i)) {
            Some(act) => (act.label(), act.subtitle()),
            None => ("QUICK WHEEL", "Pick an action"),
        };
        draw_centered_text(
            &mut frame,
            hub_title.to_string(),
            Point::new(center.x, center.y - 2.0 * scale),
            15.5 * scale,
            BOLD_FONT,
            c.ink,
        );
        draw_centered_text(
            &mut frame,
            hub_sub.to_string(),
            Point::new(center.x, center.y + 18.0 * scale),
            9.5 * scale,
            MED_FONT,
            c.ink_sub,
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
