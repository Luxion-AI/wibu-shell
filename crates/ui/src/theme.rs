use iced::mouse;
use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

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
