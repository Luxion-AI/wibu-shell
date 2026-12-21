//! Audiophile interactive Canvas widgets for Now Playing:
//! - Seekable SekaiPop diamond media progress slider
//! - Interactive 10-band graphic/parametric EQ curve analyzer (drag, scroll, right-click reset)
//! - Preamp gain slider + audiophile curve presets + EasyEffects category filter

use crate::sekai::{SekaiPalette, mix_col};
use crate::spectrum::NUM_BARS;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::{Color, Element, Event, Length, Point, Rectangle, Size};
use wibu_proto::EqBand;

const BOLD_FONT: iced::Font = iced::Font {
    family: iced::font::Family::Name("Google Sans Flex"),
    weight: iced::font::Weight::ExtraBold,
    stretch: iced::font::Stretch::Normal,
    style: iced::font::Style::Normal,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqCurvePreset {
    Flat,
    Harman,
    VShape,
    Vocal,
    BassBoost,
    Warm,
}

impl EqCurvePreset {
    pub const ALL: [Self; 6] = [
        Self::Flat,
        Self::Harman,
        Self::VShape,
        Self::Vocal,
        Self::BassBoost,
        Self::Warm,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::Harman => "Harman",
            Self::VShape => "V-Shape",
            Self::Vocal => "Vocal",
            Self::BassBoost => "Bass+",
            Self::Warm => "Warm",
        }
    }

    pub const fn gains_and_preamp(self) -> ([f32; 10], f32) {
        match self {
            Self::Flat => ([0.0; 10], 0.0),
            Self::Harman => ([3.5, 2.5, 0.5, -0.5, 0.0, 0.5, 2.0, 2.5, 1.5, 0.5], -2.0),
            Self::VShape => ([4.5, 3.0, 1.0, -1.5, -2.0, -1.0, 1.0, 3.0, 4.0, 3.5], -2.5),
            Self::Vocal => ([-1.5, -1.0, 0.0, 1.5, 2.5, 3.5, 3.0, 1.5, 0.5, -0.5], -1.5),
            Self::BassBoost => ([6.0, 4.5, 2.5, 0.5, -0.5, 0.0, 0.5, 1.0, 1.5, 1.0], -3.5),
            Self::Warm => ([3.0, 2.5, 1.5, 1.0, 0.5, -0.5, -1.0, -1.5, -2.0, -2.5], -1.5),
        }
    }

    pub fn matches_bands(self, bands: &[EqBand], input_gain: f32) -> bool {
        if bands.len() < 10 {
            return false;
        }
        let (target_gains, target_pre) = self.gains_and_preamp();
        if (input_gain - target_pre).abs() > 0.25 {
            return false;
        }
        target_gains
            .iter()
            .zip(bands.iter())
            .all(|(&tg, b)| (b.gain - tg).abs() <= 0.18)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetCategory {
    All,
    Eq,
    Spatial,
    Music,
    Cinema,
}

impl PresetCategory {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Eq,
        Self::Spatial,
        Self::Music,
        Self::Cinema,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Eq => "EQ",
            Self::Spatial => "Spatial",
            Self::Music => "Music",
            Self::Cinema => "Cinema",
        }
    }

    pub fn matches(self, name: &str) -> bool {
        let low = name.to_ascii_lowercase();
        match self {
            Self::All => true,
            Self::Eq => [
                "eq", "bass", "loudness", "reference", "perfect", "warm", "hifi", "analog",
                "boost", "clarity", "rescue", "levelizer", "decibel", "transparency",
            ]
            .iter()
            .any(|k| low.contains(k)),
            Self::Spatial => [
                "atmos", "spatial", "surround", "hesuvi", "hrtf", "binaural", "holo",
                "crossfeed", "brir", "concert", "orchard", "aquila", "delta", "rice", "aurora",
                "sofa", "headphone",
            ]
            .iter()
            .any(|k| low.contains(k)),
            Self::Music => [
                "music", "hifi", "kpop", "rock", "lofi", "edm", "indie", "classical", "sony",
                "bose", "flora", "analog", "warmth",
            ]
            .iter()
            .any(|k| low.contains(k)),
            Self::Cinema => [
                "movie", "cinema", "film", "dialogue", "game", "tv", "docu", "atmos", "theater",
                "serie", "night",
            ]
            .iter()
            .any(|k| low.contains(k)),
        }
    }
}

pub fn fmt_freq_short(hz: f32) -> String {
    if hz >= 1000.0 {
        let k = hz / 1000.0;
        if (k - k.round()).abs() < 0.05 {
            format!("{}k", k.round() as u32)
        } else {
            format!("{k:.1}k")
        }
    } else {
        format!("{}", hz.round() as u32)
    }
}

// ---------------------------------------------------------------------------
// Interactive Seekable Diamond Progress Slider
// ---------------------------------------------------------------------------

struct SeekSliderProgram<'a, M> {
    fraction: f32,
    fill: Color,
    track: Color,
    outline: Color,
    on_seek: Box<dyn Fn(f32) -> M + 'a>,
}

#[derive(Default)]
struct SeekState {
    dragging: bool,
    hover_frac: Option<f32>,
}

impl<'a, M: Clone> canvas::Program<M> for SeekSliderProgram<'a, M> {
    type State = SeekState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let calc_frac = |p: Point| -> f32 {
            let track_w = (bounds.width - 14.0).max(1.0);
            ((p.x - 7.0) / track_w).clamp(0.0, 1.0)
        };
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(p) = cursor.position_in(bounds) {
                    let f = calc_frac(p);
                    state.hover_frac = Some(f);
                    if state.dragging {
                        return Some(canvas::Action::publish((self.on_seek)(f)).and_capture());
                    }
                    return Some(canvas::Action::request_redraw());
                } else if state.hover_frac.is_some() {
                    state.hover_frac = None;
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_in(bounds) {
                    state.dragging = true;
                    let f = calc_frac(p);
                    state.hover_frac = Some(f);
                    return Some(canvas::Action::publish((self.on_seek)(f)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging {
                    state.dragging = false;
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let cy = bounds.height * 0.5;
        let track_h = if state.hover_frac.is_some() || state.dragging {
            8.0
        } else {
            6.5
        };
        let track_w = (bounds.width - 14.0).max(10.0);
        let ox = 7.0;

        frame.fill(
            &Path::rounded_rectangle(
                Point::new(ox, cy - track_h * 0.5),
                Size::new(track_w, track_h),
                (track_h * 0.5).into(),
            ),
            self.track,
        );

        let f = self.fraction.clamp(0.0, 1.0);
        let fill_w = (track_w * f).max(track_h);
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(ox, cy - track_h * 0.5),
                Size::new(fill_w, track_h),
                (track_h * 0.5).into(),
            ),
            self.fill,
        );

        let kx = ox + track_w * f;
        let r = if state.dragging { 8.4 } else if state.hover_frac.is_some() { 7.8 } else { 7.0 };
        let diamond = |rad: f32| {
            Path::new(|b| {
                b.move_to(Point::new(kx, cy - rad));
                b.line_to(Point::new(kx + rad, cy));
                b.line_to(Point::new(kx, cy + rad));
                b.line_to(Point::new(kx - rad, cy));
                b.close();
            })
        };
        frame.fill(&diamond(r + 1.8), self.outline);
        frame.fill(&diamond(r + 0.5), Color::WHITE);
        frame.fill(&diamond(r - 1.2), self.fill);

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

pub fn interactive_seek_slider<'a, M: Clone + 'a>(
    fraction: f32,
    fill: Color,
    track: Color,
    outline: Color,
    on_seek: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    Canvas::new(SeekSliderProgram {
        fraction,
        fill,
        track,
        outline,
        on_seek: Box::new(on_seek),
    })
    .width(Length::Fill)
    .height(Length::Fixed(22.0))
    .into()
}

// ---------------------------------------------------------------------------
// Audiophile 10-Band Interactive Graphic EQ Canvas
// ---------------------------------------------------------------------------

struct EqGraphProgram<'a, M> {
    bands: Vec<EqBand>,
    bypassed: bool,
    spectrum: [f32; NUM_BARS],
    spectrum_peaks: [f32; NUM_BARS],
    c: SekaiPalette,
    on_band: Box<dyn Fn(usize, f32, bool) -> M + 'a>,
}

#[derive(Default)]
struct EqGraphState {
    dragging_band: Option<usize>,
    hovered_band: Option<usize>,
}

const PAD_L: f32 = 12.0;
const PAD_R: f32 = 28.0;
const PAD_T: f32 = 18.0;
const PAD_B: f32 = 24.0;

impl<'a, M> EqGraphProgram<'a, M> {
    fn plot_rect(&self, bounds: Rectangle) -> Rectangle {
        Rectangle::new(
            Point::new(PAD_L, PAD_T),
            Size::new(
                (bounds.width - PAD_L - PAD_R).max(40.0),
                (bounds.height - PAD_T - PAD_B).max(40.0),
            ),
        )
    }

    fn band_x(&self, plot: Rectangle, idx: usize, count: usize) -> f32 {
        let n = count.max(2) as f32;
        let step = plot.width / n;
        plot.x + step * (idx as f32 + 0.5)
    }

    fn gain_to_y(&self, plot: Rectangle, gain_db: f32) -> f32 {
        let norm = (12.0 - gain_db.clamp(-12.0, 12.0)) / 24.0;
        plot.y + norm * plot.height
    }

    fn y_to_gain(&self, plot: Rectangle, y: f32) -> f32 {
        let norm = ((y - plot.y) / plot.height).clamp(0.0, 1.0);
        let raw = 12.0 - norm * 24.0;
        (raw * 2.0).round() / 2.0 // crisp 0.5 dB audiophile steps
    }

    fn x_to_band(&self, plot: Rectangle, x: f32, count: usize) -> usize {
        if count <= 1 {
            return 0;
        }
        let step = plot.width / (count as f32);
        let idx = ((x - plot.x) / step).floor() as isize;
        idx.clamp(0, (count - 1) as isize) as usize
    }
}

impl<'a, M: Clone> canvas::Program<M> for EqGraphProgram<'a, M> {
    type State = EqGraphState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let count = self.bands.len().clamp(1, 10);
        let plot = self.plot_rect(bounds);

        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(p) = cursor.position_in(bounds) {
                    if let Some(bi) = state.dragging_band {
                        let g = self.y_to_gain(plot, p.y);
                        state.hovered_band = Some(bi);
                        return Some(canvas::Action::publish((self.on_band)(bi, g, false)).and_capture());
                    }
                    let bi = self.x_to_band(plot, p.x, count);
                    if state.hovered_band != Some(bi) {
                        state.hovered_band = Some(bi);
                        return Some(canvas::Action::request_redraw());
                    }
                } else if state.hovered_band.is_some() && state.dragging_band.is_none() {
                    state.hovered_band = None;
                    return Some(canvas::Action::request_redraw());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_in(bounds) {
                    let bi = self.x_to_band(plot, p.x, count);
                    let g = self.y_to_gain(plot, p.y);
                    state.dragging_band = Some(bi);
                    state.hovered_band = Some(bi);
                    return Some(canvas::Action::publish((self.on_band)(bi, g, false)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(bi) = state.dragging_band.take() {
                    let g = cursor
                        .position_in(bounds)
                        .map(|p| self.y_to_gain(plot, p.y))
                        .unwrap_or_else(|| self.bands.get(bi).map(|b| b.gain).unwrap_or(0.0));
                    return Some(canvas::Action::publish((self.on_band)(bi, g, true)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                // Right-click any band resets it cleanly to 0.0 dB!
                if let Some(p) = cursor.position_in(bounds) {
                    let bi = self.x_to_band(plot, p.x, count);
                    return Some(canvas::Action::publish((self.on_band)(bi, 0.0, true)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if let Some(p) = cursor.position_in(bounds) {
                    let bi = self.x_to_band(plot, p.x, count);
                    let cur = self.bands.get(bi).map(|b| b.gain).unwrap_or(0.0);
                    let step = match *delta {
                        mouse::ScrollDelta::Lines { y, .. } => {
                            if y > 0.0 { 0.5 } else { -0.5 }
                        }
                        mouse::ScrollDelta::Pixels { y, .. } => {
                            if y > 0.0 { 0.5 } else { -0.5 }
                        }
                    };
                    let next = ((cur + step).clamp(-12.0, 12.0) * 2.0).round() / 2.0;
                    return Some(canvas::Action::publish((self.on_band)(bi, next, true)).and_capture());
                }
                None
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let c = self.c;
        let plot = self.plot_rect(bounds);
        let count = self.bands.len().clamp(1, 10);

        // 1. Dark recessed enamel deck with crisp border
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 15.0.into()),
            c.chip_fill,
        );
        frame.stroke(
            &Path::rounded_rectangle(
                Point::new(1.0, 1.0),
                Size::new(bounds.width - 2.0, bounds.height - 2.0),
                14.0.into(),
            ),
            Stroke::default()
                .with_color(Color { a: 0.45, ..c.surface_divider })
                .with_width(1.4),
        );

        // 2. Horizontal dB reference grid (+12, +6, 0, -6, -12)
        for &(db, lbl, zero) in &[
            (12.0_f32, "+12", false),
            (6.0, "+6", false),
            (0.0, "0", true),
            (-6.0, "-6", false),
            (-12.0, "-12", false),
        ] {
            let y = self.gain_to_y(plot, db);
            let line = Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y));
            frame.stroke(
                &line,
                Stroke::default()
                    .with_color(if zero {
                        Color { a: 0.48, ..c.ring_white }
                    } else {
                        Color { a: 0.16, ..c.surface_divider }
                    })
                    .with_width(if zero { 1.3 } else { 1.0 }),
            );
            frame.fill_text(canvas::Text {
                content: lbl.to_string(),
                position: Point::new(plot.x + plot.width + 13.0, y),
                color: if zero { c.ink } else { c.ink_sub },
                size: 8.8.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }

        let zero_y = self.gain_to_y(plot, 0.0);
        let active_accent = if self.bypassed { c.lavender } else { c.accent_mint };
        let cut_accent = if self.bypassed { c.lavender } else { c.pink };

        // 2b. FabFilter Pro-Q 3 style silky glowing Live RTA Spectrum Wave behind the 10-Band EQ curve!
        let max_spec = self.spectrum.iter().copied().fold(0.0_f32, f32::max);
        let max_peak = self.spectrum_peaks.iter().copied().fold(0.0_f32, f32::max);
        if max_spec > 0.01 || max_peak > 0.01 {
            let n_spec = self.spectrum.len();
            let base_y = plot.y + plot.height;
            let amp_h = plot.height * 0.88;
            let mut spec_ctrl = Vec::with_capacity(n_spec);
            let mut peak_ctrl = Vec::with_capacity(n_spec);
            for i in 0..n_spec {
                let frac = (i as f32) / ((n_spec - 1).max(1) as f32);
                let sx = plot.x + frac * plot.width;
                let sy = (base_y - self.spectrum[i].clamp(0.0, 1.0) * amp_h)
                    .clamp(plot.y + 3.0, base_y);
                let py = (base_y - self.spectrum_peaks[i].clamp(0.0, 1.0) * amp_h)
                    .clamp(plot.y + 2.0, base_y);
                spec_ctrl.push(Point::new(sx, sy));
                peak_ctrl.push(Point::new(sx, py));
            }

            let sample_catmull = |ctrl: &[Point]| -> Vec<Point> {
                let mut out = Vec::with_capacity(ctrl.len() * 4);
                for i in 0..ctrl.len() - 1 {
                    let p0 = if i == 0 { ctrl[0] } else { ctrl[i - 1] };
                    let p1 = ctrl[i];
                    let p2 = ctrl[i + 1];
                    let p3 = if i + 2 < ctrl.len() {
                        ctrl[i + 2]
                    } else {
                        ctrl[ctrl.len() - 1]
                    };
                    for s in 0..=4 {
                        if i > 0 && s == 0 {
                            continue;
                        }
                        let t = s as f32 / 4.0;
                        let t2 = t * t;
                        let t3 = t2 * t;
                        let x = 0.5
                            * ((2.0 * p1.x)
                                + (-p0.x + p2.x) * t
                                + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                                + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
                        let y = 0.5
                            * ((2.0 * p1.y)
                                + (-p0.y + p2.y) * t
                                + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                                + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
                        out.push(Point::new(
                            x.clamp(plot.x, plot.x + plot.width),
                            y.clamp(plot.y + 2.0, base_y),
                        ));
                    }
                }
                out
            };

            let wave_pts = sample_catmull(&spec_ctrl);
            let peak_pts = sample_catmull(&peak_ctrl);

            if wave_pts.len() >= 2 {
                // Silky vertical gradient fill under the RTA wave (Pro-Q 3 translucent glow)
                let fill_poly = Path::new(|b| {
                    b.move_to(Point::new(plot.x, base_y));
                    for pt in &wave_pts {
                        b.line_to(*pt);
                    }
                    b.line_to(Point::new(plot.x + plot.width, base_y));
                    b.close();
                });
                let rta_hi = mix_col(active_accent, c.accent_cyan, 0.35);
                let rta_mid = mix_col(c.accent_cyan, c.lavender, 0.45);
                let fill_grad = canvas::Gradient::Linear(
                    canvas::gradient::Linear::new(
                        Point::new(0.0, plot.y + plot.height * 0.12),
                        Point::new(0.0, base_y),
                    )
                    .add_stop(
                        0.0,
                        Color {
                            a: if self.bypassed { 0.14 } else { 0.36 },
                            ..rta_hi
                        },
                    )
                    .add_stop(
                        0.55,
                        Color {
                            a: if self.bypassed { 0.06 } else { 0.15 },
                            ..rta_mid
                        },
                    )
                    .add_stop(
                        1.0,
                        Color {
                            a: 0.02,
                            ..rta_mid
                        },
                    ),
                );
                frame.fill(&fill_poly, fill_grad);

                // Luminous outer bloom + razor-sharp crest trace
                let wave_path = Path::new(|b| {
                    b.move_to(wave_pts[0]);
                    for pt in &wave_pts[1..] {
                        b.line_to(*pt);
                    }
                });
                frame.stroke(
                    &wave_path,
                    Stroke::default()
                        .with_color(Color {
                            a: if self.bypassed { 0.08 } else { 0.22 },
                            ..rta_hi
                        })
                        .with_width(4.2),
                );
                frame.stroke(
                    &wave_path,
                    Stroke::default()
                        .with_color(Color {
                            a: if self.bypassed { 0.26 } else { 0.72 },
                            ..mix_col(rta_hi, c.ring_white, 0.30)
                        })
                        .with_width(1.5),
                );
            }

            // Delicate floating peak-hold memory curve
            if peak_pts.len() >= 2 && max_peak > 0.03 {
                let peak_path = Path::new(|b| {
                    b.move_to(peak_pts[0]);
                    for pt in &peak_pts[1..] {
                        b.line_to(*pt);
                    }
                });
                frame.stroke(
                    &peak_path,
                    Stroke::default()
                        .with_color(Color {
                            a: if self.bypassed { 0.14 } else { 0.34 },
                            ..mix_col(c.ring_white, c.pink, 0.35)
                        })
                        .with_width(1.0),
                );
            }
        }

        // 3. Collect node coordinates + vertical frequency rails & glow bars
        let mut pts = Vec::with_capacity(count);
        for i in 0..count {
            let b = &self.bands[i];
            let x = self.band_x(plot, i, count);
            let y = self.gain_to_y(plot, b.gain);
            pts.push(Point::new(x, y));

            let active = state.dragging_band == Some(i) || state.hovered_band == Some(i);
            // Recessed vertical slot rail
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x - 2.5, plot.y),
                    Size::new(5.0, plot.height),
                    2.5.into(),
                ),
                Color {
                    a: if active { 0.40 } else { 0.20 },
                    ..c.surface_divider
                },
            );

            // Colored gain bar from 0 dB to value
            let bar_top = y.min(zero_y);
            let bar_h = (y - zero_y).abs();
            if bar_h > 0.8 {
                let col = if b.gain >= 0.0 { active_accent } else { cut_accent };
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(x - 3.2, bar_top),
                        Size::new(6.4, bar_h),
                        3.2.into(),
                    ),
                    Color {
                        a: if self.bypassed { 0.45 } else { 0.82 },
                        ..col
                    },
                );
            }

            // Bottom frequency label
            frame.fill_text(canvas::Text {
                content: fmt_freq_short(b.freq),
                position: Point::new(x, bounds.height - 11.0),
                color: if active { c.ring_white } else { c.ink_sub },
                size: 9.0.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }

        // 4. Smooth Catmull-Rom response spline + translucent area fill toward 0 dB
        if pts.len() >= 2 {
            let mut spline_pts: Vec<Point> = Vec::with_capacity(pts.len() * 8);
            for i in 0..pts.len() - 1 {
                let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
                let p1 = pts[i];
                let p2 = pts[i + 1];
                let p3 = if i + 2 < pts.len() { pts[i + 2] } else { pts[pts.len() - 1] };
                let steps = 8usize;
                for s in 0..=steps {
                    if i > 0 && s == 0 {
                        continue;
                    }
                    let t = s as f32 / steps as f32;
                    let t2 = t * t;
                    let t3 = t2 * t;
                    let x = 0.5
                        * ((2.0 * p1.x)
                            + (-p0.x + p2.x) * t
                            + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                            + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
                    let y = 0.5
                        * ((2.0 * p1.y)
                            + (-p0.y + p2.y) * t
                            + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                            + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
                    spline_pts.push(Point::new(
                        x.clamp(plot.x, plot.x + plot.width),
                        y.clamp(plot.y, plot.y + plot.height),
                    ));
                }
            }

            if let Some(&first) = spline_pts.first()
                && let Some(&last) = spline_pts.last()
            {
                let area = Path::new(|b| {
                    b.move_to(Point::new(first.x, zero_y));
                    for &pt in &spline_pts {
                        b.line_to(pt);
                    }
                    b.line_to(Point::new(last.x, zero_y));
                    b.close();
                });
                frame.fill(
                    &area,
                    Color {
                        a: if self.bypassed { 0.10 } else { 0.18 },
                        ..active_accent
                    },
                );

                let curve = Path::new(|b| {
                    b.move_to(first);
                    for &pt in &spline_pts[1..] {
                        b.line_to(pt);
                    }
                });
                frame.stroke(
                    &curve,
                    Stroke::default()
                        .with_color(Color { a: 0.92, ..active_accent })
                        .with_width(2.4),
                );
            }
        }

        // 5. Double-outlined tactile frequency handle knobs
        for (i, pt) in pts.iter().enumerate() {
            let active = state.dragging_band == Some(i) || state.hovered_band == Some(i);
            let r = if state.dragging_band == Some(i) {
                7.2
            } else if active {
                6.4
            } else {
                5.0
            };
            let g = self.bands[i].gain;
            let fill_col = if g >= 0.0 { active_accent } else { cut_accent };
            frame.fill(&Path::circle(*pt, r + 1.8), c.line);
            frame.fill(&Path::circle(*pt, r + 0.5), c.ring_white);
            frame.fill(&Path::circle(*pt, (r - 1.3).max(2.0)), fill_col);
        }

        // 6. Floating dB readout pill on active/hovered band
        if let Some(bi) = state.dragging_band.or(state.hovered_band)
            && let Some(b) = self.bands.get(bi)
        {
            let tag = format!("{}Hz {:+.1}dB", fmt_freq_short(b.freq), b.gain);
            let px = (pts[bi].x - 42.0).clamp(plot.x, plot.x + plot.width - 84.0);
            let py = 2.0;
            frame.fill(
                &Path::rounded_rectangle(Point::new(px, py), Size::new(84.0, 15.0), 7.0.into()),
                c.line,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(px + 1.2, py + 1.2),
                    Size::new(81.6, 12.6),
                    6.0.into(),
                ),
                mix_col(c.surface, active_accent, 0.25),
            );
            frame.fill_text(canvas::Text {
                content: tag,
                position: Point::new(px + 42.0, py + 7.5),
                color: c.ring_white,
                size: 8.8.into(),
                font: BOLD_FONT,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging_band.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

pub fn eq_graph_widget<'a, M: Clone + 'a>(
    bands: Vec<EqBand>,
    bypassed: bool,
    spectrum: [f32; NUM_BARS],
    spectrum_peaks: [f32; NUM_BARS],
    c: SekaiPalette,
    on_band: impl Fn(usize, f32, bool) -> M + 'a,
) -> Element<'a, M> {
    eq_graph_widget_sized(bands, bypassed, spectrum, spectrum_peaks, c, 144.0, on_band)
}

pub fn eq_graph_widget_sized<'a, M: Clone + 'a>(
    bands: Vec<EqBand>,
    bypassed: bool,
    spectrum: [f32; NUM_BARS],
    spectrum_peaks: [f32; NUM_BARS],
    c: SekaiPalette,
    height: f32,
    on_band: impl Fn(usize, f32, bool) -> M + 'a,
) -> Element<'a, M> {
    Canvas::new(EqGraphProgram {
        bands,
        bypassed,
        spectrum,
        spectrum_peaks,
        c,
        on_band: Box::new(on_band),
    })
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .into()
}

// ---------------------------------------------------------------------------
// Preamp Gain Slider (-6 dB .. +6 dB)
// ---------------------------------------------------------------------------

struct PreampProgram<'a, M> {
    gain_db: f32,
    c: SekaiPalette,
    on_change: Box<dyn Fn(f32, bool) -> M + 'a>,
}

#[derive(Default)]
struct PreampState {
    dragging: bool,
}

impl<'a, M: Clone> canvas::Program<M> for PreampProgram<'a, M> {
    type State = PreampState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let to_db = |x: f32| -> f32 {
            let w = (bounds.width - 14.0).max(1.0);
            let frac = ((x - 7.0) / w).clamp(0.0, 1.0);
            let raw = -6.0 + frac * 12.0;
            (raw * 2.0).round() / 2.0
        };
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {
                if let Some(p) = cursor.position_in(bounds) {
                    return Some(canvas::Action::publish((self.on_change)(to_db(p.x), false)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_in(bounds) {
                    state.dragging = true;
                    return Some(canvas::Action::publish((self.on_change)(to_db(p.x), false)).and_capture());
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                let db = cursor
                    .position_in(bounds)
                    .map(|p| to_db(p.x))
                    .unwrap_or(self.gain_db);
                Some(canvas::Action::publish((self.on_change)(db, true)).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if cursor.position_in(bounds).is_some() {
                    return Some(canvas::Action::publish((self.on_change)(0.0, true)).and_capture());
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
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let c = self.c;
        let cy = bounds.height * 0.5;
        let ox = 7.0;
        let tw = (bounds.width - 14.0).max(10.0);

        frame.fill(
            &Path::rounded_rectangle(Point::new(ox, cy - 3.0), Size::new(tw, 6.0), 3.0.into()),
            c.surface_hover,
        );
        // Center 0 dB tick
        let mid_x = ox + tw * 0.5;
        frame.fill(
            &Path::rectangle(Point::new(mid_x - 1.0, cy - 6.0), Size::new(2.0, 12.0)),
            Color { a: 0.45, ..c.ring_white },
        );

        let frac = ((self.gain_db.clamp(-6.0, 6.0) + 6.0) / 12.0).clamp(0.0, 1.0);
        let kx = ox + tw * frac;
        let f_start = kx.min(mid_x);
        let f_w = (kx - mid_x).abs();
        let col = if self.gain_db >= 0.0 { c.accent_mint } else { c.pink };
        if f_w > 0.5 {
            frame.fill(
                &Path::rounded_rectangle(Point::new(f_start, cy - 3.0), Size::new(f_w, 6.0), 3.0.into()),
                col,
            );
        }

        let r = 6.2;
        let d = |rad: f32| {
            Path::new(|b| {
                b.move_to(Point::new(kx, cy - rad));
                b.line_to(Point::new(kx + rad, cy));
                b.line_to(Point::new(kx, cy + rad));
                b.line_to(Point::new(kx - rad, cy));
                b.close();
            })
        };
        frame.fill(&d(r + 1.5), c.line);
        frame.fill(&d(r + 0.4), c.ring_white);
        frame.fill(&d(r - 1.1), col);

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

pub fn preamp_slider<'a, M: Clone + 'a>(
    gain_db: f32,
    c: SekaiPalette,
    on_change: impl Fn(f32, bool) -> M + 'a,
) -> Element<'a, M> {
    Canvas::new(PreampProgram {
        gain_db,
        c,
        on_change: Box::new(on_change),
    })
    .width(Length::Fill)
    .height(Length::Fixed(18.0))
    .into()
}
