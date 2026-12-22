//! Shared SekaiPop-inspired visual design system primitives for Wibu-Shell:
//! - `SekaiPalette`: dark wallpaper-tinted enamel + crisp white inner ring tokens
//! - `sekai_card`: dark enamel popup frame (outer dark outline -> white inner ring -> dark enamel + hard shadow)
//! - `sekai_plate`: signature hero gradient banner with hexagonal halftone `DotField` + 2 slanted glossy light bands
//! - `sticker_text`: chunky Project SEKAI sticker typography (hard shadow + dark outline + crisp white ring + dark ink)
//! - `sekai_pill_btn` / `sekai_chip_pill`: double-outlined tactile pills with white inner ring
//! - `sekai_glossy_tile`: dark translucent glass tile with top specular hairline
//! - `sekai_segment_switch`: recessed capsule switch with pastel active thumb
//! - `sekai_slanted_gauge`: 10 slanted parallelogram life/volume segments
//! - `sekai_diamond_slider`, `sekai_tilted_stamp`, `sekai_slanted_plate_strip`, `sekai_compass`, `sekai_uv_dots`

#![allow(dead_code)]

use crate::theme::hex_color;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::widget::{Space, button, container, row, stack, text};
use iced::{
    Alignment, Background, Border, Color, Element, Gradient, Length, Point, Radians, Rectangle,
    Shadow, Size, Vector,
};
use wibu_proto::ThemePalette;

pub const BOLD_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Google Sans Flex"),
    weight: iced::font::Weight::ExtraBold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const MED_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Google Sans Flex"),
    weight: iced::font::Weight::Bold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

pub const MS_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Material Symbols Rounded"),
    weight: iced::font::Weight::Normal,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

/// Adaptive SekaiPop dark-enamel palette derived 100% from `ThemePalette` (matugen wallpaper).
#[derive(Debug, Clone, Copy)]
pub struct SekaiPalette {
    /// Rich dark enamel card body (`lighter(deep, 1.18)` feel).
    pub surface: Color,
    /// Recessed dark slot / switch track / bar fill.
    pub surface_hover: Color,
    /// Glossy metric tile translucent body.
    pub surface_tile: Color,
    /// Subtle inner glass highlight / divider hairline.
    pub surface_divider: Color,
    /// Dark outer outline (`colBorder`).
    pub line: Color,
    /// Hard offset drop shadow (`darker(colBorder, 1.3)`).
    pub line_shadow: Color,
    /// Crisp white inner ring (`ringWhite`).
    pub ring_white: Color,
    /// Dark enamel chip fill (`chipFill`).
    pub chip_fill: Color,
    /// Primary plate top stop (`accentMint` / `light_accent`).
    pub accent_mint: Color,
    /// Primary plate bottom stop (`accentCyan` / `primary`).
    pub accent_cyan: Color,
    /// Cool secondary pastel (`tertiary` / periwinkle).
    pub accent_alt: Color,
    /// Secondary muted pastel.
    pub secondary: Color,
    /// Primary text ink on dark enamel.
    pub ink: Color,
    /// Secondary muted text ink on dark enamel.
    pub ink_sub: Color,
    /// Deep dark ink inside `StickerText` white ring (`numberFill`).
    pub number_fill: Color,
    /// Text ink on bright accent surfaces.
    pub on_accent: Color,
    /// Semantic & decorative rhythm accents (harmonized).
    pub pink: Color,
    pub yellow: Color,
    pub green: Color,
    pub coral: Color,
    pub lavender: Color,
    pub peach_top: Color,
    pub peach_bot: Color,
}

impl SekaiPalette {
    pub fn from_theme(p: &ThemePalette) -> Self {
        let deep = hex_color(&p.deep);
        let col_border = hex_color(&p.sticker_border);
        let primary = hex_color(&p.primary);
        let primary_cont = hex_color(&p.primary_cont);
        let light_accent = hex_color(&p.light_accent);
        let tertiary = hex_color(&p.tertiary);
        let secondary = hex_color(&p.secondary);
        let fg = hex_color(&p.fg);
        let white = hex_color(&p.light_surface);
        let is_mono = p.theme_preset.eq_ignore_ascii_case("mono");
        let mode = p.theme_mode.as_str();

        let (pink, yellow, green, coral, lavender, peach_top, peach_bot) = if is_mono {
            (
                Color::from_rgb8(218, 218, 218),
                Color::from_rgb8(232, 232, 232),
                Color::from_rgb8(192, 192, 192),
                Color::from_rgb8(178, 178, 178),
                Color::from_rgb8(204, 204, 204),
                Color::from_rgb8(216, 216, 216),
                Color::from_rgb8(184, 184, 184),
            )
        } else {
            (
                Color::from_rgb8(255, 146, 192),
                Color::from_rgb8(255, 224, 102),
                hex_color(&p.green),
                Color::from_rgb8(244, 108, 138),
                Color::from_rgb8(184, 160, 232),
                Color::from_rgb8(226, 168, 134),
                Color::from_rgb8(206, 142, 112),
            )
        };

        if mode == "light" {
            let surface = mix_col(white, light_accent, 0.05);
            let surface_hover = mix_col(white, col_border, 0.09);
            let surface_tile = mix_col(white, light_accent, 0.14);
            let surface_divider = mix_col(white, col_border, 0.24);
            let line = mix_col(white, col_border, 0.72);
            let line_shadow = Color { a: 0.34, ..col_border };
            let number_fill = mix_col(deep, col_border, 0.30);
            return Self {
                surface,
                surface_hover,
                surface_tile,
                surface_divider,
                line,
                line_shadow,
                ring_white: white,
                chip_fill: mix_col(deep, col_border, 0.45),
                accent_mint: light_accent,
                accent_cyan: primary,
                accent_alt: tertiary,
                secondary,
                ink: col_border,
                ink_sub: Color { a: 0.70, ..col_border },
                number_fill,
                on_accent: mix_col(deep, col_border, 0.35),
                pink,
                yellow,
                green,
                coral,
                lavender,
                peach_top,
                peach_bot,
            };
        }

        if mode == "darker" {
            let surface = mix_col(deep, Color::BLACK, 0.40);
            let surface_hover = mix_col(surface, primary_cont, 0.30);
            let surface_tile = mix_col(surface, primary_cont, 0.22);
            let surface_divider = mix_col(surface, light_accent, 0.24);
            let line = mix_col(col_border, Color::BLACK, 0.32);
            let line_shadow = mix_col(deep, Color::BLACK, 0.72);
            let ring_white = mix_col(surface, white, 0.48);
            let number_fill = mix_col(deep, Color::BLACK, 0.55);
            return Self {
                surface,
                surface_hover,
                surface_tile,
                surface_divider,
                line,
                line_shadow,
                ring_white,
                chip_fill: mix_col(deep, Color::BLACK, 0.50),
                accent_mint: light_accent,
                accent_cyan: primary,
                accent_alt: tertiary,
                secondary,
                ink: fg,
                ink_sub: Color { a: 0.66, ..fg },
                number_fill,
                on_accent: mix_col(deep, col_border, 0.30),
                pink,
                yellow,
                green,
                coral,
                lavender,
                peach_top,
                peach_bot,
            };
        }

        let surface = mix_col(deep, primary_cont, 0.20);
        let surface_hover = mix_col(surface, primary_cont, 0.42);
        let surface_tile = mix_col(surface, primary_cont, 0.30);
        let surface_divider = mix_col(surface, light_accent, 0.28);
        let line_shadow = mix_col(deep, Color::BLACK, 0.48);
        let ring_white = mix_col(white, col_border, 0.04);
        let number_fill = mix_col(deep, Color::BLACK, 0.36);

        Self {
            surface,
            surface_hover,
            surface_tile,
            surface_divider,
            line: col_border,
            line_shadow,
            ring_white,
            chip_fill: mix_col(deep, col_border, 0.48),
            accent_mint: light_accent,
            accent_cyan: primary,
            accent_alt: tertiary,
            secondary,
            ink: fg,
            ink_sub: Color { a: 0.68, ..fg },
            number_fill,
            on_accent: mix_col(deep, col_border, 0.35),
            pink,
            yellow,
            green,
            coral,
            lavender,
            peach_top,
            peach_bot,
        }
    }
}

pub fn mix_col(a: Color, b: Color, t: f32) -> Color {
    let k = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r + (b.r - a.r) * k,
        a.g + (b.g - a.g) * k,
        a.b + (b.b - a.b) * k,
        a.a + (b.a - a.a) * k,
    )
}

pub fn v_grad(top: Color, bot: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        iced::gradient::Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, top)
            .add_stop(1.0, bot),
    ))
}

pub fn h_grad(left: Color, right: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        iced::gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2))
            .add_stop(0.0, left)
            .add_stop(1.0, right),
    ))
}

pub fn ms_icon<'a, M: 'a>(cp: &'static str, size: f32, color: Color) -> Element<'a, M> {
    container(
        text(cp)
            .font(MS_FONT)
            .size(size)
            .color(color)
            .line_height(1.0)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .center_x(Length::Shrink)
    .center_y(Length::Shrink)
    .into()
}

/// Signature SekaiPop dark-enamel popup outer card:
/// Outer dark outline -> crisp 2.2px white inner ring -> deep dark enamel fill + hard shadow.
pub fn sekai_card<'a, M: 'a>(
    content: Element<'a, M>,
    width: f32,
    pad: u16,
    c: SekaiPalette,
) -> Element<'a, M> {
    let inner = container(content)
        .width(Length::Fill)
        .padding(pad)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface)),
            border: Border {
                color: c.ring_white,
                width: 2.2,
                radius: 20.0.into(),
            },
            ..Default::default()
        });

    container(inner)
        .width(width)
        .padding(2.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.line)),
            border: Border {
                color: c.line,
                width: 1.8,
                radius: 22.0.into(),
            },
            shadow: Shadow {
                color: c.line_shadow,
                offset: Vector::new(0.0, 5.0),
                blur_radius: 0.0,
            },
            ..Default::default()
        })
        .into()
}

/// Signature `SekaiPlate` hero header banner:
/// Vertical gradient + hexagonal halftone `DotField` fading from top-right + two slanted stage-light bands
/// + crisp white inner ring + dark outer outline + hard bottom drop shadow.
pub fn sekai_plate<'a, M: 'a>(
    content: Element<'a, M>,
    height: f32,
    color_top: Color,
    color_bot: Color,
    corner_r: f32,
    c: SekaiPalette,
) -> Element<'a, M> {
    let bg_canvas: Element<'a, M> = Canvas::new(SekaiPlateCanvas {
        color_top,
        color_bot,
        corner_r,
        dot_color: Color {
            a: 0.16,
            ..c.line
        },
        band_color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
        line: c.line,
        ring_white: c.ring_white,
        shadow: c.line_shadow,
    })
    .width(Length::Fill)
    .height(height)
    .into();

    let fg = container(content)
        .width(Length::Fill)
        .height(height)
        .padding(iced::Padding {
            top: 4.0,
            right: 4.0,
            bottom: 8.0,
            left: 4.0,
        });

    stack![bg_canvas, fg]
        .width(Length::Fill)
        .height(height)
        .into()
}

struct SekaiPlateCanvas {
    color_top: Color,
    color_bot: Color,
    corner_r: f32,
    dot_color: Color,
    band_color: Color,
    line: Color,
    ring_white: Color,
    shadow: Color,
}

impl<M> canvas::Program<M> for SekaiPlateCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = (bounds.height - 4.0).max(12.0);
        let r = self.corner_r.min(h * 0.45);

        // 1. Hard bottom drop shadow
        frame.fill(
            &Path::rounded_rectangle(Point::new(0.0, 4.0), Size::new(w, h), r.into()),
            self.shadow,
        );

        // 2. Dark outer rim
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into()),
            self.line,
        );

        // 3. Crisp white inner ring
        let inset1 = 2.0;
        let r1 = (r - inset1).max(2.0);
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(inset1, inset1),
                Size::new((w - inset1 * 2.0).max(1.0), (h - inset1 * 2.0).max(1.0)),
                r1.into(),
            ),
            self.ring_white,
        );

        // 4. Inner gradient plate face
        let inset2 = 4.2;
        let fw = (w - inset2 * 2.0).max(1.0);
        let fh = (h - inset2 * 2.0).max(1.0);
        let r2 = (r - inset2).max(2.0);
        let face_grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::new(0.0, inset2), Point::new(0.0, inset2 + fh))
                .add_stop(0.0, self.color_top)
                .add_stop(1.0, self.color_bot),
        );
        frame.fill(
            &Path::rounded_rectangle(Point::new(inset2, inset2), Size::new(fw, fh), r2.into()),
            face_grad,
        );

        // 5. Hexagonal halftone DotField fading from top-right ("tr")
        draw_halftone_dots(
            &mut frame,
            Rectangle::new(Point::new(inset2 + 2.0, inset2 + 2.0), Size::new(fw - 4.0, fh - 4.0)),
            13.5,
            3.1,
            0.95,
            self.dot_color,
        );

        // 6. Two slanted stage-light glossy bands clipped softly within plate height
        let skew_dx = fh * 0.22;
        let bx1 = inset2 + fw * 0.56;
        draw_clipped_slant(&mut frame, bx1, inset2, 42.0, fh, skew_dx, inset2 + fw - 4.0, self.band_color);
        draw_clipped_slant(
            &mut frame,
            bx1 + 52.0,
            inset2,
            18.0,
            fh,
            skew_dx,
            inset2 + fw - 4.0,
            self.band_color,
        );

        vec![frame.into_geometry()]
    }
}

fn draw_halftone_dots(
    frame: &mut Frame,
    rect: Rectangle,
    spacing: f32,
    max_r: f32,
    reach: f32,
    color: Color,
) {
    if rect.width < 8.0 || rect.height < 8.0 {
        return;
    }
    let cx = rect.x + rect.width;
    let cy = rect.y;
    let diag = (rect.width * rect.width + rect.height * rect.height).sqrt() * reach;
    let mut row_i = 0usize;
    let mut y = rect.y + spacing * 0.5;
    while y < rect.y + rect.height - 2.0 {
        let off = if row_i % 2 == 1 { spacing * 0.5 } else { 0.0 };
        row_i += 1;
        let mut x = rect.x + spacing * 0.5 + off;
        while x < rect.x + rect.width - 2.0 {
            let dx = x - cx;
            let dy = y - cy;
            let t = 1.0 - (dx * dx + dy * dy).sqrt() / diag;
            if t > 0.08 {
                let rad = max_r * t;
                if rad >= 0.65 {
                    frame.fill(&Path::circle(Point::new(x, y), rad), color);
                }
            }
            x += spacing;
        }
        y += spacing * 0.866;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_clipped_slant(
    frame: &mut Frame,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    skew_dx: f32,
    max_x: f32,
    color: Color,
) {
    let x_tl = (x + skew_dx).min(max_x);
    let x_tr = (x + w + skew_dx).min(max_x);
    let x_br = (x + w).min(max_x);
    let x_bl = x.min(max_x);
    if x_tr <= x_tl + 1.0 || x_br <= x_bl + 1.0 {
        return;
    }
    let band = Path::new(|b| {
        b.move_to(Point::new(x_tl, y));
        b.line_to(Point::new(x_tr, y));
        b.line_to(Point::new(x_br, y + h));
        b.line_to(Point::new(x_bl, y + h));
        b.close();
    });
    frame.fill(&band, color);
}

/// Chunky Project SEKAI `StickerText`:
/// Hard shadow + thick dark outer outline + crisp white inner ring + bold dark ink fill!
#[allow(clippy::too_many_arguments)]
pub fn sticker_text<'a, M: 'a>(
    value: impl Into<String>,
    size: f32,
    width: f32,
    height: f32,
    fill: Color,
    ring: Color,
    outline: Color,
    align_x: iced::alignment::Horizontal,
) -> Element<'a, M> {
    Canvas::new(StickerTextCanvas {
        value: value.into(),
        size,
        fill,
        ring,
        outline,
        align_x,
    })
    .width(width)
    .height(height)
    .into()
}

struct StickerTextCanvas {
    value: String,
    size: f32,
    fill: Color,
    ring: Color,
    outline: Color,
    align_x: iced::alignment::Horizontal,
}

impl<M> canvas::Program<M> for StickerTextCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let ring_r = (self.size * 0.055).clamp(1.8, 3.0);
        let outline_r = ring_r + (self.size * 0.075).clamp(2.2, 4.4);
        let sh_dx = (self.size * 0.045).clamp(1.5, 3.0);
        let sh_dy = (self.size * 0.070).clamp(2.5, 4.5);

        let base_x = match self.align_x {
            iced::alignment::Horizontal::Left => outline_r + 2.0,
            iced::alignment::Horizontal::Center => bounds.width * 0.5,
            iced::alignment::Horizontal::Right => bounds.width - outline_r - sh_dx - 2.0,
        };
        let base_y = bounds.height * 0.5 - sh_dy * 0.25;

        let stamp = |frame: &mut Frame, cx: f32, cy: f32, rad: f32, steps: usize, col: Color| {
            for i in 0..steps {
                let a = (i as f32) * std::f32::consts::TAU / (steps as f32);
                frame.fill_text(canvas::Text {
                    content: self.value.clone(),
                    position: Point::new(cx + a.cos() * rad, cy + a.sin() * rad),
                    color: col,
                    size: self.size.into(),
                    font: BOLD_FONT,
                    align_x: self.align_x.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }
        };

        // 1. Hard drop shadow
        stamp(&mut frame, base_x + sh_dx, base_y + sh_dy, outline_r, 8, self.outline);
        // 2. Outer dark stroke
        stamp(&mut frame, base_x, base_y, outline_r, 12, self.outline);
        // 3. Crisp white inner ring
        stamp(&mut frame, base_x, base_y, ring_r, 10, self.ring);
        // 4. Center fill
        frame.fill_text(canvas::Text {
            content: self.value.clone(),
            position: Point::new(base_x, base_y),
            color: self.fill,
            size: self.size.into(),
            font: BOLD_FONT,
            align_x: self.align_x.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        vec![frame.into_geometry()]
    }
}

/// Tactile double-outlined SekaiPop Pill button:
/// Dark outer outline -> crisp white ring -> dark enamel OR bright accent fill + hard shadow.
pub fn sekai_pill_btn<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    bg: Background,
    radius: f32,
    pad: [u16; 2],
    c: SekaiPalette,
    msg: M,
) -> Element<'a, M> {
    let inner = container(content)
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(pad)
        .style(move |_| container::Style {
            background: Some(bg),
            border: Border {
                color: c.ring_white,
                width: 2.0,
                radius: (radius - 2.0).max(4.0).into(),
            },
            ..Default::default()
        });

    button(inner)
        .padding(2.0)
        .on_press(msg)
        .style(move |_, status| {
            let pressed = matches!(status, button::Status::Pressed);
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(Background::Color(if hovered {
                    mix_col(c.line, c.accent_mint, 0.25)
                } else {
                    c.line
                })),
                border: Border {
                    color: c.line,
                    width: 1.6,
                    radius: radius.into(),
                },
                shadow: Shadow {
                    color: c.line_shadow,
                    offset: Vector::new(0.0, if pressed { 1.0 } else { 3.5 }),
                    blur_radius: 0.0,
                },
                text_color: c.ink,
                ..Default::default()
            }
        })
        .into()
}

/// Non-interactive double-outlined SekaiPop badge/chip pill (`PAUSED`, `0:28`, `2026`, `@user`).
pub fn sekai_chip_pill<'a, M: 'a>(
    content: Element<'a, M>,
    bg: Background,
    radius: f32,
    pad: [u16; 2],
    c: SekaiPalette,
) -> Element<'a, M> {
    let inner = container(content)
        .padding(pad)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(bg),
            border: Border {
                color: c.ring_white,
                width: 1.8,
                radius: (radius - 2.0).max(4.0).into(),
            },
            ..Default::default()
        });

    container(inner)
        .padding(1.8)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.line)),
            border: Border {
                color: c.line,
                width: 1.2,
                radius: radius.into(),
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

/// Crisp bevelled tactile keyboard shortcut keycap (`Enter`, `Ctrl+P`, `Esc`, `Mod+V`):
/// bevelled light-on-dark surface + dark outline + hard bottom shadow + subtle top inner shine.
pub fn sekai_keycap<'a, M: 'a>(label: impl Into<String>, c: SekaiPalette) -> Element<'a, M> {
    let surface = mix_col(c.chip_fill, c.ring_white, 0.10);
    let inner_rim = Color {
        a: 0.24,
        ..c.ring_white
    };
    container(text(label.into()).font(BOLD_FONT).size(9.5).color(c.ink))
        .padding([2, 6])
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(iced::Gradient::Linear(
                iced::gradient::Linear::new(Radians(std::f32::consts::PI))
                    .add_stop(0.0, mix_col(surface, inner_rim, 0.25))
                    .add_stop(0.35, surface)
                    .add_stop(1.0, c.chip_fill),
            ))),
            border: Border {
                color: c.line,
                width: 1.4,
                radius: 6.0.into(),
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

/// Sleek Canvas hairline progress bar: quiet rounded track + Envelope-Bloom-boosted
/// fill segment + crisp bright cap dot at the leading edge.
pub fn sekai_progress_hairline<'a, M: 'a>(
    progress: f32,
    env: f32,
    track_col: Color,
    fill_col: Color,
    height: f32,
) -> Element<'a, M> {
    Canvas::new(ProgressHairlineCanvas {
        progress: progress.clamp(0.0, 1.0),
        alpha: 0.70 + 0.30 * env.clamp(0.0, 1.0),
        track_col,
        fill_col,
    })
    .width(Length::Fill)
    .height(height)
    .into()
}

struct ProgressHairlineCanvas {
    progress: f32,
    alpha: f32,
    track_col: Color,
    fill_col: Color,
}

impl<M> canvas::Program<M> for ProgressHairlineCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(2.0);
        let h = bounds.height.max(1.0);
        let r = h * 0.5;

        // Quiet rounded track
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into()),
            self.track_col,
        );

        // Envelope-Bloom-boosted fill segment
        let fw = (w * self.progress).max(h);
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(fw, h), r.into()),
            Color {
                a: self.alpha,
                ..self.fill_col
            },
        );

        // Crisp tiny bright cap dot at the leading edge
        if self.progress > 0.02 && self.progress < 0.99 {
            let edge = h * 0.5 + (w - h) * self.progress;
            let cap_r = (h * 0.34).clamp(1.6, 2.6);
            frame.fill(&Path::circle(Point::new(edge, h * 0.5), cap_r), Color::WHITE);
        }

        vec![frame.into_geometry()]
    }
}

/// Argument bundle for [`sekai_ws_token`]: workspace coin numeral, state flags and palette.
pub struct WsTokenArgs {
    pub label: String,
    pub active: bool,
    pub occupied: bool,
    pub urgent: bool,
    pub other_display: bool,
    pub window_count: usize,
    pub fill: Color,
    pub size: f32,
    pub c: SekaiPalette,
}

/// Rec. 709 perceptual luminance for contrast-aware numeral tinting.
fn color_luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// True when white text keeps sharp contrast against `fill` (bright-fill token).
pub fn bright_fill_needs_dark_numeral(c: Color) -> bool {
    color_luminance(c) > 0.62
}

/// Crisp Canvas double-ring tactile arcade workspace coin
/// (hard offset drop shadow -> dark sticker outline -> white middle ring ->
/// glossy inner face + specular arc + bold numeral + occupancy pips).
pub fn sekai_ws_token<'a, M: 'a>(args: WsTokenArgs) -> Element<'a, M> {
    let sz = args.size;
    Canvas::new(WsTokenCanvas(args)).width(sz).height(sz).into()
}

struct WsTokenCanvas(WsTokenArgs);

impl<M> canvas::Program<M> for WsTokenCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let args = &self.0;
        let c = args.c;
        let size = args.size.max(24.0);
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5 - 1.0;
        let r = size * 0.42;

        // 1. Hard offset drop shadow below the coin
        let shadow_dy = if args.active || args.urgent { 2.6 } else { 2.0 };
        frame.fill(
            &Path::circle(Point::new(cx, cy + shadow_dy), r),
            c.line_shadow,
        );

        // 2. Crisp solid dark sticker circle
        frame.fill(&Path::circle(Point::new(cx, cy), r), c.line);

        // 3. Crisp white middle ring (tinted softly when active on another display)
        let ring_r = r - 2.3;
        let ring_w = if args.active || args.urgent {
            2.6
        } else if args.occupied {
            2.1
        } else {
            1.6
        };
        let ring_col = if args.other_display && !args.active {
            Color { a: 0.72, ..c.ring_white }
        } else {
            c.ring_white
        };
        frame.stroke(
            &Path::circle(Point::new(cx, cy), ring_r),
            Stroke::default().with_color(ring_col).with_width(ring_w),
        );

        // 4. Inner circular face with subtle top-to-bottom glossy tint
        let face_r = (ring_r - ring_w * 0.5).max(2.0);
        let face_top = mix_col(args.fill, c.ring_white, 0.30);
        let face_grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(
                Point::new(cx, cy - face_r),
                Point::new(cx, cy + face_r),
            )
            .add_stop(0.0, face_top)
            .add_stop(1.0, args.fill),
        );
        frame.fill(&Path::circle(Point::new(cx, cy), face_r), face_grad);

        // 5. Curved specular arc along the upper third of the face (smooth polyline sweep)
        let arc_r = face_r * 0.66;
        let arc_cy = cy + face_r * 0.22;
        let arc_from = std::f32::consts::PI * 1.15;
        let arc_to = std::f32::consts::PI * 1.85;
        let arc_path = Path::new(|b| {
            let steps = 12;
            for i in 0..=steps {
                let a = arc_from + (arc_to - arc_from) * (i as f32 / steps as f32);
                let p = Point::new(cx + arc_r * a.cos(), arc_cy + arc_r * a.sin());
                if i == 0 {
                    b.move_to(p);
                } else {
                    b.line_to(p);
                }
            }
        });
        frame.stroke(
            &arc_path,
            Stroke::default().with_color(Color { a: 0.35, ..c.ring_white }).with_width(1.6),
        );

        // 6. Centered bold numeral with luminance-aware contrast tint
        let numeral_col = if !bright_fill_needs_dark_numeral(args.fill) {
            c.ring_white
        } else {
            c.number_fill
        };
        frame.fill_text(canvas::Text {
            content: args.label.clone(),
            position: Point::new(cx, cy - (face_r * 0.06)),
            color: numeral_col,
            size: (size * 0.43).into(),
            font: BOLD_FONT,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        // 7. Mini window-occupancy pips at the bottom edge (dots) or tiny accent bar (active)
        let pip_col = if !bright_fill_needs_dark_numeral(args.fill) {
            Color { a: 0.92, ..c.ring_white }
        } else {
            Color { a: 0.78, ..c.number_fill }
        };
        if args.window_count > 0 && !args.active {
            let n = args.window_count.min(4);
            let pip_r = (size * 0.036).clamp(1.3, 2.0);
            let gap = pip_r * 2.0 + 1.8;
            let total = (n as f32 - 1.0) * gap;
            let pip_y = cy + face_r * 0.62;
            for i in 0..n {
                let px = cx - total * 0.5 + i as f32 * gap;
                frame.fill(&Path::circle(Point::new(px, pip_y), pip_r), pip_col);
            }
        } else if args.active && args.window_count > 1 {
            let bar_w = (face_r * 0.78).min(size * 0.34);
            let bar_h = 2.2;
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(cx - bar_w * 0.5, cy + face_r * 0.56),
                    Size::new(bar_w, bar_h),
                    (bar_h * 0.5).into(),
                ),
                pip_col,
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Dark translucent glossy metric tile (`HUMIDITY`, `WIND · S`, `UV INDEX`) with subtle top rim shine.
pub fn sekai_glossy_tile<'a, M: 'a>(
    content: Element<'a, M>,
    pad: [u16; 2],
    c: SekaiPalette,
) -> Element<'a, M> {
    let top_shine = container(
        container(Space::new().width(Length::Fill).height(1.5)).style(move |_| {
            container::Style {
                background: Some(Background::Color(Color {
                    a: 0.28,
                    ..c.accent_mint
                })),
                border: Border {
                    radius: 2.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }),
    )
    .padding([0, 14])
    .width(Length::Fill);

    container(
        iced::widget::column![top_shine, container(content).padding(pad)]
            .spacing(0)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(iced::Padding {
        top: 2.0,
        right: 2.0,
        bottom: 2.0,
        left: 2.0,
    })
    .style(move |_| container::Style {
        background: Some(v_grad(
            mix_col(c.surface_tile, c.accent_cyan, 0.14),
            c.surface_tile,
        )),
        border: Border {
            color: Color {
                a: 0.42,
                ..c.surface_divider
            },
            width: 1.2,
            radius: 14.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.25),
            offset: Vector::new(0.0, 3.0),
            blur_radius: 0.0,
        },
        ..Default::default()
    })
    .into()
}

/// Recessed dark segmented switch (`Weather | Air quality`, `Hourly | Days`, `Timer | Stopwatch | Pomodoro`).
pub fn sekai_segment_switch<'a, M: Clone + 'a>(
    items: Vec<(&'static str, bool, M)>,
    c: SekaiPalette,
) -> Element<'a, M> {
    let mut r = row![].spacing(3).align_y(Alignment::Center);
    for (label, active, msg) in items {
        let btn = button(
            container(
                text(label)
                    .size(12.0)
                    .font(BOLD_FONT)
                    .color(if active { c.on_accent } else { c.ink_sub }),
            )
            .width(Length::Fill)
            .center_x(Length::Fill)
            .padding([5, 10]),
        )
        .width(Length::Fill)
        .padding(0)
        .on_press(msg)
        .style(move |_, st| {
            let hov = matches!(st, button::Status::Hovered);
            button::Style {
                background: Some(if active {
                    v_grad(mix_col(c.accent_alt, c.ring_white, 0.22), c.accent_alt)
                } else if hov {
                    Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.07))
                } else {
                    Background::Color(Color::TRANSPARENT)
                }),
                border: Border {
                    radius: 10.0.into(),
                    ..Default::default()
                },
                text_color: if active { c.on_accent } else { c.ink_sub },
                ..Default::default()
            }
        });
        r = r.push(btn);
    }

    container(r)
        .padding(3)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface_hover)),
            border: Border {
                color: c.line,
                width: 1.6,
                radius: 13.0.into(),
            },
            ..Default::default()
        })
        .into()
}

/// 10 slanted parallelogram segments (`BatteryPopup` life gauge & `OSDIndicator` level gauge).
pub fn sekai_slanted_gauge<'a, M: 'a>(
    pct: f32,
    lit_top: Color,
    lit_bot: Color,
    unlit: Color,
    outline: Color,
    height: f32,
) -> Element<'a, M> {
    Canvas::new(SlantedGaugeCanvas {
        pct: pct.clamp(0.0, 100.0),
        lit_top,
        lit_bot,
        unlit,
        outline,
    })
    .width(Length::Fill)
    .height(height)
    .into()
}

struct SlantedGaugeCanvas {
    pct: f32,
    lit_top: Color,
    lit_bot: Color,
    unlit: Color,
    outline: Color,
}

impl<M> canvas::Program<M> for SlantedGaugeCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let count = 10usize;
        let gap = 5.0;
        let h = (bounds.height - 4.0).max(8.0);
        let skew = (h * 0.28).clamp(3.0, 7.0);
        let usable_w = (bounds.width - skew - 4.0).max(20.0);
        let seg_w = (usable_w - gap * (count as f32 - 1.0)) / count as f32;
        let y = 2.0;

        for i in 0..count {
            let x = 2.0 + (i as f32) * (seg_w + gap);
            let seg_path = slanted_poly(x, y, seg_w, h, skew);
            frame.fill(&seg_path, self.unlit);

            let fill_frac = ((self.pct - (i as f32) * 10.0) / 10.0).clamp(0.0, 1.0);
            if fill_frac > 0.01 {
                let fw = seg_w * fill_frac;
                let lit_path = slanted_poly(x, y, fw, h, skew);
                let grad = canvas::Gradient::Linear(
                    canvas::gradient::Linear::new(Point::new(x, y), Point::new(x, y + h))
                        .add_stop(0.0, self.lit_top)
                        .add_stop(1.0, self.lit_bot),
                );
                frame.fill(&lit_path, grad);
                frame.stroke(
                    &lit_path,
                    Stroke::default().with_color(self.outline).with_width(1.2),
                );
            } else {
                frame.stroke(
                    &seg_path,
                    Stroke::default()
                        .with_color(Color { a: 0.35, ..self.outline })
                        .with_width(1.0),
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

fn slanted_poly(x: f32, y: f32, w: f32, h: f32, skew: f32) -> Path {
    Path::new(|b| {
        b.move_to(Point::new(x + skew, y));
        b.line_to(Point::new(x + w + skew, y));
        b.line_to(Point::new(x + w, y + h));
        b.line_to(Point::new(x, y + h));
        b.close();
    })
}

/// Sleek dark progress track with glowing fill & 45° rotated diamond thumb (`MediaPopup`).
pub fn sekai_diamond_slider<'a, M: 'a>(
    frac: f32,
    accent: Color,
    track: Color,
    outline: Color,
) -> Element<'a, M> {
    Canvas::new(DiamondSliderCanvas {
        frac: frac.clamp(0.0, 1.0),
        accent,
        track,
        outline,
    })
    .width(Length::Fill)
    .height(22.0)
    .into()
}

struct DiamondSliderCanvas {
    frac: f32,
    accent: Color,
    track: Color,
    outline: Color,
}

impl<M> canvas::Program<M> for DiamondSliderCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let pad = 9.0;
        let track_h = 7.0;
        let ty = (bounds.height - track_h) * 0.5;
        let tw = (bounds.width - pad * 2.0).max(12.0);

        // Recessed track
        frame.fill(
            &Path::rounded_rectangle(Point::new(pad, ty), Size::new(tw, track_h), 3.5.into()),
            self.track,
        );

        // Filled portion
        let fill_w = (tw * self.frac).max(6.0);
        frame.fill(
            &Path::rounded_rectangle(Point::new(pad, ty), Size::new(fill_w, track_h), 3.5.into()),
            self.accent,
        );

        // 45° Diamond thumb
        let cx = pad + tw * self.frac;
        let cy = bounds.height * 0.5;
        let r = 7.2;
        let diamond = Path::new(|b| {
            b.move_to(Point::new(cx, cy - r));
            b.line_to(Point::new(cx + r, cy));
            b.line_to(Point::new(cx, cy + r));
            b.line_to(Point::new(cx - r, cy));
            b.close();
        });
        frame.fill(&diamond, self.accent);
        frame.stroke(
            &diamond,
            Stroke::default().with_color(self.outline).with_width(1.8),
        );

        vec![frame.into_geometry()]
    }
}

/// Small 45° rotated rhythm diamond (`◆`).
pub fn sekai_diamond<'a, M: 'a>(size: f32, fill: Color, stroke: Color) -> Element<'a, M> {
    Canvas::new(DiamondDotCanvas { fill, stroke })
        .width(size)
        .height(size)
        .into()
}

struct DiamondDotCanvas {
    fill: Color,
    stroke: Color,
}

impl<M> canvas::Program<M> for DiamondDotCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let r = (bounds.width.min(bounds.height) * 0.42).max(2.0);
        let p = Path::new(|b| {
            b.move_to(Point::new(cx, cy - r));
            b.line_to(Point::new(cx + r, cy));
            b.line_to(Point::new(cx, cy + r));
            b.line_to(Point::new(cx - r, cy));
            b.close();
        });
        frame.fill(&p, self.fill);
        if self.stroke.a > 0.01 {
            frame.stroke(&p, Stroke::default().with_color(self.stroke).with_width(1.4));
        }
        vec![frame.into_geometry()]
    }
}

/// Rotated vector stamp tile (`SUN / 20` tilted `-5°` in Calendar, tilted `GREAT` / `PAUSED` stamp).
#[allow(clippy::too_many_arguments)]
pub fn sekai_tilted_stamp<'a, M: 'a>(
    top_label: impl Into<String>,
    main_label: impl Into<String>,
    angle_deg: f32,
    fill: Color,
    top_col: Color,
    main_col: Color,
    w: f32,
    h: f32,
    c: SekaiPalette,
) -> Element<'a, M> {
    Canvas::new(TiltedStampCanvas {
        top_label: top_label.into(),
        main_label: main_label.into(),
        angle_rad: angle_deg.to_radians(),
        fill,
        top_col,
        main_col,
        line: c.line,
        ring_white: c.ring_white,
        shadow: c.line_shadow,
    })
    .width(w)
    .height(h)
    .into()
}

struct TiltedStampCanvas {
    top_label: String,
    main_label: String,
    angle_rad: f32,
    fill: Color,
    top_col: Color,
    main_col: Color,
    line: Color,
    ring_white: Color,
    shadow: Color,
}

impl<M> canvas::Program<M> for TiltedStampCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let bw = (bounds.width - 14.0).max(20.0);
        let bh = (bounds.height - 14.0).max(20.0);
        let r = (bh * 0.24).clamp(8.0, 16.0);

        frame.with_save(|f| {
            f.translate(Vector::new(cx, cy));
            f.rotate(self.angle_rad);

            // Hard offset shadow
            f.fill(
                &Path::rounded_rectangle(Point::new(-bw * 0.5 + 2.0, -bh * 0.5 + 3.5), Size::new(bw, bh), r.into()),
                self.shadow,
            );
            // Outer dark outline
            f.fill(
                &Path::rounded_rectangle(Point::new(-bw * 0.5, -bh * 0.5), Size::new(bw, bh), r.into()),
                self.line,
            );
            // Crisp white inner ring
            f.fill(
                &Path::rounded_rectangle(
                    Point::new(-bw * 0.5 + 2.0, -bh * 0.5 + 2.0),
                    Size::new(bw - 4.0, bh - 4.0),
                    (r - 2.0).max(4.0).into(),
                ),
                self.ring_white,
            );
            // Inner fill
            f.fill(
                &Path::rounded_rectangle(
                    Point::new(-bw * 0.5 + 4.0, -bh * 0.5 + 4.0),
                    Size::new(bw - 8.0, bh - 8.0),
                    (r - 4.0).max(3.0).into(),
                ),
                self.fill,
            );

            if self.top_label.is_empty() {
                f.fill_text(canvas::Text {
                    content: self.main_label.clone(),
                    position: Point::ORIGIN,
                    color: self.main_col,
                    size: (bh * 0.42).clamp(11.0, 22.0).into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            } else {
                f.fill_text(canvas::Text {
                    content: self.top_label.clone(),
                    position: Point::new(0.0, -bh * 0.23),
                    color: self.top_col,
                    size: 11.5.into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
                f.fill_text(canvas::Text {
                    content: self.main_label.clone(),
                    position: Point::new(0.0, bh * 0.14),
                    color: self.main_col,
                    size: (bh * 0.44).clamp(18.0, 32.0).into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }
        });

        vec![frame.into_geometry()]
    }
}

/// Circular compass rose widget for Wind direction (`WeatherPopup`).
pub fn sekai_compass<'a, M: 'a>(deg: f32, c: SekaiPalette) -> Element<'a, M> {
    Canvas::new(CompassCanvas {
        deg,
        ring: Color {
            a: 0.45,
            ..c.surface_divider
        },
        arrow: c.accent_mint,
    })
    .width(34.0)
    .height(34.0)
    .into()
}

struct CompassCanvas {
    deg: f32,
    ring: Color,
    arrow: Color,
}

impl<M> canvas::Program<M> for CompassCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let r = bounds.width.min(bounds.height) * 0.44;
        frame.stroke(
            &Path::circle(Point::new(cx, cy), r),
            Stroke::default().with_color(self.ring).with_width(1.2),
        );
        // Tiny north dot
        frame.fill(&Path::circle(Point::new(cx, cy - r), 1.8), self.arrow);
        frame.with_save(|f| {
            f.translate(Vector::new(cx, cy));
            f.rotate(self.deg.to_radians());
            let shaft = Path::line(Point::new(0.0, 6.5), Point::new(0.0, -6.5));
            let head = Path::new(|b| {
                b.move_to(Point::new(-4.0, -2.5));
                b.line_to(Point::new(0.0, -7.0));
                b.line_to(Point::new(4.0, -2.5));
            });
            f.stroke(&shaft, Stroke::default().with_color(self.arrow).with_width(1.8));
            f.stroke(&head, Stroke::default().with_color(self.arrow).with_width(1.8));
        });
        vec![frame.into_geometry()]
    }
}

/// 5 tiny diamond intensity pips for UV Index (`WeatherPopup`).
pub fn sekai_uv_dots<'a, M: 'a>(uv: f32, c: SekaiPalette) -> Element<'a, M> {
    let lit = if uv < 1.0 {
        0
    } else if uv < 3.0 {
        1
    } else if uv < 6.0 {
        2
    } else if uv < 8.0 {
        3
    } else if uv < 11.0 {
        4
    } else {
        5
    };
    let mut r = row![].spacing(4).align_y(Alignment::Center);
    for i in 0..5 {
        let col = if i < lit {
            if lit >= 4 { c.coral } else if lit >= 3 { c.yellow } else { c.accent_mint }
        } else {
            Color {
                a: 0.25,
                ..c.surface_divider
            }
        };
        r = r.push(sekai_diamond(8.0, col, Color::TRANSPARENT));
    }
    r.into()
}

/// 12-Month Diamond Progress Strip at bottom of Calendar (`CalendarPopup`).
pub fn sekai_month_diamonds<'a, M: 'a>(active_month_1_based: u32, c: SekaiPalette) -> Element<'a, M> {
    Canvas::new(MonthDiamondsCanvas {
        active_idx: active_month_1_based.saturating_sub(1).min(11) as usize,
        active_col: c.accent_alt,
        dim_col: Color {
            a: 0.72,
            ..c.surface_divider
        },
        underline: c.ring_white,
    })
    .width(Length::Fill)
    .height(26.0)
    .into()
}

struct MonthDiamondsCanvas {
    active_idx: usize,
    active_col: Color,
    dim_col: Color,
    underline: Color,
}

impl<M> canvas::Program<M> for MonthDiamondsCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let n = 12usize;
        let pad_x = 12.0;
        let span = (bounds.width - pad_x * 2.0).max(40.0);
        let step = span / (n - 1) as f32;
        let cy = bounds.height * 0.44;

        for i in 0..n {
            let cx = pad_x + (i as f32) * step;
            let active = i == self.active_idx;
            let r = if active { 6.4 } else { 3.7 };
            let p = Path::new(|b| {
                b.move_to(Point::new(cx, cy - r));
                b.line_to(Point::new(cx + r, cy));
                b.line_to(Point::new(cx, cy + r));
                b.line_to(Point::new(cx - r, cy));
                b.close();
            });
            frame.fill(&p, if active { self.active_col } else { self.dim_col });
            if active {
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(cx - 6.0, cy + r + 3.0),
                        Size::new(12.0, 2.2),
                        1.1.into(),
                    ),
                    self.underline,
                );
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Complete rounded SekaiPop notification toast backdrop (`NotificationPopupCard.qml`):
/// Hard shadow -> outer outline -> crisp white inner ring -> dark enamel body ->
/// strictly-inset rounded-left slanted gradient plate + halftone dots + 2 slanted light bands + dark cut seam.
#[allow(clippy::too_many_arguments)]
pub fn sekai_toast_bg<'a, M: 'a>(
    h: f32,
    plate_w: f32,
    plate_top: Color,
    plate_bot: Color,
    critical: bool,
    hovered: bool,
    c: SekaiPalette,
) -> Element<'a, M> {
    Canvas::new(ToastBgCanvas {
        plate_w,
        plate_top,
        plate_bot,
        critical,
        hovered,
        c,
    })
    .width(Length::Fill)
    .height(h)
    .into()
}

struct ToastBgCanvas {
    plate_w: f32,
    plate_top: Color,
    plate_bot: Color,
    critical: bool,
    hovered: bool,
    c: SekaiPalette,
}

impl<M> canvas::Program<M> for ToastBgCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let sh_x = if self.hovered { 5.0_f32 } else { 4.0_f32 };
        let sh_y = if self.hovered { 6.0_f32 } else { 4.0_f32 };
        let w = (bounds.width - sh_x).max(40.0);
        let h = (bounds.height - sh_y).max(24.0);
        let r = 22.0_f32.min(h * 0.45);
        let c = self.c;

        // 1. Hard drop shadow (single clean offset, slightly deeper on hover)
        frame.fill(
            &Path::rounded_rectangle(Point::new(sh_x, sh_y), Size::new(w, h), r.into()),
            c.line_shadow,
        );

        // 2. Outer outline (coral when critical, dark enamel rim normally)
        let rim_col = if self.critical { c.coral } else { c.line };
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into()),
            rim_col,
        );

        // 3. Crisp single white inner ring (slightly thicker on hover)
        let in1 = if self.critical { 3.2 } else { 2.4 };
        let r1 = (r - in1).max(4.0);
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(in1, in1),
                Size::new((w - in1 * 2.0).max(1.0), (h - in1 * 2.0).max(1.0)),
                r1.into(),
            ),
            c.ring_white,
        );

        // 4. Dark enamel body strictly inside the white ring
        let ring_w = if self.hovered { 2.8 } else { 2.2 };
        let in2 = in1 + ring_w;
        let fw = (w - in2 * 2.0).max(1.0);
        let fh = (h - in2 * 2.0).max(1.0);
        let r2 = (r - in2).max(4.0);
        let body_grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::new(0.0, in2), Point::new(0.0, in2 + fh))
                .add_stop(0.0, mix_col(c.surface, c.surface_hover, 0.25))
                .add_stop(1.0, c.surface),
        );
        frame.fill(
            &Path::rounded_rectangle(Point::new(in2, in2), Size::new(fw, fh), r2.into()),
            body_grad,
        );

        // 5. Left slanted colored plate with TRUE cubic Bézier rounded TL & BL corners (zero sharp corners!)
        let slant = (fh * 0.18).clamp(10.0, 18.0);
        let pw_top = (self.plate_w + slant * 0.5).min(fw - r2);
        let pw_bot = (self.plate_w - slant * 0.5).max(r2 + 4.0);
        let ix = in2;
        let iy = in2;
        let k = r2 * 0.552_284_8;
        let plate_path = Path::new(|b| {
            b.move_to(Point::new(ix + r2, iy));
            b.line_to(Point::new(ix + pw_top, iy));
            b.line_to(Point::new(ix + pw_bot, iy + fh));
            b.line_to(Point::new(ix + r2, iy + fh));
            b.bezier_curve_to(
                Point::new(ix + r2 - k, iy + fh),
                Point::new(ix, iy + fh - r2 + k),
                Point::new(ix, iy + fh - r2),
            );
            b.line_to(Point::new(ix, iy + r2));
            b.bezier_curve_to(
                Point::new(ix, iy + r2 - k),
                Point::new(ix + r2 - k, iy),
                Point::new(ix + r2, iy),
            );
            b.close();
        });
        let plate_grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::new(ix, iy), Point::new(ix, iy + fh))
                .add_stop(0.0, self.plate_top)
                .add_stop(1.0, self.plate_bot),
        );
        frame.fill(&plate_path, plate_grad);

        // 6. Halftone dots inside the plate (padded away from rounded corners)
        draw_halftone_dots(
            &mut frame,
            Rectangle::new(
                Point::new(ix + 10.0, iy + 8.0),
                Size::new((pw_bot - 14.0).max(10.0), (fh - 16.0).max(10.0)),
            ),
            12.0,
            2.5,
            0.95,
            Color { a: 0.16, ..c.line },
        );

        // 7. Two slanted stage-light glossy bands parallel to the cut edge
        let band_col = Color::from_rgba(1.0, 1.0, 1.0, 0.24);
        for &(off, bw) in &[(34.0_f32, 16.0_f32), (14.0_f32, 7.0_f32)] {
            let x_tl = (ix + pw_top - off).max(ix + r2);
            let x_tr = (x_tl + bw).min(ix + pw_top - 2.0);
            let x_br = (x_tr - slant).max(ix + r2);
            let x_bl = (x_tl - slant).max(ix + r2);
            if x_tr > x_tl + 1.0 && x_br > x_bl + 1.0 {
                let band = Path::new(|b| {
                    b.move_to(Point::new(x_tl, iy));
                    b.line_to(Point::new(x_tr, iy));
                    b.line_to(Point::new(x_br, iy + fh));
                    b.line_to(Point::new(x_bl, iy + fh));
                    b.close();
                });
                frame.fill(&band, band_col);
            }
        }

        // 8. Crisp dark slanted cut seam where the colored plate meets the dark enamel body
        let seam = Path::line(
            Point::new(ix + pw_top, iy),
            Point::new(ix + pw_bot, iy + fh),
        );
        frame.stroke(
            &seam,
            Stroke::default()
                .with_color(Color { a: 0.88, ..c.line })
                .with_width(2.4),
        );

        vec![frame.into_geometry()]
    }
}

/// Shared `tiny_skia` SekaiPop drawing primitives for the 2.5D perspective-mapped screens
/// (`hub_screen.rs`, `power_screen.rs`) so they match the Iced `SekaiPlate` / `Pill` system 1:1.
pub mod skia {
    use crate::phone_screen::{draw_text_into, fill_rounded_rect, stroke_rounded_rect};
    use crate::theme::hex_rgb;
    use cosmic_text::{Align, Color as TextColor, FontSystem, SwashCache};
    use tiny_skia::{
        Color, FillRule, GradientStop, LinearGradient, Mask, Paint, PathBuilder, Pixmap, Point,
        SpreadMode, Stroke, Transform,
    };
    use wibu_proto::ThemePalette;

    #[derive(Clone, Copy)]
    pub struct SkiaSekai {
        pub surface: Color,
        pub surface_hover: Color,
        pub surface_tile: Color,
        pub surface_divider: Color,
        pub line: Color,
        pub line_shadow: Color,
        pub ring_white: Color,
        pub chip_fill: Color,
        pub accent_mint: Color,
        pub accent_cyan: Color,
        pub accent_alt: Color,
        pub pink: Color,
        pub yellow: Color,
        pub green: Color,
        pub coral: Color,
        pub lavender: Color,
        pub ink_text: TextColor,
        pub ink_sub_text: TextColor,
        pub on_accent_text: TextColor,
        pub number_fill_text: TextColor,
        pub line_text: TextColor,
        pub white_text: TextColor,
    }

    fn rgb(t: (u8, u8, u8), a: u8) -> Color {
        Color::from_rgba8(t.0, t.1, t.2, a)
    }

    pub fn mix(a: Color, b: Color, t: f32) -> Color {
        let k = t.clamp(0.0, 1.0);
        Color::from_rgba(
            a.red() + (b.red() - a.red()) * k,
            a.green() + (b.green() - a.green()) * k,
            a.blue() + (b.blue() - a.blue()) * k,
            a.alpha() + (b.alpha() - a.alpha()) * k,
        )
        .unwrap_or(a)
    }

    pub fn to_text(c: Color) -> TextColor {
        TextColor::rgba(
            (c.red() * 255.0).round() as u8,
            (c.green() * 255.0).round() as u8,
            (c.blue() * 255.0).round() as u8,
            (c.alpha() * 255.0).round() as u8,
        )
    }

    impl SkiaSekai {
        pub fn from_theme(p: &ThemePalette) -> Self {
            let deep = rgb(hex_rgb(&p.deep), 255);
            let col_border = rgb(hex_rgb(&p.sticker_border), 255);
            let primary = rgb(hex_rgb(&p.primary), 255);
            let primary_cont = rgb(hex_rgb(&p.primary_cont), 255);
            let light_accent = rgb(hex_rgb(&p.light_accent), 255);
            let tertiary = rgb(hex_rgb(&p.tertiary), 255);
            let fg = rgb(hex_rgb(&p.fg), 255);
            let white = Color::WHITE;
            let is_mono = p.theme_preset.eq_ignore_ascii_case("mono");
            let mode = p.theme_mode.as_str();

            let (pink, yellow, green, coral, lavender) = if is_mono {
                (
                    Color::from_rgba8(218, 218, 218, 255),
                    Color::from_rgba8(232, 232, 232, 255),
                    Color::from_rgba8(192, 192, 192, 255),
                    Color::from_rgba8(178, 178, 178, 255),
                    Color::from_rgba8(204, 204, 204, 255),
                )
            } else {
                (
                    Color::from_rgba8(255, 146, 192, 255),
                    Color::from_rgba8(255, 224, 102, 255),
                    rgb(hex_rgb(&p.green), 255),
                    Color::from_rgba8(244, 108, 138, 255),
                    Color::from_rgba8(184, 160, 232, 255),
                )
            };

            if mode == "light" {
                let surface = mix(white, light_accent, 0.05);
                let surface_hover = mix(white, col_border, 0.09);
                let surface_tile = mix(white, light_accent, 0.14);
                let surface_divider = mix(white, col_border, 0.24);
                let line = mix(white, col_border, 0.72);
                let line_shadow = Color::from_rgba(col_border.red(), col_border.green(), col_border.blue(), 0.34).unwrap_or(col_border);
                let number_fill = mix(deep, col_border, 0.30);
                let ink_sub = Color::from_rgba(col_border.red(), col_border.green(), col_border.blue(), 0.70).unwrap_or(col_border);
                return Self {
                    surface,
                    surface_hover,
                    surface_tile,
                    surface_divider,
                    line,
                    line_shadow,
                    ring_white: white,
                    chip_fill: mix(deep, col_border, 0.45),
                    accent_mint: light_accent,
                    accent_cyan: primary,
                    accent_alt: tertiary,
                    pink,
                    yellow,
                    green,
                    coral,
                    lavender,
                    ink_text: to_text(col_border),
                    ink_sub_text: to_text(ink_sub),
                    on_accent_text: to_text(mix(deep, col_border, 0.35)),
                    number_fill_text: to_text(number_fill),
                    line_text: to_text(col_border),
                    white_text: TextColor::rgba(255, 255, 255, 255),
                };
            }

            if mode == "darker" {
                let surface = mix(deep, Color::BLACK, 0.40);
                let surface_hover = mix(surface, primary_cont, 0.30);
                let surface_tile = mix(surface, primary_cont, 0.22);
                let surface_divider = mix(surface, light_accent, 0.24);
                let line = mix(col_border, Color::BLACK, 0.32);
                let line_shadow = mix(deep, Color::BLACK, 0.72);
                let ring_white = mix(surface, white, 0.48);
                let number_fill = mix(deep, Color::BLACK, 0.55);
                let ink_sub = Color::from_rgba(fg.red(), fg.green(), fg.blue(), 0.66).unwrap_or(fg);
                return Self {
                    surface,
                    surface_hover,
                    surface_tile,
                    surface_divider,
                    line,
                    line_shadow,
                    ring_white,
                    chip_fill: mix(deep, Color::BLACK, 0.50),
                    accent_mint: light_accent,
                    accent_cyan: primary,
                    accent_alt: tertiary,
                    pink,
                    yellow,
                    green,
                    coral,
                    lavender,
                    ink_text: to_text(fg),
                    ink_sub_text: to_text(ink_sub),
                    on_accent_text: to_text(mix(deep, col_border, 0.30)),
                    number_fill_text: to_text(number_fill),
                    line_text: to_text(col_border),
                    white_text: TextColor::rgba(255, 255, 255, 255),
                };
            }

            let surface = mix(deep, primary_cont, 0.20);
            let surface_hover = mix(surface, primary_cont, 0.42);
            let surface_tile = mix(surface, primary_cont, 0.30);
            let surface_divider = mix(surface, light_accent, 0.30);
            let line_shadow = mix(deep, Color::BLACK, 0.50);
            let ring_white = mix(white, col_border, 0.04);
            let chip_fill = mix(deep, col_border, 0.46);
            let on_accent = mix(deep, col_border, 0.35);
            let number_fill = mix(deep, Color::BLACK, 0.38);

            Self {
                surface,
                surface_hover,
                surface_tile,
                surface_divider,
                line: col_border,
                line_shadow,
                ring_white,
                chip_fill,
                accent_mint: light_accent,
                accent_cyan: primary,
                accent_alt: tertiary,
                pink,
                yellow,
                green,
                coral,
                lavender,
                ink_text: to_text(fg),
                ink_sub_text: to_text(Color::from_rgba(fg.red(), fg.green(), fg.blue(), 0.70).unwrap_or(fg)),
                on_accent_text: to_text(on_accent),
                number_fill_text: to_text(number_fill),
                line_text: to_text(col_border),
                white_text: TextColor::rgba(255, 255, 255, 255),
            }
        }
    }

    fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let k = r * 0.552_284_8;
        let mut pb = PathBuilder::new();
        pb.move_to(x + r, y);
        pb.line_to(x + w - r, y);
        pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        pb.line_to(x + w, y + h - r);
        pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        pb.line_to(x + r, y + h);
        pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        pb.close();
        pb.finish()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fill_vgrad_rounded_rect(
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        top: Color,
        bot: Color,
    ) {
        let Some(path) = rounded_rect_path(x, y, w, h, r) else {
            return;
        };
        let Some(shader) = LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y + h),
            vec![GradientStop::new(0.0, top), GradientStop::new(1.0, bot)],
            SpreadMode::Pad,
            Transform::identity(),
        ) else {
            fill_rounded_rect(pm, x, y, w, h, r, top);
            return;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    /// Rich dark-enamel screen background with subtle corner halftone dot texture.
    pub fn draw_sekai_bg(pm: &mut Pixmap, c: SkiaSekai) {
        let w = pm.width() as f32;
        let h = pm.height() as f32;
        pm.fill(c.surface);
        // Subtle hexagonal halftone field fading from top-right corner
        let dot_col = Color::from_rgba(
            c.accent_mint.red(),
            c.accent_mint.green(),
            c.accent_mint.blue(),
            0.06,
        )
        .unwrap_or(c.surface_hover);
        let mut paint = Paint::default();
        paint.set_color(dot_col);
        paint.anti_alias = true;
        let spacing = 22.0_f32;
        let diag = (w * w + h * h).sqrt() * 0.65;
        let mut row_i = 0usize;
        let mut y = 12.0;
        while y < h {
            let off = if row_i % 2 == 1 { spacing * 0.5 } else { 0.0 };
            row_i += 1;
            let mut x = 12.0 + off;
            while x < w {
                let t = 1.0 - (x - w).hypot(y) / diag;
                if t > 0.08 {
                    let rad = 3.8 * t;
                    if let Some(circ) = PathBuilder::from_circle(x, y, rad) {
                        pm.fill_path(&circ, &paint, FillRule::Winding, Transform::identity(), None);
                    }
                }
                x += spacing;
            }
            y += spacing * 0.866;
        }
    }

    /// Signature `SekaiPlate` hero banner on `tiny_skia::Pixmap`:
    /// Hard drop shadow + dark outer rim + crisp white inner ring + vertical gradient
    /// + hexagonal halftone DotField + 2 slanted glossy stage-light bands!
    #[allow(clippy::too_many_arguments)]
    pub fn draw_sekai_plate(
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        top: Color,
        bot: Color,
        c: SkiaSekai,
    ) {
        // 1. Hard shadow + outer rim + crisp white inner ring
        fill_rounded_rect(pm, x, y + 5.0, w, h, r, c.line_shadow);
        fill_rounded_rect(pm, x, y, w, h, r, c.line);
        fill_rounded_rect(pm, x + 2.5, y + 2.5, w - 5.0, h - 5.0, (r - 2.5).max(4.0), c.ring_white);

        let fx = x + 5.2;
        let fy = y + 5.2;
        let fw = (w - 10.4).max(8.0);
        let fh = (h - 10.4).max(8.0);
        let fr = (r - 5.2).max(3.0);

        fill_vgrad_rounded_rect(pm, fx, fy, fw, fh, fr, top, bot);

        // Clip mask to plate interior so halftone & slanted bands never spill past rounded corners
        let mut mask = Mask::new(pm.width(), pm.height());
        if let (Some(m), Some(clip_path)) = (mask.as_mut(), rounded_rect_path(fx, fy, fw, fh, fr)) {
            m.fill_path(&clip_path, FillRule::Winding, true, Transform::identity());
        }
        let mask_ref = mask.as_ref();

        // 2. Hexagonal halftone DotField fading from top-right
        let dot_col = Color::from_rgba(c.line.red(), c.line.green(), c.line.blue(), 0.16).unwrap_or(c.line);
        let mut dot_paint = Paint::default();
        dot_paint.set_color(dot_col);
        dot_paint.anti_alias = true;
        let spacing = 14.5_f32;
        let diag = (fw * fw + fh * fh).sqrt() * 0.95;
        let mut row_i = 0usize;
        let mut dy = fy + 6.0;
        while dy < fy + fh {
            let off = if row_i % 2 == 1 { spacing * 0.5 } else { 0.0 };
            row_i += 1;
            let mut dx = fx + 6.0 + off;
            while dx < fx + fw {
                let t = 1.0 - (dx - (fx + fw)).hypot(dy - fy) / diag;
                if t > 0.08 {
                    let rad = 3.2 * t;
                    if rad >= 0.7
                        && let Some(circ) = PathBuilder::from_circle(dx, dy, rad)
                    {
                        pm.fill_path(&circ, &dot_paint, FillRule::Winding, Transform::identity(), mask_ref);
                    }
                }
                dx += spacing;
            }
            dy += spacing * 0.866;
        }

        // 3. Two slanted stage-light glossy bands
        let mut band_paint = Paint::default();
        band_paint.set_color(Color::from_rgba(1.0, 1.0, 1.0, 0.22).unwrap_or(Color::WHITE));
        band_paint.anti_alias = true;
        let skew = fh * 0.24;
        for (bx_off, bw) in [(fw * 0.54, 48.0_f32), (fw * 0.54 + 60.0, 20.0_f32)] {
            let bx = fx + bx_off;
            let mut pb = PathBuilder::new();
            pb.move_to(bx + skew, fy - 4.0);
            pb.line_to(bx + bw + skew, fy - 4.0);
            pb.line_to(bx + bw, fy + fh + 4.0);
            pb.line_to(bx, fy + fh + 4.0);
            pb.close();
            if let Some(p) = pb.finish() {
                pm.fill_path(&p, &band_paint, FillRule::Winding, Transform::identity(), mask_ref);
            }
        }
    }

    /// Glossy dark-enamel SekaiPop card container with subtle top specular hairline + inner glass rim.
    pub fn draw_sekai_card(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: SkiaSekai) {
        fill_rounded_rect(pm, x, y + 4.5, w, h, r, c.line_shadow);
        fill_rounded_rect(pm, x, y, w, h, r, c.line);
        fill_rounded_rect(pm, x + 2.2, y + 2.2, w - 4.4, h - 4.4, (r - 2.2).max(4.0), c.ring_white);
        fill_vgrad_rounded_rect(
            pm,
            x + 4.4,
            y + 4.4,
            w - 8.8,
            h - 8.8,
            (r - 4.4).max(3.0),
            mix(c.surface_tile, c.accent_cyan, 0.12),
            c.surface_tile,
        );
        // Subtle top specular highlight hairline
        let shine = Color::from_rgba(
            c.accent_mint.red(),
            c.accent_mint.green(),
            c.accent_mint.blue(),
            0.24,
        )
        .unwrap_or(c.accent_mint);
        fill_rounded_rect(pm, x + 16.0, y + 6.0, (w - 32.0).max(8.0), 2.0, 1.0, shine);
    }

    /// Tactile double-outlined SekaiPop Pill button (`dark outer rim -> white inner ring -> dark enamel OR bright accent fill`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_sekai_pill(
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        active: bool,
        hovered: bool,
        accent: Color,
        c: SkiaSekai,
    ) {
        let dy = if active { 1.5 } else { 0.0 };
        let sh = if active { 2.0 } else { 4.5 };
        fill_rounded_rect(pm, x, y + sh, w, h, r, c.line_shadow);
        fill_rounded_rect(pm, x, y + dy, w, h, r, c.line);
        let ring = if active || hovered {
            c.ring_white
        } else {
            mix(c.ring_white, c.surface_divider, 0.25)
        };
        fill_rounded_rect(pm, x + 2.2, y + dy + 2.2, w - 4.4, h - 4.4, (r - 2.2).max(4.0), ring);

        let (top, bot) = if active {
            (mix(accent, Color::WHITE, 0.24), accent)
        } else if hovered {
            (mix(c.surface_hover, accent, 0.30), c.surface_hover)
        } else {
            (mix(c.surface_hover, c.chip_fill, 0.35), c.chip_fill)
        };
        fill_vgrad_rounded_rect(
            pm,
            x + 4.4,
            y + dy + 4.4,
            w - 8.8,
            h - 8.8,
            (r - 4.4).max(3.0),
            top,
            bot,
        );
    }

    /// Crisp 45° rotated rhythm diamond (`◆`).
    pub fn draw_diamond(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, fill: Color, stroke: Option<Color>) {
        let mut pb = PathBuilder::new();
        pb.move_to(cx, cy - r);
        pb.line_to(cx + r, cy);
        pb.line_to(cx, cy + r);
        pb.line_to(cx - r, cy);
        pb.close();
        let Some(p) = pb.finish() else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(fill);
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        if let Some(sc) = stroke {
            paint.set_color(sc);
            let st = Stroke {
                width: 1.6,
                ..Default::default()
            };
            pm.stroke_path(&p, &paint, &st, Transform::identity(), None);
        }
    }

    /// 10 slanted parallelogram segments for Brightness / Volume sliders in Control Hub.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_slanted_gauge(
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        frac: f32,
        lit_col: Color,
        c: SkiaSekai,
    ) {
        let count = 10usize;
        let gap = 5.5_f32;
        let skew = (h * 0.28).clamp(4.0, 8.0);
        let seg_w = ((w - skew) - gap * (count as f32 - 1.0)) / (count as f32);
        let pct = (frac.clamp(0.0, 1.0)) * 100.0;

        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        let st = Stroke {
            width: 1.6,
            ..Default::default()
        };

        for i in 0..count {
            let sx = x + (i as f32) * (seg_w + gap);
            let mk_poly = |pw: f32| {
                let mut pb = PathBuilder::new();
                pb.move_to(sx + skew, y);
                pb.line_to(sx + pw + skew, y);
                pb.line_to(sx + pw, y + h);
                pb.line_to(sx, y + h);
                pb.close();
                pb.finish()
            };
            if let Some(slot) = mk_poly(seg_w) {
                paint.set_color(c.chip_fill);
                pm.fill_path(&slot, &paint, FillRule::Winding, Transform::identity(), None);
                paint.set_color(Color::from_rgba(c.surface_divider.red(), c.surface_divider.green(), c.surface_divider.blue(), 0.35).unwrap_or(c.line));
                pm.stroke_path(&slot, &paint, &st, Transform::identity(), None);
            }
            let f = ((pct - (i as f32) * 10.0) / 10.0).clamp(0.0, 1.0);
            if f > 0.02
                && let Some(lit) = mk_poly(seg_w * f)
            {
                paint.set_color(lit_col);
                pm.fill_path(&lit, &paint, FillRule::Winding, Transform::identity(), None);
                paint.set_color(c.line);
                pm.stroke_path(&lit, &paint, &st, Transform::identity(), None);
            }
        }
        // Keep `stroke_rounded_rect` imported for callers if needed
        let _ = stroke_rounded_rect;
    }

    /// Chunky multi-ring `StickerText` rendered onto `tiny_skia::Pixmap`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_sticker_text(
        fs: &mut FontSystem,
        sc: &mut SwashCache,
        pm: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        line_h: f32,
        align: Align,
        fill: TextColor,
        ring: TextColor,
        outline: TextColor,
    ) {
        let ring_r = (size * 0.075).clamp(1.8, 3.0);
        let out_r = ring_r + (size * 0.085).clamp(2.0, 3.6);
        // 1. Hard shadow + outer dark outline
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::TAU / 8.0;
            draw_text_into(fs, sc, pm, text, x + 2.0 + a.cos() * out_r, y + 3.0 + a.sin() * out_r, w, h, size, line_h, true, align, outline);
        }
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::TAU / 8.0;
            draw_text_into(fs, sc, pm, text, x + a.cos() * out_r, y + a.sin() * out_r, w, h, size, line_h, true, align, outline);
        }
        // 2. Crisp white inner ring
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::TAU / 8.0;
            draw_text_into(fs, sc, pm, text, x + a.cos() * ring_r, y + a.sin() * ring_r, w, h, size, line_h, true, align, ring);
        }
        // 3. Bold center fill
        draw_text_into(fs, sc, pm, text, x, y, w, h, size, line_h, true, align, fill);
    }
}

#[cfg(test)]
mod tests {
    use super::{bright_fill_needs_dark_numeral, color_luminance};
    use iced::Color;

    #[test]
    fn luminance_scales_with_channel_intensity() {
        assert_eq!(color_luminance(Color::BLACK), 0.0);
        assert!(color_luminance(Color::WHITE) > color_luminance(Color::from_rgb(0.5, 0.5, 0.5)));
        // Rec. 709 weighting: green dominates red and blue.
        let green = color_luminance(Color::from_rgb(0.0, 1.0, 0.0));
        let red = color_luminance(Color::from_rgb(1.0, 0.0, 0.0));
        assert!(green > red);
    }

    #[test]
    fn bright_fills_get_dark_numerals() {
        // Bright pastel coin faces flip to dark numerals for sharp contrast.
        assert!(bright_fill_needs_dark_numeral(Color::WHITE));
        assert!(!bright_fill_needs_dark_numeral(Color::from_rgb(0.10, 0.12, 0.20)));
        // Mid-luminance fills still get the default white ring.
        assert!(!bright_fill_needs_dark_numeral(Color::from_rgb(0.50, 0.55, 0.60)));
    }
}
