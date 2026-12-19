use crate::config::{local_clock_string, local_hm_and_date};
use crate::theme::{StickerCard, hex_color};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::widget::{Space, button, column, container, row, stack, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Size};
use wibu_proto::{LaptopStatus, NiriSnapshot, ThemePalette};

#[derive(Debug, Clone)]
pub enum PowerAction {
    Lock,
    Sleep,
    Hibernate,
    Reboot,
    Shutdown,
    Firmware,
    Logout,
}

#[derive(Debug, Clone)]
pub enum ViewAction {
    SetPowerMode(String),
    SetFanMode(String),
    SetKbdRgb(u8, u8, u8, u8),
    ToggleFnLock,
    SetCharge(u8, u8),
    FocusWorkspace(u64),
    FocusWindow(u64),
    Power(PowerAction),
    OpenLauncher,
    OpenHub,
    OpenPowerMenu,
    Close,
}

#[derive(Debug, Clone, Copy)]
enum VectorGlyph {
    VolumeHigh,
    VolumeMuted,
    Brightness,
    Mic,
    Lock,
    Sleep,
    Hibernate,
    Logout,
    Reboot,
    Firmware,
    Shutdown,
    Apps,
    Sliders,
}

struct VectorIconCanvas {
    glyph: VectorGlyph,
    ink: Color,
}

impl<M> canvas::Program<M> for VectorIconCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        draw_vector_glyph(&mut frame, self.glyph, bounds.width * 0.5, bounds.height * 0.5, bounds.width.min(bounds.height) * 0.36, self.ink);
        vec![frame.into_geometry()]
    }
}

fn draw_vector_glyph(frame: &mut canvas::Frame, glyph: VectorGlyph, cx: f32, cy: f32, r: f32, ink: Color) {
    let st = Stroke::default()
        .with_color(ink)
        .with_width((r * 0.24).clamp(1.8, 2.8))
        .with_line_cap(canvas::LineCap::Round)
        .with_line_join(canvas::LineJoin::Round);

    match glyph {
        VectorGlyph::VolumeHigh => {
            let body = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.85, cy - r * 0.32));
                b.line_to(Point::new(cx - r * 0.35, cy - r * 0.32));
                b.line_to(Point::new(cx + r * 0.15, cy - r * 0.72));
                b.line_to(Point::new(cx + r * 0.15, cy + r * 0.72));
                b.line_to(Point::new(cx - r * 0.35, cy + r * 0.32));
                b.line_to(Point::new(cx - r * 0.85, cy + r * 0.32));
                b.close();
            });
            frame.fill(&body, ink);
            for scale in [0.48_f32, 0.82_f32] {
                let arc = Path::new(|b| {
                    b.move_to(Point::new(cx + r * (0.28 + scale * 0.35), cy - r * scale * 0.55));
                    b.quadratic_curve_to(
                        Point::new(cx + r * (0.58 + scale * 0.52), cy),
                        Point::new(cx + r * (0.28 + scale * 0.35), cy + r * scale * 0.55),
                    );
                });
                frame.stroke(&arc, st);
            }
        }
        VectorGlyph::VolumeMuted => {
            let body = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.85, cy - r * 0.32));
                b.line_to(Point::new(cx - r * 0.35, cy - r * 0.32));
                b.line_to(Point::new(cx + r * 0.1, cy - r * 0.7));
                b.line_to(Point::new(cx + r * 0.1, cy + r * 0.7));
                b.line_to(Point::new(cx - r * 0.35, cy + r * 0.32));
                b.line_to(Point::new(cx - r * 0.85, cy + r * 0.32));
                b.close();
            });
            frame.fill(&body, ink);
            let x_mark = Path::new(|b| {
                b.move_to(Point::new(cx + r * 0.35, cy - r * 0.35));
                b.line_to(Point::new(cx + r * 0.9, cy + r * 0.35));
                b.move_to(Point::new(cx + r * 0.9, cy - r * 0.35));
                b.line_to(Point::new(cx + r * 0.35, cy + r * 0.35));
            });
            frame.stroke(&x_mark, st);
        }
        VectorGlyph::Brightness => {
            frame.fill(&Path::circle(Point::new(cx, cy), r * 0.42), ink);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let ray = Path::new(|b| {
                    b.move_to(Point::new(cx + a.cos() * r * 0.65, cy + a.sin() * r * 0.65));
                    b.line_to(Point::new(cx + a.cos() * r * 0.95, cy + a.sin() * r * 0.95));
                });
                frame.stroke(&ray, st);
            }
        }
        VectorGlyph::Mic => {
            let cap = Path::rounded_rectangle(
                Point::new(cx - r * 0.28, cy - r * 0.82),
                Size::new(r * 0.56, r * 0.95),
                (r * 0.28).into(),
            );
            frame.fill(&cap, ink);
            let cradle = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.58, cy - r * 0.1));
                b.quadratic_curve_to(
                    Point::new(cx, cy + r * 0.72),
                    Point::new(cx + r * 0.58, cy - r * 0.1),
                );
                b.move_to(Point::new(cx, cy + r * 0.35));
                b.line_to(Point::new(cx, cy + r * 0.82));
                b.move_to(Point::new(cx - r * 0.35, cy + r * 0.82));
                b.line_to(Point::new(cx + r * 0.35, cy + r * 0.82));
            });
            frame.stroke(&cradle, st);
        }
        VectorGlyph::Lock => {
            let body = Path::rounded_rectangle(
                Point::new(cx - r * 0.56, cy - r * 0.1),
                Size::new(r * 1.12, r * 0.88),
                (r * 0.22).into(),
            );
            frame.fill(&body, ink);
            let shackle = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.34, cy - r * 0.08));
                b.line_to(Point::new(cx - r * 0.34, cy - r * 0.45));
                b.quadratic_curve_to(
                    Point::new(cx, cy - r * 0.95),
                    Point::new(cx + r * 0.34, cy - r * 0.45),
                );
                b.line_to(Point::new(cx + r * 0.34, cy - r * 0.08));
            });
            frame.stroke(&shackle, st);
        }
        VectorGlyph::Sleep => {
            let moon = Path::new(|b| {
                b.move_to(Point::new(cx + r * 0.42, cy - r * 0.72));
                b.quadratic_curve_to(
                    Point::new(cx - r * 0.85, cy - r * 0.12),
                    Point::new(cx + r * 0.44, cy + r * 0.72),
                );
                b.quadratic_curve_to(
                    Point::new(cx - r * 0.08, cy),
                    Point::new(cx + r * 0.42, cy - r * 0.72),
                );
            });
            frame.fill(&moon, ink);
        }
        VectorGlyph::Hibernate => {
            let outer = Path::circle(Point::new(cx, cy), r * 0.78);
            frame.stroke(&outer, st);
            frame.fill(&Path::circle(Point::new(cx, cy), r * 0.3), ink);
        }
        VectorGlyph::Logout => {
            let door = Path::new(|b| {
                b.move_to(Point::new(cx + r * 0.1, cy - r * 0.72));
                b.line_to(Point::new(cx - r * 0.68, cy - r * 0.72));
                b.line_to(Point::new(cx - r * 0.68, cy + r * 0.72));
                b.line_to(Point::new(cx + r * 0.1, cy + r * 0.72));
                b.move_to(Point::new(cx - r * 0.18, cy));
                b.line_to(Point::new(cx + r * 0.78, cy));
                b.move_to(Point::new(cx + r * 0.45, cy - r * 0.32));
                b.line_to(Point::new(cx + r * 0.78, cy));
                b.line_to(Point::new(cx + r * 0.45, cy + r * 0.32));
            });
            frame.stroke(&door, st);
        }
        VectorGlyph::Reboot => {
            let arc = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.62, cy - r * 0.32));
                b.quadratic_curve_to(Point::new(cx, cy - r * 1.05), Point::new(cx + r * 0.65, cy - r * 0.25));
                b.quadratic_curve_to(Point::new(cx + r * 0.72, cy + r * 0.68), Point::new(cx - r * 0.15, cy + r * 0.74));
                b.move_to(Point::new(cx + r * 0.3, cy - r * 0.56));
                b.line_to(Point::new(cx + r * 0.68, cy - r * 0.22));
                b.line_to(Point::new(cx + r * 0.76, cy - r * 0.62));
            });
            frame.stroke(&arc, st);
        }
        VectorGlyph::Firmware => {
            let chip = Path::rounded_rectangle(
                Point::new(cx - r * 0.52, cy - r * 0.52),
                Size::new(r * 1.04, r * 1.04),
                (r * 0.2).into(),
            );
            frame.stroke(&chip, st);
            frame.fill(&Path::circle(Point::new(cx, cy), r * 0.24), ink);
        }
        VectorGlyph::Shutdown => {
            let ring = Path::new(|b| {
                b.move_to(Point::new(cx - r * 0.48, cy - r * 0.45));
                b.quadratic_curve_to(Point::new(cx - r * 0.92, cy + r * 0.22), Point::new(cx, cy + r * 0.78));
                b.quadratic_curve_to(Point::new(cx + r * 0.92, cy + r * 0.22), Point::new(cx + r * 0.48, cy - r * 0.45));
                b.move_to(Point::new(cx, cy - r * 0.85));
                b.line_to(Point::new(cx, cy - r * 0.05));
            });
            frame.stroke(&ring, st);
        }
        VectorGlyph::Apps => {
            for gx in [-0.45_f32, 0.2] {
                for gy in [-0.45_f32, 0.2] {
                    let dot = Path::rounded_rectangle(
                        Point::new(cx + r * gx - r * 0.16, cy + r * gy - r * 0.16),
                        Size::new(r * 0.52, r * 0.52),
                        (r * 0.14).into(),
                    );
                    frame.fill(&dot, ink);
                }
            }
        }
        VectorGlyph::Sliders => {
            for &(yy, kx) in &[(-0.42_f32, -0.22_f32), (0.08, 0.28), (0.55, -0.05)] {
                let line = Path::new(|b| {
                    b.move_to(Point::new(cx - r * 0.78, cy + r * yy));
                    b.line_to(Point::new(cx + r * 0.78, cy + r * yy));
                });
                frame.stroke(&line, st);
                frame.fill(&Path::circle(Point::new(cx + r * kx, cy + r * yy), r * 0.22), ink);
            }
        }
    }
}

/// SekaiPop-accurate OSD canvas with double-ring housing, Mint SekaiPlate, keycap icon, and 10 slanted gauge segments.
struct OsdSekaiCanvas<'a> {
    title: &'a str,
    value: Option<u8>,
    border_col: Color,
    shadow_col: Color,
    surface: Color,
    ring_col: Color,
    plate_col: Color,
    ink: Color,
    cache: &'a canvas::Cache,
}

impl<'a, M> canvas::Program<M> for OsdSekaiCanvas<'a> {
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
            let w = bounds.width - 8.0;
            let h = bounds.height - 10.0;
            let ox = 4.0;
            let oy = 2.0;

            // 1. Housing drop shadow
            let housing_shadow = Path::rounded_rectangle(
                Point::new(ox, oy + 5.0),
                Size::new(w, h),
                28.0.into(),
            );
            frame.fill(&housing_shadow, self.shadow_col);

            // 2. Outer dark outline + bright sticker ring + surface
            let outer = Path::rounded_rectangle(Point::new(ox, oy), Size::new(w, h), 28.0.into());
            frame.fill(&outer, self.ring_col);
            frame.stroke(&outer, Stroke::default().with_color(self.border_col).with_width(2.6));

            let surf_rect = Path::rounded_rectangle(
                Point::new(ox + 5.0, oy + 5.0),
                Size::new(w - 10.0, h - 10.0),
                23.0.into(),
            );
            frame.fill(&surf_rect, self.surface);

            // 3. Inner SekaiPlate (accent fill + hard offset shadow)
            let px = ox + 11.0;
            let py = oy + 11.0;
            let pw = w - 22.0;
            let ph = h - 24.0;
            let muted = self.value == Some(0) || self.title.to_ascii_lowercase().contains("mute");
            let plate_fill = if muted {
                Color::from_rgb8(0xc7, 0xb8, 0xea)
            } else if self.value.unwrap_or(0) > 100 {
                Color::from_rgb8(0xff, 0xa8, 0xd0)
            } else {
                self.plate_col
            };

            let plate_shadow = Path::rounded_rectangle(
                Point::new(px + 2.0, py + 4.0),
                Size::new(pw, ph),
                20.0.into(),
            );
            frame.fill(&plate_shadow, self.shadow_col);

            let plate = Path::rounded_rectangle(Point::new(px, py), Size::new(pw, ph), 20.0.into());
            frame.fill(&plate, plate_fill);
            frame.stroke(&plate, Stroke::default().with_color(self.border_col).with_width(2.4));

            // 4. Keycap icon on upper-left of SekaiPlate
            let kx = px + 12.0;
            let ky = py + 11.0;
            let ksz = 38.0;
            frame.fill(
                &Path::rounded_rectangle(Point::new(kx, ky + 3.0), Size::new(ksz, ksz), 12.0.into()),
                self.shadow_col,
            );
            let keycap = Path::rounded_rectangle(Point::new(kx, ky), Size::new(ksz, ksz), 12.0.into());
            frame.fill(&keycap, Color::WHITE);
            frame.stroke(&keycap, Stroke::default().with_color(self.border_col).with_width(2.0));

            let low = self.title.to_ascii_lowercase();
            let glyph = if low.contains("bright") {
                VectorGlyph::Brightness
            } else if low.contains("mic") {
                VectorGlyph::Mic
            } else if muted {
                VectorGlyph::VolumeMuted
            } else {
                VectorGlyph::VolumeHigh
            };
            draw_vector_glyph(frame, glyph, kx + ksz * 0.5, ky + ksz * 0.5, 11.5, self.ink);

            // 5. Ten slanted parallelogram segments at bottom of SekaiPlate
            let gx = px + 14.0;
            let gy = py + ph - 26.0;
            let gw = pw - 28.0;
            let gh = 14.0;
            let segs = 10usize;
            let gap = 5.0;
            let skew = 4.5;
            let seg_w = (gw - gap * ((segs - 1) as f32) - skew) / (segs as f32);
            let fill_val = (self.value.unwrap_or(100) as f32).clamp(0.0, 100.0) / 100.0;

            for i in 0..segs {
                let sx = gx + (i as f32) * (seg_w + gap);
                let seg_start = (i as f32) / (segs as f32);
                let seg_end = ((i + 1) as f32) / (segs as f32);
                let frac = ((fill_val - seg_start) / (seg_end - seg_start)).clamp(0.0, 1.0);

                let slot = slanted_poly(sx, gy, seg_w, gh, skew);
                frame.fill(&slot, Color::from_rgba(self.border_col.r, self.border_col.g, self.border_col.b, 0.22));
                if frac > 0.01 {
                    let lit = slanted_poly(sx, gy, seg_w * frac, gh, skew);
                    let lit_col = if muted {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.45)
                    } else {
                        Color::WHITE
                    };
                    frame.fill(&lit, lit_col);
                    frame.stroke(&lit, Stroke::default().with_color(self.border_col).with_width(1.5));
                }
            }
        });
        vec![geom]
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

pub fn view_osd<'a, M>(
    palette: &ThemePalette,
    title: &'a str,
    value: Option<u8>,
    cache: &'a canvas::Cache,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let border_col = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let surface = hex_color(&palette.light_surface);
    let ring_col = Color::WHITE;
    let mint = hex_color(&palette.primary);
    let ink = border_col;

    let muted = value == Some(0) || title.to_ascii_lowercase().contains("mute");
    let readout = if muted {
        "MUTE".to_string()
    } else if let Some(v) = value {
        format!("{v}%")
    } else {
        "OK".to_string()
    };

    let bg = Canvas::new(OsdSekaiCanvas {
        title,
        value,
        border_col,
        shadow_col,
        surface,
        ring_col,
        plate_col: mint,
        ink,
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let label = title.to_ascii_uppercase();
    let badge_fill = if muted { Color::from_rgb8(0xfb, 0x71, 0x85) } else { Color::WHITE };
    let overlay = container(
        row![
            Space::new().width(56),
            text(label).size(14).color(ink).width(Length::Fill),
            container(text(readout).size(22).color(ink))
                .padding([3, 13])
                .style(move |_| container::Style {
                    background: Some(Background::Color(badge_fill)),
                    border: Border {
                        color: border_col,
                        width: 2.4,
                        radius: 13.0.into(),
                    },
                    ..Default::default()
                }),
        ]
        .align_y(Alignment::Center),
    )
    .padding([20, 26])
    .width(Length::Fill);

    stack![bg, overlay]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view_powermenu<'a, M>(
    palette: &ThemePalette,
    cache: &'a canvas::Cache,
    map_msg: fn(ViewAction) -> M,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let border_col = hex_color(&palette.sticker_border);
    let shadow_col = hex_color(&palette.sticker_shadow);
    let surf = hex_color(&palette.light_surface);
    let surf_var = hex_color(&palette.light_surface_var);
    let mint = hex_color(&palette.primary);
    let blue = hex_color(&palette.tertiary);
    let warn = Color::from_rgb8(0xfd, 0xe0, 0x68);
    let danger = Color::from_rgb8(0xfb, 0x71, 0x85);
    let ink = border_col;

    let card_bg = Canvas::new(StickerCard {
        radius: 30.0,
        fill: surf,
        ring_col: Color::WHITE,
        border_col,
        shadow_col,
        border_w: 3.0,
        ring_w: 4.0,
        shadow_dx: 3.0,
        shadow_dy: 6.0,
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let close_btn = button(text("✕").size(13).color(ink))
        .padding([5, 11])
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hov { mint } else { surf_var })),
                text_color: ink,
                border: Border {
                    color: border_col,
                    width: 2.2,
                    radius: 999.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(map_msg(ViewAction::Close));

    let power_cap = |key: &str, label: &str, glyph: VectorGlyph, accent: Color, act: PowerAction| -> Element<'a, M> {
        let icon_canvas = Canvas::new(VectorIconCanvas { glyph, ink })
            .width(20)
            .height(20);
        let key_badge = container(text(key.to_string()).size(11).color(ink))
            .padding([2, 7])
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::WHITE)),
                border: Border {
                    color: border_col,
                    width: 1.8,
                    radius: 999.0.into(),
                },
                ..Default::default()
            });

        button(
            row![
                container(icon_canvas)
                    .width(34)
                    .height(34)
                    .center_x(34)
                    .center_y(34)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(Color::WHITE)),
                        border: Border {
                            color: border_col,
                            width: 2.0,
                            radius: 12.0.into(),
                        },
                        ..Default::default()
                    }),
                text(label.to_string()).size(14).color(ink).width(Length::Fill),
                key_badge,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([9, 12])
        .width(Length::Fill)
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if hov { accent } else { surf_var })),
                text_color: ink,
                border: Border {
                    color: border_col,
                    width: if hov { 2.8 } else { 2.2 },
                    radius: 20.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(map_msg(ViewAction::Power(act)))
        .into()
    };

    let content = container(
        column![
            row![
                container(text("POWER MENU").size(12).color(ink))
                    .padding([5, 13])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(mint)),
                        border: Border {
                            color: border_col,
                            width: 2.2,
                            radius: 999.0.into(),
                        },
                        ..Default::default()
                    }),
                Space::new().width(Length::Fill),
                close_btn,
            ]
            .align_y(Alignment::Center),
            row![
                power_cap("1", "Lock", VectorGlyph::Lock, mint, PowerAction::Lock),
                power_cap("2", "Sleep", VectorGlyph::Sleep, blue, PowerAction::Sleep),
            ]
            .spacing(10),
            row![
                power_cap("3", "Hibernate", VectorGlyph::Hibernate, blue, PowerAction::Hibernate),
                power_cap("4", "Log out", VectorGlyph::Logout, warn, PowerAction::Logout),
            ]
            .spacing(10),
            row![
                power_cap("5", "Reboot", VectorGlyph::Reboot, warn, PowerAction::Reboot),
                power_cap("6", "UEFI BIOS", VectorGlyph::Firmware, mint, PowerAction::Firmware),
            ]
            .spacing(10),
            power_cap("7", "Shut down", VectorGlyph::Shutdown, danger, PowerAction::Shutdown),
            container(
                text("1–7 untuk pilih cepat  •  Esc batal")
                    .size(11)
                    .color(Color::from_rgba(ink.r, ink.g, ink.b, 0.72)),
            )
            .align_x(Alignment::Center)
            .width(Length::Fill),
        ]
        .spacing(11),
    )
        .padding([20, 24])
        .width(Length::Fill)
        .height(Length::Fill);

    stack![card_bg, content]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Renders one floating Wibu Sticker Pill island directly over the transparent Bar window.
fn bar_sticker_island<'a, M: Clone + 'a>(
    inner: Element<'a, M>,
    fill: Color,
    border_col: Color,
    on_press: Option<M>,
) -> Element<'a, M> {
    let styled = container(inner)
        .padding([5, 13])
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: border_col,
                width: 2.3,
                radius: 999.0.into(),
            },
            ..Default::default()
        });

    if let Some(msg) = on_press {
        button(styled)
            .padding(2)
            .style(move |_, status| {
                let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if hov {
                        Color::WHITE
                    } else {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.85)
                    })),
                    border: Border {
                        color: border_col,
                        width: 2.2,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(msg)
            .into()
    } else {
        container(styled)
            .padding(2)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.92))),
                border: Border {
                    color: border_col,
                    width: 2.2,
                    radius: 999.0.into(),
                },
                ..Default::default()
            })
            .into()
    }
}

pub fn view_bar<'a, M>(
    palette: &ThemePalette,
    laptop: &LaptopStatus,
    niri: &NiriSnapshot,
    _cache: &'a canvas::Cache,
    map_msg: fn(ViewAction) -> M,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let border_col = hex_color(&palette.sticker_border);
    let surf = hex_color(&palette.light_surface);
    let mint = hex_color(&palette.primary);
    let blue = hex_color(&palette.tertiary);
    let ink = border_col;
    let crimson_ring = Color::from_rgb8(0xf4, 0x3f, 0x5e);
    let (clock_hm, date_str) = local_hm_and_date();

    let focused_win = niri.windows.iter().find(|w| w.is_focused);
    let app_name = focused_win
        .and_then(|w| w.app_id.as_deref())
        .unwrap_or("Wibu-Shell");
    let win_title = focused_win
        .and_then(|w| w.title.as_deref())
        .unwrap_or("Desktop");
    let short_title: String = if win_title.chars().count() > 26 {
        let mut s: String = win_title.chars().take(25).collect();
        s.push('…');
        s
    } else {
        win_title.to_string()
    };

    // Left Floating Islands: Active App + Mode/Temp
    let left_island = bar_sticker_island(
        row![
            text(app_name.to_string()).size(12).color(ink),
            text(format!("· {short_title}"))
                .size(11)
                .color(Color::from_rgba(ink.r, ink.g, ink.b, 0.72)),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        surf,
        border_col,
        Some(map_msg(ViewAction::OpenLauncher)),
    );

    let telemetry_island = bar_sticker_island(
        text(format!(
            "{}°C · {}%",
            laptop.telemetry.cpu_temp, laptop.backlight.percent
        ))
        .size(12)
        .color(ink)
        .into(),
        surf,
        border_col,
        Some(map_msg(ViewAction::OpenHub)),
    );

    // Center Floating Cluster: Battery + Circular Workspaces + Clock + Date
    let bat_island = bar_sticker_island(
        text(format!("⚡ {}%", laptop.power_supply.battery_capacity))
            .size(12)
            .color(ink)
            .into(),
        mint,
        border_col,
        None,
    );

    let mut ws_row = row![].spacing(5).align_y(Alignment::Center);
    for ws in &niri.workspaces {
        let label = ws.name.clone().unwrap_or_else(|| format!("{}", ws.idx));
        let active = ws.is_focused || ws.is_active;
        let occupied = niri.windows.iter().any(|w| w.workspace_id == Some(ws.id));
        let pill = button(
            container(text(label).size(12).color(ink))
                .width(26)
                .height(26)
                .center_x(26)
                .center_y(26),
        )
        .padding(0)
        .style(move |_, status| {
            let hov = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if active {
                Color::from_rgb8(0xfd, 0xd8, 0xe6)
            } else if occupied {
                mint
            } else if hov {
                Color::WHITE
            } else {
                surf
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: ink,
                border: Border {
                    color: if active { crimson_ring } else { border_col },
                    width: if active { 2.8 } else { 2.2 },
                    radius: 999.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(map_msg(ViewAction::FocusWorkspace(ws.id)));
        ws_row = ws_row.push(pill);
    }

    let clock_island = bar_sticker_island(
        text(clock_hm).size(13).color(ink).into(),
        Color::WHITE,
        border_col,
        None,
    );
    let date_island = bar_sticker_island(
        text(date_str).size(12).color(ink).into(),
        surf,
        border_col,
        None,
    );

    // Right Floating Islands: Quick tools + Hub + Power
    let apps_btn = bar_sticker_island(
        row![
            Canvas::new(VectorIconCanvas {
                glyph: VectorGlyph::Apps,
                ink,
            })
            .width(15)
            .height(15),
            text("Apps").size(12).color(ink),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
        mint,
        border_col,
        Some(map_msg(ViewAction::OpenLauncher)),
    );

    let hub_btn = bar_sticker_island(
        row![
            Canvas::new(VectorIconCanvas {
                glyph: VectorGlyph::Sliders,
                ink,
            })
            .width(15)
            .height(15),
            text("Hub").size(12).color(ink),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
        blue,
        border_col,
        Some(map_msg(ViewAction::OpenHub)),
    );

    let pwr_btn = bar_sticker_island(
        Canvas::new(VectorIconCanvas {
            glyph: VectorGlyph::Shutdown,
            ink,
        })
        .width(16)
        .height(16)
        .into(),
        Color::from_rgb8(0xfd, 0xd8, 0xe6),
        border_col,
        Some(map_msg(ViewAction::OpenPowerMenu)),
    );

    let _ = local_clock_string();

    container(
        row![
            row![left_island, telemetry_island]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::FillPortion(3)),
            row![bat_island, ws_row, clock_island, date_island]
                .spacing(6)
                .align_y(Alignment::Center),
            container(
                row![apps_btn, hub_btn, pwr_btn]
                    .spacing(7)
                    .align_y(Alignment::Center),
            )
            .align_x(Alignment::End)
            .width(Length::FillPortion(3)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([4, 6])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
