//! Wave F — Pixel Color Picker with 144Hz 11×11 Zoom Loupe HUD (`Mod+Alt+P` / `wibu-ctl pick-color`).
//!
//! Captures the focused monitor once via `screenshot::capture_focused_monitor()` (zero-race),
//! displays the frozen frame full-screen, and tracks the cursor with a crisp magnified pixel
//! loupe, center pixel crosshair, live swatch, and HEX / RGB / HSL / OKLCH readout.

use crate::screenshot::FrozenCapture;
use crate::sekai::{BOLD_FONT, MED_FONT, SekaiPalette};
use iced::mouse;
use iced::widget::canvas::{self, Action, Canvas, Frame, Path, Stroke};
use iced::widget::{image as iced_image, stack};
use iced::{Color, ContentFit, Element, Event, Length, Point, Rectangle, Size};
use std::io::Write;
use std::process::{Command, Stdio};
use wibu_proto::ThemePalette;

const GRID_N: i32 = 11; // 11×11 magnified pixel grid (center = 5,5)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorFormat {
    Hex,
    Rgb,
    Hsl,
    Oklch,
}

impl ColorFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
            Self::Oklch => "OKLCH",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Hex => Self::Rgb,
            Self::Rgb => Self::Hsl,
            Self::Hsl => Self::Oklch,
            Self::Oklch => Self::Hex,
        }
    }

    pub fn format(self, r: u8, g: u8, b: u8) -> String {
        match self {
            Self::Hex => rgb_to_hex(r, g, b),
            Self::Rgb => format!("rgb({r}, {g}, {b})"),
            Self::Hsl => {
                let (h, s, l) = rgb_to_hsl(r, g, b);
                format!("hsl({h:.0}, {s:.0}%, {l:.0}%)")
            }
            Self::Oklch => {
                let (l, c, h) = rgb_to_oklch(r, g, b);
                format!("oklch({l:.3} {c:.3} {h:.1})")
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum PickerMsg {
    Move(f32, f32),
    ZoomDelta(i8),
    CycleFormat,
    Pick,
    Cancel,
}

pub struct ColorPickerState {
    pub shot: FrozenCapture,
    pub cursor: Point,
    pub format: ColorFormat,
    /// Pixel magnification cell size (10.0, 13.0, or 16.0 px per screen pixel).
    pub zoom_step: u8,
}

impl ColorPickerState {
    pub fn new(shot: FrozenCapture) -> Self {
        let cx = (shot.logical_w as f32) * 0.5;
        let cy = (shot.logical_h as f32) * 0.5;
        Self {
            shot,
            cursor: Point::new(cx, cy),
            format: ColorFormat::Hex,
            zoom_step: 1,
        }
    }

    fn cell_px(&self) -> f32 {
        match self.zoom_step {
            0 => 10.0,
            1 => 13.0,
            _ => 16.0,
        }
    }

    pub fn zoom_label(&self) -> &'static str {
        match self.zoom_step {
            0 => "10×",
            1 => "13×",
            _ => "16×",
        }
    }

    pub fn adjust_zoom(&mut self, delta: i8) {
        let next = (self.zoom_step as i16 + i16::from(delta)).clamp(0, 2) as u8;
        self.zoom_step = next;
    }

    pub fn sample_pixel(&self, lx: f32, ly: f32) -> (u32, u32, u8, u8, u8) {
        let w = self.shot.rgba.width().max(1);
        let h = self.shot.rgba.height().max(1);
        let sx = (w as f32) / (self.shot.logical_w.max(1) as f32);
        let sy = (h as f32) / (self.shot.logical_h.max(1) as f32);
        let px = ((lx * sx).floor() as i64).clamp(0, (w - 1) as i64) as u32;
        let py = ((ly * sy).floor() as i64).clamp(0, (h - 1) as i64) as u32;
        let p = self.shot.rgba.get_pixel(px, py);
        (px, py, p[0], p[1], p[2])
    }

    pub fn current_formatted(&self) -> (String, String) {
        let (_, _, r, g, b) = self.sample_pixel(self.cursor.x, self.cursor.y);
        (self.format.format(r, g, b), rgb_to_hex(r, g, b))
    }

    pub fn view<'a>(&'a self, palette: &ThemePalette) -> Element<'a, PickerMsg> {
        let c = SekaiPalette::from_theme(palette);
        let bg = iced_image(self.shot.handle.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Fill);

        let overlay = Canvas::new(LoupeProgram { state: self, c })
            .width(Length::Fill)
            .height(Length::Fill);

        stack![bg, overlay]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

pub fn copy_text_to_clipboard(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy").stdin(Stdio::piped()).spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

struct LoupeProgram<'a> {
    state: &'a ColorPickerState,
    c: SekaiPalette,
}

impl<'a> canvas::Program<PickerMsg> for LoupeProgram<'a> {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<PickerMsg>> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let p = cursor.position_in(bounds)?;
                Some(Action::publish(PickerMsg::Move(p.x, p.y)).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                Some(Action::publish(PickerMsg::Pick).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                Some(Action::publish(PickerMsg::CycleFormat).and_capture())
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y,
                };
                if dy.abs() > 0.01 {
                    let step = if dy > 0.0 { 1 } else { -1 };
                    return Some(Action::publish(PickerMsg::ZoomDelta(step)).and_capture());
                }
                None
            }
            _ => None,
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
        let st = self.state;
        let c = self.c;
        let cur = st.cursor;
        let (px, py, r, g, b) = st.sample_pixel(cur.x, cur.y);
        let picked = Color::from_rgb8(r, g, b);
        let luma = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        let contrast_ink = if luma > 145.0 {
            Color::from_rgb8(14, 18, 22)
        } else {
            Color::WHITE
        };

        // 1. Crosshair guide lines with a subtle dark outer casing so they
        //    read crisply over both bright and dark screen content.
        let casing = Stroke::default()
            .with_color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))
            .with_width(3.0);
        let ink = Stroke::default().with_color(contrast_ink).with_width(1.2);
        let crosshairs = [
            Path::line(
                Point::new(cur.x - 14.0, cur.y),
                Point::new(cur.x - 4.0, cur.y),
            ),
            Path::line(
                Point::new(cur.x + 4.0, cur.y),
                Point::new(cur.x + 14.0, cur.y),
            ),
            Path::line(
                Point::new(cur.x, cur.y - 14.0),
                Point::new(cur.x, cur.y - 4.0),
            ),
            Path::line(
                Point::new(cur.x, cur.y + 4.0),
                Point::new(cur.x, cur.y + 14.0),
            ),
        ];
        for path in &crosshairs {
            frame.stroke(path, casing);
        }
        for path in &crosshairs {
            frame.stroke(path, ink);
        }

        // 2. Smart HUD placement (avoids clipping at right/bottom monitor edges!)
        let cell = st.cell_px();
        let grid_sz = cell * (GRID_N as f32);
        let card_w = grid_sz.max(240.0) + 32.0;
        let card_h = grid_sz + 108.0;
        let mut hx = cur.x + 26.0;
        let mut hy = cur.y + 26.0;
        if hx + card_w + 14.0 > bounds.width {
            hx = (cur.x - card_w - 26.0).max(12.0);
        }
        if hy + card_h + 14.0 > bounds.height {
            hy = (cur.y - card_h - 26.0).max(12.0);
        }

        // Outer SekaiPop dark-enamel shell: hard offset shadow + double-outlined
        // rim (dark line outer rim -> white inner ring).
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(hx + 3.0, hy + 5.0),
                Size::new(card_w, card_h),
                18.0.into(),
            ),
            c.line_shadow,
        );
        frame.fill(
            &Path::rounded_rectangle(Point::new(hx, hy), Size::new(card_w, card_h), 18.0.into()),
            c.surface,
        );
        frame.stroke(
            &Path::rounded_rectangle(Point::new(hx, hy), Size::new(card_w, card_h), 18.0.into()),
            Stroke::default().with_color(c.line).with_width(2.2),
        );
        frame.stroke(
            &Path::rounded_rectangle(
                Point::new(hx + 2.5, hy + 2.5),
                Size::new(card_w - 5.0, card_h - 5.0),
                15.5.into(),
            ),
            Stroke::default().with_color(c.ring_white).with_width(1.4),
        );

        // 3. Magnified 11×11 pixel mosaic inside loupe frame
        let gx = hx + (card_w - grid_sz) * 0.5;
        let gy = hy + 10.0;
        let img_w = st.shot.rgba.width() as i32;
        let img_h = st.shot.rgba.height() as i32;
        let half = GRID_N / 2;

        for row_i in 0..GRID_N {
            for col_i in 0..GRID_N {
                let sx = (px as i32 + col_i - half).clamp(0, img_w - 1) as u32;
                let sy = (py as i32 + row_i - half).clamp(0, img_h - 1) as u32;
                let pix = st.shot.rgba.get_pixel(sx, sy);
                let col = Color::from_rgb8(pix[0], pix[1], pix[2]);
                let rx = gx + (col_i as f32) * cell;
                let ry = gy + (row_i as f32) * cell;
                frame.fill(
                    &Path::rectangle(Point::new(rx, ry), Size::new(cell, cell)),
                    col,
                );
            }
        }

        // Crisp subtle pixel grid lines
        for i in 1..GRID_N {
            let off = (i as f32) * cell;
            frame.stroke(
                &Path::line(Point::new(gx + off, gy), Point::new(gx + off, gy + grid_sz)),
                Stroke::default()
                    .with_color(Color::from_rgba(0.0, 0.0, 0.0, 0.22))
                    .with_width(0.8),
            );
            frame.stroke(
                &Path::line(Point::new(gx, gy + off), Point::new(gx + grid_sz, gy + off)),
                Stroke::default()
                    .with_color(Color::from_rgba(0.0, 0.0, 0.0, 0.22))
                    .with_width(0.8),
            );
        }

        // Outer border of magnified mosaic
        frame.stroke(
            &Path::rectangle(Point::new(gx, gy), Size::new(grid_sz, grid_sz)),
            Stroke::default().with_color(c.accent_mint).with_width(1.6),
        );

        // Center pixel high-contrast double target box
        let cx_box = gx + (half as f32) * cell;
        let cy_box = gy + (half as f32) * cell;
        frame.stroke(
            &Path::rectangle(
                Point::new(cx_box - 1.0, cy_box - 1.0),
                Size::new(cell + 2.0, cell + 2.0),
            ),
            Stroke::default().with_color(Color::BLACK).with_width(2.0),
        );
        frame.stroke(
            &Path::rectangle(Point::new(cx_box, cy_box), Size::new(cell, cell)),
            Stroke::default().with_color(Color::WHITE).with_width(1.8),
        );

        // 4. Swatch + Active Format Readout + Secondary Values + Hint
        let info_y = gy + grid_sz + 10.0;
        // Swatch badge with double-ring rim: dark outer casing + white inner ring.
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(hx + 10.0, info_y),
                Size::new(34.0, 34.0),
                9.0.into(),
            ),
            picked,
        );
        frame.stroke(
            &Path::rounded_rectangle(
                Point::new(hx + 10.0, info_y),
                Size::new(34.0, 34.0),
                9.0.into(),
            ),
            Stroke::default().with_color(c.line).with_width(2.4),
        );
        frame.stroke(
            &Path::rounded_rectangle(
                Point::new(hx + 12.0, info_y + 2.0),
                Size::new(30.0, 30.0),
                7.5.into(),
            ),
            Stroke::default().with_color(c.ring_white).with_width(1.2),
        );

        // Primary formatted value
        let primary = st.format.format(r, g, b);
        frame.fill_text(canvas::Text {
            content: primary,
            position: Point::new(hx + 52.0, info_y + 9.0),
            color: c.ink,
            size: 13.0.into(),
            font: BOLD_FONT,
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        // Format badge + coordinates + zoom, with a 45° diamond accent badge
        // (dark outer casing, mint inner fill) next to the format label.
        let diamond_cx = hx + 58.5;
        let diamond_cy = info_y + 26.0;
        for (rad, fill) in [(5.6, c.line), (3.8, c.accent_mint)] {
            let diamond = Path::new(|pb| {
                pb.move_to(Point::new(diamond_cx, diamond_cy - rad));
                pb.line_to(Point::new(diamond_cx + rad, diamond_cy));
                pb.line_to(Point::new(diamond_cx, diamond_cy + rad));
                pb.line_to(Point::new(diamond_cx - rad, diamond_cy));
                pb.close();
            });
            frame.fill(&diamond, fill);
        }
        frame.fill_text(canvas::Text {
            content: format!("{} · ({px}, {py}) · {}", st.format.label(), st.zoom_label()),
            position: Point::new(hx + 68.0, info_y + 26.0),
            color: c.accent_mint,
            size: 9.8.into(),
            font: MED_FONT,
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        // Secondary compact values line
        let (h, s, l) = rgb_to_hsl(r, g, b);
        frame.fill_text(canvas::Text {
            content: format!("RGB {r},{g},{b}  ·  HSL {h:.0}° {s:.0}% {l:.0}%"),
            position: Point::new(hx + 10.0, info_y + 50.0),
            color: c.ink_sub,
            size: 9.2.into(),
            font: MED_FONT,
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        // Compact WCAG contrast readout against black and white.
        let lin = |v: u8| -> f32 {
            let s = f32::from(v) / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        let lum = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
        // Best of contrast vs white and vs black, plus its WCAG rating.
        let (best_ratio, rating) = {
            let white = 1.05 / (lum + 0.05);
            let black = (lum + 0.05) / 0.05;
            if white >= black {
                (
                    white,
                    if white >= 7.0 {
                        "AAA"
                    } else if white >= 4.5 {
                        "AA"
                    } else {
                        "Low"
                    },
                )
            } else {
                (
                    black,
                    if black >= 7.0 {
                        "AAA"
                    } else if black >= 4.5 {
                        "AA"
                    } else {
                        "Low"
                    },
                )
            }
        };
        frame.fill_text(canvas::Text {
            content: format!("Contrast {rating} {best_ratio:.1}:1"),
            position: Point::new(hx + 10.0, info_y + 66.0),
            color: c.ink_sub,
            size: 9.2.into(),
            font: MED_FONT,
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        // Control hint footer
        frame.fill_text(canvas::Text {
            content: "Click Copy · Right/Tab Format · Scroll Zoom · Esc Cancel".to_string(),
            position: Point::new(hx + card_w * 0.5, hy + card_h - 14.0),
            color: c.ink_sub,
            size: 8.6.into(),
            font: MED_FONT,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        mouse::Interaction::Crosshair
    }
}

pub fn rgb_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let l = (max + min) * 0.5;
    if d < 1e-5 {
        return (0.0, 0.0, l * 100.0);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let mut h = if (max - rf).abs() < 1e-5 {
        ((gf - bf) / d) % 6.0
    } else if (max - gf).abs() < 1e-5 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h *= 60.0;
    if h < 0.0 {
        h += 360.0;
    }
    (h, s * 100.0, l * 100.0)
}

fn srgb_to_linear(v: u8) -> f32 {
    let x = f32::from(v) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

pub fn rgb_to_oklch(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let lr = srgb_to_linear(r);
    let lg = srgb_to_linear(g);
    let lb = srgb_to_linear(b);
    let l = (0.41222146 * lr + 0.53633255 * lg + 0.051445995 * lb).cbrt();
    let m = (0.2119035 * lr + 0.6806995 * lg + 0.10739696 * lb).cbrt();
    let s = (0.08830246 * lr + 0.28171885 * lg + 0.6299787 * lb).cbrt();
    let ok_l = 0.21045426 * l + 0.7936178 * m - 0.004072047 * s;
    let ok_a = 1.9779985 * l - 2.4285922 * m + 0.4505937 * s;
    let ok_b = 0.025904037 * l + 0.78277177 * m - 0.80867577 * s;
    let c = (ok_a * ok_a + ok_b * ok_b).sqrt();
    let mut h = ok_b.atan2(ok_a).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    (
        ok_l.clamp(0.0, 1.0),
        c.max(0.0),
        if c < 1e-4 { 0.0 } else { h },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rgb_to_hex_hsl_and_oklch() {
        assert_eq!(rgb_to_hex(0x80, 0xD5, 0xD3), "#80D5D3");
        let (h, s, l) = rgb_to_hsl(255, 0, 0);
        assert!((h - 0.0).abs() < 0.5);
        assert!((s - 100.0).abs() < 0.5);
        assert!((l - 50.0).abs() < 0.5);

        let (ol, oc, _) = rgb_to_oklch(255, 255, 255);
        assert!((ol - 1.0).abs() < 0.01);
        assert!(oc < 0.001);
    }

    #[test]
    fn cycles_all_color_formats() {
        let mut f = ColorFormat::Hex;
        f = f.next();
        assert_eq!(f, ColorFormat::Rgb);
        f = f.next();
        assert_eq!(f, ColorFormat::Hsl);
        f = f.next();
        assert_eq!(f, ColorFormat::Oklch);
        f = f.next();
        assert_eq!(f, ColorFormat::Hex);
    }
}
