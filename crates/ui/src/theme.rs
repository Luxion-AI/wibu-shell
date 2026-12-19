use iced::mouse;
use iced::widget::canvas::{self, Path, Stroke};
use iced::widget::{button, text};
use iced::{Background, Border, Color, Element, Point, Rectangle, Size};

pub fn hex_color(hex: &str) -> Color {
    let s = hex.trim_start_matches('#');
    if s.len() >= 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        )
    {
        return Color::from_rgb8(r, g, b);
    }
    Color::from_rgb8(0x00, 0x50, 0x4f)
}

pub fn hex_rgb(hex: &str) -> (u8, u8, u8) {
    let s = hex.trim_start_matches('#');
    if s.len() >= 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        )
    {
        return (r, g, b);
    }
    (128, 213, 211)
}

#[derive(Debug, Clone, Copy)]
pub struct PillColors {
    pub active_bg: Color,
    pub idle_bg: Color,
    pub hover_bg: Color,
    pub ink: Color,
    pub border: Color,
}

/// Full-rounded sticker pill button matching SekaiPop/Wibu Pill geometry.
pub fn pill_btn<'a, M: Clone + 'a>(
    label: &str,
    active: bool,
    c: PillColors,
    msg: M,
) -> Element<'a, M> {
    let txt = text(label.to_string()).size(13).color(c.ink);
    button(txt)
        .padding([7, 14])
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if active {
                c.active_bg
            } else if hovered {
                c.hover_bg
            } else {
                c.idle_bg
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: c.ink,
                border: Border {
                    color: c.border,
                    width: if active { 2.5 } else { 2.0 },
                    radius: 999.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(msg)
        .into()
}

/// Rounded sticker card with hard offset drop shadow, crisp border, and inner white ring.
pub struct StickerCard<'a> {
    pub radius: f32,
    pub fill: Color,
    pub ring_col: Color,
    pub border_col: Color,
    pub shadow_col: Color,
    pub border_w: f32,
    pub ring_w: f32,
    pub shadow_dx: f32,
    pub shadow_dy: f32,
    pub cache: &'a canvas::Cache,
}

impl<'a, M> canvas::Program<M> for StickerCard<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let geom = self.cache.draw(renderer, bounds.size(), |frame| {
            let pad_l = 4.0;
            let pad_t = 4.0;
            let w = (bounds.width - pad_l * 2.0 - self.shadow_dx.abs()).max(20.0);
            let h = (bounds.height - pad_t * 2.0 - self.shadow_dy.abs()).max(20.0);

            // Hard offset sticker shadow
            let shadow = Path::rounded_rectangle(
                Point::new(pad_l + self.shadow_dx, pad_t + self.shadow_dy),
                Size::new(w, h),
                self.radius.into(),
            );
            frame.fill(&shadow, self.shadow_col);

            // Outer bold border + ring gap
            let outer = Path::rounded_rectangle(Point::new(pad_l, pad_t), Size::new(w, h), self.radius.into());
            frame.fill(&outer, self.ring_col);
            frame.stroke(
                &outer,
                Stroke::default()
                    .with_color(self.border_col)
                    .with_width(self.border_w),
            );

            // Inner card fill inside ring gap
            let inset = self.border_w * 0.5 + self.ring_w;
            let inner_r = (self.radius - inset).max(6.0);
            let inner = Path::rounded_rectangle(
                Point::new(pad_l + inset, pad_t + inset),
                Size::new((w - inset * 2.0).max(10.0), (h - inset * 2.0).max(10.0)),
                inner_r.into(),
            );
            frame.fill(&inner, self.fill);
        });
        vec![geom]
    }
}

/// 2.5D ROG-inspired bezel card with crisp rounded corners and hard offset shadow.
pub struct Bezel25D<'a> {
    pub tilt: f32,
    pub body_col: Color,
    pub screen_col: Color,
    pub border_col: Color,
    pub shadow_col: Color,
    pub accent_col: Color,
    pub cache: &'a canvas::Cache,
}

impl<'a, M> canvas::Program<M> for Bezel25D<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let geom = self.cache.draw(renderer, bounds.size(), |frame| {
            let pad = 6.0;
            let sdx = 4.0;
            let sdy = 6.0;
            let w = (bounds.width - pad * 2.0 - sdx).max(120.0);
            let h = (bounds.height - pad * 2.0 - sdy).max(160.0);

            let side_w = if self.tilt.abs() < 0.01 {
                0.0
            } else {
                (self.tilt.abs() * 14.0).max(5.0)
            };
            let left_ext = if self.tilt > 0.0 { side_w } else { 0.0 };
            let right_ext = if self.tilt < 0.0 { side_w } else { 0.0 };

            // 1. Offset drop shadow
            let shadow = Path::rounded_rectangle(
                Point::new(pad + sdx, pad + sdy),
                Size::new(w, h),
                32.0.into(),
            );
            frame.fill(&shadow, self.shadow_col);

            // 2. Outer phone chassis (deep Matugen teal/primary)
            let body = Path::rounded_rectangle(Point::new(pad, pad), Size::new(w, h), 32.0.into());
            frame.fill(&body, self.body_col);
            frame.stroke(
                &body,
                Stroke::default().with_color(self.border_col).with_width(3.0),
            );

            // 3. Bright crisp screen card shifted slightly for 2.5D bezel depth
            let inner_x = pad + 8.0 + left_ext;
            let inner_w = (w - 16.0 - left_ext - right_ext).max(100.0);
            let screen = Path::rounded_rectangle(
                Point::new(inner_x, pad + 8.0),
                Size::new(inner_w, h - 16.0),
                24.0.into(),
            );
            frame.fill(&screen, self.screen_col);
            frame.stroke(
                &screen,
                Stroke::default().with_color(self.border_col).with_width(2.0),
            );

            // 4. ROG speaker / camera pill notch
            let notch = Path::rounded_rectangle(
                Point::new(inner_x + inner_w / 2.0 - 44.0, pad + 15.0),
                Size::new(88.0, 6.0),
                3.0.into(),
            );
            frame.fill(&notch, self.accent_col);
            frame.stroke(
                &notch,
                Stroke::default().with_color(self.border_col).with_width(1.2),
            );
        });
        vec![geom]
    }
}
