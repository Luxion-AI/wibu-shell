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
            pink: Color::from_rgb8(255, 146, 192),
            yellow: Color::from_rgb8(255, 224, 102),
            green: hex_color(&p.green),
            coral: Color::from_rgb8(244, 108, 138),
            lavender: Color::from_rgb8(184, 160, 232),
            peach_top: Color::from_rgb8(226, 168, 134),
            peach_bot: Color::from_rgb8(206, 142, 112),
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

/// Dark translucent glossy metric tile (`HUMIDITY`, `WIND · S`, `UV INDEX`) with subtle top rim shine.
pub fn sekai_glossy_tile<'a, M: 'a>(
    content: Element<'a, M>,
    pad: [u16; 2],
    c: SekaiPalette,
) -> Element<'a, M> {
    let top_shine = container(Space::new().width(Length::Fill).height(1.5)).style(move |_| {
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
    });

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
            a: 0.45,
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
            let r = if active { 6.2 } else { 3.3 };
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

/// Slanted left colored plate strip for Notification Toast Cards (`NotificationPopupCard.qml`).
pub fn sekai_slanted_plate_strip<'a, M: 'a>(
    w: f32,
    h: f32,
    top: Color,
    bot: Color,
    c: SekaiPalette,
) -> Element<'a, M> {
    Canvas::new(SlantedStripCanvas {
        top,
        bot,
        dot_color: Color {
            a: 0.18,
            ..c.line
        },
        band_color: Color::from_rgba(1.0, 1.0, 1.0, 0.24),
    })
    .width(w)
    .height(h)
    .into()
}

struct SlantedStripCanvas {
    top: Color,
    bot: Color,
    dot_color: Color,
    band_color: Color,
}

impl<M> canvas::Program<M> for SlantedStripCanvas {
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
        let h = bounds.height;
        let slant = 16.0;
        let poly = Path::new(|b| {
            b.move_to(Point::new(0.0, 0.0));
            b.line_to(Point::new(w, 0.0));
            b.line_to(Point::new((w - slant).max(8.0), h));
            b.line_to(Point::new(0.0, h));
            b.close();
        });
        let grad = canvas::Gradient::Linear(
            canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, h))
                .add_stop(0.0, self.top)
                .add_stop(1.0, self.bot),
        );
        frame.fill(&poly, grad);

        // Halftone dots inside the left colored plate
        draw_halftone_dots(
            &mut frame,
            Rectangle::new(Point::new(4.0, 4.0), Size::new((w - slant - 4.0).max(10.0), h - 8.0)),
            12.0,
            2.6,
            0.9,
            self.dot_color,
        );

        // Slanted light band parallel to the cut edge
        let band = Path::new(|b| {
            b.move_to(Point::new(w - 28.0, 0.0));
            b.line_to(Point::new(w - 14.0, 0.0));
            b.line_to(Point::new(w - 14.0 - slant, h));
            b.line_to(Point::new(w - 28.0 - slant, h));
            b.close();
        });
        frame.fill(&band, self.band_color);

        vec![frame.into_geometry()]
    }
}
