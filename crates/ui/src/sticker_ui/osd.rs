use super::*;

const OSD_OPEN_SECS: f32 = 0.24;
const OSD_CLOSE_SECS: f32 = 0.22;
const OSD_HIDDEN_Y: f32 = -124.0;
const OSD_ENTRY_Y: f32 = -52.0;

pub struct OsdState {
    pub title: String,
    pub target_value: Option<u8>,
    pub shown_value: f32,
    pub muted: bool,
    pub y_offset: f32,
    pub pulse: f32,
    open_pending: bool,
    open_started: Option<Instant>,
    close_started: Option<Instant>,
    last_tick: Instant,
}

impl Default for OsdState {
    fn default() -> Self {
        Self::new()
    }
}

impl OsdState {
    pub fn new() -> Self {
        Self {
            title: "Volume".into(),
            target_value: Some(50),
            shown_value: 50.0,
            muted: false,
            y_offset: OSD_HIDDEN_Y,
            pulse: 0.0,
            open_pending: false,
            open_started: None,
            close_started: None,
            last_tick: Instant::now(),
        }
    }

    pub fn trigger(&mut self, title: String, value: Option<u8>, already_open: bool, surface_ready: bool) {
        let now = Instant::now();
        let muted = value == Some(0) || title.to_ascii_lowercase().contains("mute");
        let target_num = value.unwrap_or(100) as f32;
        self.title = title;
        self.target_value = value;
        self.muted = muted;
        self.pulse = 1.0;
        self.last_tick = now;

        if already_open {
            if self.close_started.is_some() {
                self.close_started = None;
                self.open_pending = false;
                self.open_started = Some(now);
            }
        } else {
            self.close_started = None;
            if surface_ready {
                self.open_pending = false;
                self.open_started = Some(now);
            } else {
                self.open_started = None;
                self.open_pending = true;
            }
            self.y_offset = OSD_ENTRY_Y;
            self.shown_value = target_num * 0.65;
        }
    }

    pub fn notify_surface_ready(&mut self, now: Instant) {
        if self.open_pending && self.open_started.is_none() {
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
    }

    pub fn start_close_animation(&mut self) {
        if self.close_started.is_some() {
            return;
        }
        self.open_pending = false;
        self.open_started = None;
        self.close_started = Some(Instant::now());
        self.last_tick = Instant::now();
    }

    pub fn has_active_animation(&self) -> bool {
        let target_num = self.target_value.unwrap_or(100) as f32;
        self.open_pending
            || self.open_started.is_some()
            || self.close_started.is_some()
            || self.pulse > 0.01
            || (self.shown_value - target_num).abs() > 0.25
    }

    pub fn step_animations(&mut self, now: Instant) -> (bool, bool) {
        if self.open_pending && self.open_started.is_none() {
            if now.saturating_duration_since(self.last_tick) < std::time::Duration::from_millis(120) {
                return (false, false);
            }
            self.open_pending = false;
            self.open_started = Some(now);
            self.last_tick = now;
        }
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.04);
        self.last_tick = now;

        let prev_y = self.y_offset;
        let prev_val = self.shown_value;
        let prev_pulse = self.pulse;
        let was_moving = self.open_started.is_some() || self.close_started.is_some();

        let target_num = self.target_value.unwrap_or(100) as f32;
        let val_alpha = 1.0 - (-dt * 20.0).exp();
        self.shown_value += (target_num - self.shown_value) * val_alpha;
        if (self.shown_value - target_num).abs() <= 0.25 {
            self.shown_value = target_num;
        }

        self.pulse *= (-dt * 12.0).exp();
        if self.pulse <= 0.01 {
            self.pulse = 0.0;
        }

        let mut finished_close = false;
        if let Some(t0) = self.open_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OSD_OPEN_SECS).clamp(0.0, 1.0);
            let inv = t - 1.0;
            let k = 1.0 + 2.2 * inv.powi(3) + 1.2 * inv.powi(2);
            self.y_offset = (1.0 - k) * OSD_ENTRY_Y;
            if t >= 1.0 {
                self.open_started = None;
                self.y_offset = 0.0;
            }
        } else if let Some(t0) = self.close_started {
            let t = (now.saturating_duration_since(t0).as_secs_f32() / OSD_CLOSE_SECS).clamp(0.0, 1.0);
            let k = t * t * (0.45 + 0.55 * t);
            self.y_offset = k * OSD_HIDDEN_Y;
            if t >= 1.0 {
                self.close_started = None;
                finished_close = true;
            }
        } else {
            self.y_offset = 0.0;
        }

        let still_moving = self.open_started.is_some() || self.close_started.is_some();
        let changed = (self.y_offset - prev_y).abs() > 0.05
            || (self.shown_value - prev_val).abs() > 0.05
            || (self.pulse - prev_pulse).abs() > 0.005
            || (was_moving && !still_moving);

        (changed, finished_close)
    }
}

// ---------------------------------------------------------------------------
// OSD Canvas (SekaiPop OSDIndicator.qml faithful)
// ---------------------------------------------------------------------------

struct OsdSekaiCanvas<'a> {
    title: &'a str,
    target_value: Option<u8>,
    shown_value: f32,
    muted: bool,
    y_offset: f32,
    pulse: f32,
    c: SekaiPalette,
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
            let c = self.c;
            let is_status = self.target_value.is_none() && !self.muted;
            let w = bounds.width - 14.0;
            let h = if is_status { 82.0 } else { 118.0 };
            let ox = 7.0;
            let oy = (if is_status { 38.0 } else { 22.0 }) + self.y_offset;

            // 1. Hard drop shadow
            frame.fill(
                &Path::rounded_rectangle(Point::new(ox, oy + 5.0), Size::new(w, h), 28.0.into()),
                c.line_shadow,
            );
            // 2. Outer dark rim + crisp white inner ring + dark enamel housing
            frame.fill(
                &Path::rounded_rectangle(Point::new(ox, oy), Size::new(w, h), 28.0.into()),
                c.line,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(ox + 2.4, oy + 2.4),
                    Size::new(w - 4.8, h - 4.8),
                    25.6.into(),
                ),
                c.ring_white,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(ox + 5.4, oy + 5.4),
                    Size::new(w - 10.8, h - 10.8),
                    22.6.into(),
                ),
                c.surface,
            );

            // 3. Inner SekaiPlate (gradient + halftone dots + 2 slanted light bands)
            let px = ox + 11.0;
            let py = oy + 11.0;
            let pw = w - 22.0;
            let ph = h - 25.0;
            let (plate_top, plate_bot) = if self.muted {
                (mix_col(c.lavender, c.ring_white, 0.22), c.lavender)
            } else if self.target_value.unwrap_or(0) > 100 {
                (mix_col(c.pink, c.ring_white, 0.20), c.pink)
            } else {
                (c.accent_mint, c.accent_cyan)
            };
            frame.fill(
                &Path::rounded_rectangle(Point::new(px, py + 4.0), Size::new(pw, ph), 18.0.into()),
                c.line_shadow,
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(px, py), Size::new(pw, ph), 18.0.into()),
                c.line,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(px + 2.0, py + 2.0),
                    Size::new(pw - 4.0, ph - 4.0),
                    16.0.into(),
                ),
                c.ring_white,
            );
            let fx = px + 4.0;
            let fy = py + 4.0;
            let fw = pw - 8.0;
            let fh = ph - 8.0;
            let plate_grad = canvas::Gradient::Linear(
                canvas::gradient::Linear::new(Point::new(fx, fy), Point::new(fx, fy + fh))
                    .add_stop(0.0, plate_top)
                    .add_stop(1.0, plate_bot),
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(fx, fy), Size::new(fw, fh), 14.0.into()),
                plate_grad,
            );

            // Hexagonal halftone dots fading from top-right
            let dot_col = Color { a: 0.16, ..c.line };
            let diag = (fw * fw + fh * fh).sqrt() * 0.95;
            let mut row_i = 0usize;
            let mut dy = fy + 6.0;
            while dy < fy + fh - 3.0 {
                let off = if row_i % 2 == 1 { 6.5 } else { 0.0 };
                row_i += 1;
                let mut dx = fx + 6.0 + off;
                while dx < fx + fw - 3.0 {
                    let t = 1.0 - ((dx - (fx + fw)).hypot(dy - fy)) / diag;
                    if t > 0.10 {
                        let r = 2.8 * t;
                        if r >= 0.65 {
                            frame.fill(&Path::circle(Point::new(dx, dy), r), dot_col);
                        }
                    }
                    dx += 13.0;
                }
                dy += 11.2;
            }
            // Two slanted stage-light glossy bands
            let band_col = Color::from_rgba(1.0, 1.0, 1.0, 0.22);
            let skew = fh * 0.22;
            for (bx_off, bw) in [(fw * 0.52, 38.0_f32), (fw * 0.52 + 46.0, 16.0_f32)] {
                let bx = fx + bx_off;
                let max_x = fx + fw - 4.0;
                let band = Path::new(|b| {
                    b.move_to(Point::new((bx + skew).min(max_x), fy));
                    b.line_to(Point::new((bx + bw + skew).min(max_x), fy));
                    b.line_to(Point::new((bx + bw).min(max_x), fy + fh));
                    b.line_to(Point::new(bx.min(max_x), fy + fh));
                    b.close();
                });
                frame.fill(&band, band_col);
            }

            // 4. Double-outlined dark icon keycap
            let scale = 1.0 + self.pulse * 0.14;
            let ksz = (if is_status { 36.0 } else { 40.0 }) * scale;
            let kcx = fx + (if is_status { 26.0 } else { 28.0 });
            let kcy = if is_status { fy + fh * 0.5 } else { fy + 26.0 };
            let kx = kcx - ksz * 0.5;
            let ky = kcy - ksz * 0.5;
            frame.fill(
                &Path::rounded_rectangle(Point::new(kx, ky + 3.0), Size::new(ksz, ksz), 12.0.into()),
                c.line_shadow,
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(kx, ky), Size::new(ksz, ksz), 12.0.into()),
                c.line,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(kx + 2.0, ky + 2.0),
                    Size::new(ksz - 4.0, ksz - 4.0),
                    10.0.into(),
                ),
                c.ring_white,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(kx + 4.0, ky + 4.0),
                    Size::new(ksz - 8.0, ksz - 8.0),
                    8.0.into(),
                ),
                c.chip_fill,
            );

            let low = self.title.to_ascii_lowercase();
            let icon_cp = if low.contains("no external")
                || low.contains("error")
                || low.contains("fail")
            {
                "\u{E000}"
            } else if low.contains("bright") {
                "\u{E81A}"
            } else if low.contains("mic") {
                "\u{E31D}"
            } else if low.contains("primary")
                || low.contains("display")
                || low.contains("monitor")
                || low.contains("edp")
                || low.contains("hdmi")
                || low.contains("screen")
            {
                "\u{E30C}"
            } else if low.contains("warm")
                || low.contains("night")
                || low.contains("kelvin")
                || (low.ends_with('k') && low.chars().any(|ch| ch.is_ascii_digit()))
            {
                "\u{E51C}"
            } else if low.contains("theme") || low.contains("preset") || low.contains("scene") {
                "\u{E40A}"
            } else if low.contains("game") {
                "\u{E30F}"
            } else if low.contains("cinema") {
                "\u{E02C}"
            } else if low.contains("dnd") {
                "\u{E7F6}"
            } else if low.contains("lock") {
                "\u{E897}"
            } else if self.muted {
                "\u{E04F}"
            } else {
                "\u{E050}"
            };
            frame.fill_text(canvas::Text {
                content: icon_cp.to_string(),
                position: Point::new(kcx, kcy),
                color: c.ring_white,
                size: ((if is_status { 19.0 } else { 21.0 }) * scale).into(),
                font: MS_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

            let label_text = if self.muted && self.title.eq_ignore_ascii_case("mute") {
                "AUDIO".to_string()
            } else {
                self.title.to_ascii_uppercase()
            };
            let (lbl_x, lbl_y) = if is_status {
                (fx + 54.0, fy + fh * 0.5)
            } else {
                (fx + 56.0, fy + 26.0)
            };
            frame.fill_text(canvas::Text {
                content: label_text,
                position: Point::new(lbl_x, lbl_y),
                color: c.on_accent,
                size: (if is_status { 14.0 } else { 14.5 }).into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Left.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });

            // 5. Chunky StickerText readout (percentage mode) OR compact status badge (non-numeric)
            let rx = fx + fw - 14.0;
            let ry = (if is_status { fy + fh * 0.5 } else { fy + 25.0 }) - self.pulse * 3.0;
            if self.muted {
                frame.with_save(|f| {
                    f.translate(Vector::new(rx - 34.0, ry));
                    f.rotate((-6.0_f32).to_radians());
                    let bw = 72.0;
                    let bh = 28.0;
                    f.fill(
                        &Path::rounded_rectangle(Point::new(-bw * 0.5, -bh * 0.5 + 2.5), Size::new(bw, bh), 9.0.into()),
                        c.line_shadow,
                    );
                    f.fill(
                        &Path::rounded_rectangle(Point::new(-bw * 0.5, -bh * 0.5), Size::new(bw, bh), 9.0.into()),
                        c.line,
                    );
                    f.fill(
                        &Path::rounded_rectangle(Point::new(-bw * 0.5 + 2.0, -bh * 0.5 + 2.0), Size::new(bw - 4.0, bh - 4.0), 7.0.into()),
                        c.ring_white,
                    );
                    f.fill(
                        &Path::rounded_rectangle(Point::new(-bw * 0.5 + 4.0, -bh * 0.5 + 4.0), Size::new(bw - 8.0, bh - 8.0), 5.0.into()),
                        c.coral,
                    );
                    f.fill_text(canvas::Text {
                        content: "MUTE".into(),
                        position: Point::ORIGIN,
                        color: c.on_accent,
                        size: 13.5.into(),
                        font: BOLD_FONT,
                        align_x: iced::alignment::Horizontal::Center.into(),
                        align_y: iced::alignment::Vertical::Center,
                        ..Default::default()
                    });
                });
            } else if is_status {
                // Clean compact check/status pill for non-percentage notifications (no fake OK / volume bar!)
                let is_err = low.contains("no external") || low.contains("error") || low.contains("fail");
                let badge_txt = if is_err { "!" } else { "\u{E876}" };
                let bsz = 30.0;
                let bx = rx - bsz;
                let by = ry - bsz * 0.5;
                frame.fill(
                    &Path::rounded_rectangle(Point::new(bx, by + 2.5), Size::new(bsz, bsz), 9.0.into()),
                    c.line_shadow,
                );
                frame.fill(
                    &Path::rounded_rectangle(Point::new(bx, by), Size::new(bsz, bsz), 9.0.into()),
                    c.line,
                );
                frame.fill(
                    &Path::rounded_rectangle(Point::new(bx + 1.8, by + 1.8), Size::new(bsz - 3.6, bsz - 3.6), 7.5.into()),
                    c.ring_white,
                );
                frame.fill(
                    &Path::rounded_rectangle(Point::new(bx + 3.4, by + 3.4), Size::new(bsz - 6.8, bsz - 6.8), 6.0.into()),
                    if is_err { c.coral } else { c.chip_fill },
                );
                frame.fill_text(canvas::Text {
                    content: badge_txt.into(),
                    position: Point::new(bx + bsz * 0.5, by + bsz * 0.5),
                    color: if is_err { c.on_accent } else { c.accent_mint },
                    size: 16.5.into(),
                    font: if is_err { BOLD_FONT } else { MS_FONT },
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            } else {
                let readout = if let Some(v) = self.target_value {
                    format!("{v}%")
                } else {
                    "OK".to_string()
                };
                let sz = 29.0;
                let stamp = |f: &mut canvas::Frame, cx: f32, cy: f32, rad: f32, steps: usize, col: Color| {
                    for i in 0..steps {
                        let a = (i as f32) * std::f32::consts::TAU / (steps as f32);
                        f.fill_text(canvas::Text {
                            content: readout.clone(),
                            position: Point::new(cx + a.cos() * rad, cy + a.sin() * rad),
                            color: col,
                            size: sz.into(),
                            font: BOLD_FONT,
                            align_x: iced::alignment::Horizontal::Right.into(),
                            align_y: iced::alignment::Vertical::Center,
                            ..Default::default()
                        });
                    }
                };
                stamp(frame, rx + 1.8, ry + 2.5, 4.4, 8, c.line);
                stamp(frame, rx, ry, 4.4, 12, c.line);
                stamp(frame, rx, ry, 2.0, 10, c.ring_white);
                frame.fill_text(canvas::Text {
                    content: readout,
                    position: Point::new(rx, ry),
                    color: c.number_fill,
                    size: sz.into(),
                    font: BOLD_FONT,
                    align_x: iced::alignment::Horizontal::Right.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            }

            // 6. 10 slanted parallelogram segments (only shown for numeric/mute OSDs!)
            if !is_status {
                draw_slanted_segments(
                    frame,
                    Rectangle::new(Point::new(fx + 10.0, fy + fh - 21.0), Size::new(fw - 20.0, 13.0)),
                    (self.shown_value / 100.0).clamp(0.0, 1.0),
                    if self.muted {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.40)
                    } else {
                        c.ring_white
                    },
                    c.line,
                );
            }
        });
        vec![geom]
    }
}

fn draw_slanted_segments(
    frame: &mut canvas::Frame,
    rect: Rectangle,
    fill_val: f32,
    lit_col: Color,
    border_col: Color,
) {
    let segs = 10usize;
    let gap = 5.0;
    let skew = 4.5;
    let seg_w = (rect.width - gap * ((segs - 1) as f32) - skew) / (segs as f32);
    for i in 0..segs {
        let sx = rect.x + (i as f32) * (seg_w + gap);
        let seg_start = (i as f32) / (segs as f32);
        let seg_end = ((i + 1) as f32) / (segs as f32);
        let frac = ((fill_val - seg_start) / (seg_end - seg_start)).clamp(0.0, 1.0);
        let slot = slanted_poly(sx, rect.y, seg_w, rect.height, skew);
        frame.fill(&slot, Color::from_rgba(border_col.r, border_col.g, border_col.b, 0.20));
        if frac > 0.01 {
            let lit = slanted_poly(sx, rect.y, seg_w * frac, rect.height, skew);
            frame.fill(&lit, lit_col);
            frame.stroke(&lit, Stroke::default().with_color(border_col).with_width(1.6));
        }
    }
}

pub fn view_osd<'a, M>(
    palette: &ThemePalette,
    osd: &'a OsdState,
    cache: &'a canvas::Cache,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    Canvas::new(OsdSekaiCanvas {
        title: &osd.title,
        target_value: osd.target_value,
        shown_value: osd.shown_value,
        muted: osd.muted,
        y_offset: osd.y_offset,
        pulse: osd.pulse,
        c: SekaiPalette::from_theme(palette),
        cache,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

// ---------------------------------------------------------------------------
// Authentic SekaiPop Pill (Pill.qml: clean matte fill/gradient, thick white ring,
// 3px dark teal outline, 4px straight downward hard drop shadow — ZERO noisy dots!)
// ---------------------------------------------------------------------------

