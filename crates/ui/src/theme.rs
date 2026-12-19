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
    Color::from_rgb8(0x1a, 0x21, 0x20)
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

pub fn chip_btn<'a, M: Clone + 'a>(
    label: &str,
    active: bool,
    pri: Color,
    on_pri: Color,
    surf: Color,
    fg: Color,
    msg: M,
) -> Element<'a, M> {
    let txt = text(label.to_string())
        .size(12)
        .color(if active { on_pri } else { fg });
    button(txt)
        .padding([6, 11])
        .style(move |_, _| button::Style {
            background: Some(Background::Color(if active { pri } else { surf })),
            text_color: if active { on_pri } else { fg },
            border: Border {
                color: pri,
                width: if active { 1.5 } else { 1.0 },
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .on_press(msg)
        .into()
}

pub struct Bezel25D<'a> {
    pub tilt: f32,
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub accent: Color,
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
            let side_w = if self.tilt.abs() < 0.01 {
                0.0
            } else {
                (self.tilt.abs() * 14.0).max(4.0)
            };
            let left_ext = if self.tilt > 0.0 { side_w } else { 0.0 };
            let right_ext = if self.tilt < 0.0 { side_w } else { 0.0 };

            let body = Path::rounded_rectangle(
                Point::new(4.0, 4.0),
                Size::new(bounds.width - 8.0, bounds.height - 8.0),
                28.0.into(),
            );
            frame.fill(&body, self.bg);
            frame.stroke(&body, Stroke::default().with_color(self.border).with_width(2.5));

            let inner_x = 12.0 + left_ext;
            let inner_w = (bounds.width - 24.0 - left_ext - right_ext).max(100.0);
            let screen = Path::rounded_rectangle(
                Point::new(inner_x, 12.0),
                Size::new(inner_w, bounds.height - 24.0),
                22.0.into(),
            );
            frame.fill(&screen, self.surface);
            frame.stroke(&screen, Stroke::default().with_color(self.accent).with_width(1.2));

            let notch = Path::rounded_rectangle(
                Point::new(inner_x + inner_w / 2.0 - 42.0, 17.0),
                Size::new(84.0, 6.0),
                3.0.into(),
            );
            frame.fill(&notch, self.border);
        });
        vec![geom]
    }
}
