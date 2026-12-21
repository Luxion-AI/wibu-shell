use crate::launcher::LauncherFilter;
use crate::omni::{OmniBanner, OmniItem};
use crate::theme::hex_rgb;
use cosmic_text::{Align, Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};
use image::imageops::FilterType;
use resvg::usvg;
use std::collections::HashMap;
use std::fs;
use tiny_skia::{
    Color, FillRule, LineCap, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Stroke,
    Transform,
};
use wibu_proto::{AppEntry, AppKind, ThemePalette};

pub const SCREEN_W: u32 = 654;
pub const SCREEN_H: u32 = 1214;

const GRID_X: f32 = 34.0;
const GRID_W: f32 = 586.0;
const COLS: usize = 4;
const CELL_W: f32 = GRID_W / (COLS as f32);
const CELL_H: f32 = 152.0;
pub const OMNI_ROW_H: f32 = 82.0;
const ICON_SIZE: u32 = 72;
const VIEWPORT_BOTTOM: f32 = 1178.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhoneHit {
    None,
    SearchBox,
    FilterWeb,
    FilterNiri,
    ClearSearch,
    OmniBanner,
    OmniRow(usize),
    AppTile(usize),
}

pub struct ScreenRenderArgs<'a> {
    pub apps: &'a [&'a AppEntry],
    pub omni_mode: bool,
    pub omni_banner: Option<&'a OmniBanner>,
    pub omni_items: &'a [OmniItem],
    pub query: &'a str,
    pub filter: LauncherFilter,
    pub selected_idx: usize,
    pub hover_idx: Option<usize>,
    pub key_nav: bool,
    pub scroll_y: f32,
    pub clock_hm: &'a str,
    pub date_str: &'a str,
    pub down_bps: u64,
    pub up_bps: u64,
    pub palette: &'a ThemePalette,
}

pub struct PhoneScreenRenderer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    icons: HashMap<String, Option<Pixmap>>,
}

impl Default for PhoneScreenRenderer {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn init_font_system() -> FontSystem {
    let mut db = cosmic_text::fontdb::Database::new();
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let fast_fonts = [
        home.join(".local/share/fonts/wibu-google-sans-flex/GoogleSansFlex-VariableFont_GRAD,ROND,opsz,slnt,wdth,wght.ttf"),
        std::path::PathBuf::from("/usr/share/fonts/TTF/MaterialSymbolsRounded[FILL,GRAD,opsz,wght].ttf"),
        std::path::PathBuf::from("/usr/share/fonts/noto/NotoSans-Regular.ttf"),
        std::path::PathBuf::from("/usr/share/fonts/TTF/DejaVuSans.ttf"),
        std::path::PathBuf::from("/usr/share/fonts/TTF/DejaVuSans-Bold.ttf"),
    ];
    for path in fast_fonts {
        if path.is_file() {
            let _ = db.load_font_file(path);
        }
    }
    if db.is_empty() {
        FontSystem::new()
    } else {
        FontSystem::new_with_locale_and_db("en-US".to_string(), db)
    }
}

impl PhoneScreenRenderer {
    pub fn new() -> Self {
        Self {
            font_system: init_font_system(),
            swash_cache: SwashCache::new(),
            icons: HashMap::new(),
        }
    }

    pub fn prewarm_icons(&mut self, apps: &[AppEntry], limit: usize) {
        for app in apps.iter().take(limit) {
            let _ = self.get_or_load_icon(app);
        }
    }

    pub fn grid_top(has_banner: bool) -> f32 {
        if has_banner { 276.0 } else { 210.0 }
    }

    pub fn max_scroll(app_count: usize, has_banner: bool) -> f32 {
        let rows = app_count.div_ceil(COLS);
        let content_h = (rows as f32) * CELL_H;
        let viewport_h = VIEWPORT_BOTTOM - Self::grid_top(has_banner);
        (content_h - viewport_h).max(0.0)
    }

    pub fn max_scroll_omni(omni_count: usize, has_banner: bool) -> f32 {
        let content_h = (omni_count as f32) * OMNI_ROW_H;
        let viewport_h = VIEWPORT_BOTTOM - Self::grid_top(has_banner);
        (content_h - viewport_h).max(0.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn hit_test(
        apps: &[&AppEntry],
        omni_mode: bool,
        omni_count: usize,
        has_banner: bool,
        query: &str,
        scroll_y: f32,
        fx: f32,
        fy: f32,
    ) -> PhoneHit {
        let has_query = !query.is_empty();
        // Search pill area (x: 34..620, y: 122..190)
        if (34.0..=620.0).contains(&fx) && (122.0..=190.0).contains(&fy) {
            if !has_query {
                if (416.0..=508.0).contains(&fx) && (134.0..=178.0).contains(&fy) {
                    return PhoneHit::FilterWeb;
                }
                if (514.0..=606.0).contains(&fx) && (134.0..=178.0).contains(&fy) {
                    return PhoneHit::FilterNiri;
                }
            } else if (558.0..=608.0).contains(&fx) && (134.0..=178.0).contains(&fy) {
                return PhoneHit::ClearSearch;
            }
            return PhoneHit::SearchBox;
        }

        if has_banner && (34.0..=620.0).contains(&fx) && (204.0..=262.0).contains(&fy) {
            return PhoneHit::OmniBanner;
        }

        let top = Self::grid_top(has_banner);
        if (GRID_X..=GRID_X + GRID_W).contains(&fx) && (top..=VIEWPORT_BOTTOM).contains(&fy) {
            let local_y = (fy - top) + scroll_y;
            if local_y >= 0.0 {
                if omni_mode {
                    let row = (local_y / OMNI_ROW_H) as usize;
                    if row < omni_count {
                        return PhoneHit::OmniRow(row);
                    }
                } else {
                    let local_x = fx - GRID_X;
                    let col = (local_x / CELL_W) as usize;
                    let row = (local_y / CELL_H) as usize;
                    if col < COLS {
                        let idx = row * COLS + col;
                        if idx < apps.len() {
                            return PhoneHit::AppTile(idx);
                        }
                    }
                }
            }
        }
        PhoneHit::None
    }

    pub fn render(&mut self, args: ScreenRenderArgs<'_>) -> Vec<u8> {
        let ScreenRenderArgs {
            apps,
            omni_mode,
            omni_banner,
            omni_items,
            query,
            filter,
            selected_idx,
            hover_idx,
            key_nav,
            scroll_y,
            clock_hm,
            date_str,
            down_bps,
            up_bps,
            palette,
        } = args;
        let mut pixmap = Pixmap::new(SCREEN_W, SCREEN_H).expect("654x1214 pixmap");

        let is_light = palette.theme_mode == "light";
        let mint_col = color_from_hex(&palette.primary, (128, 213, 211), 255);
        let (surf_col, surf_var_col, card_bg, border_col, shadow_col, ink_tc, muted_tc, on_accent_tc) =
            if is_light {
                (
                    color_from_hex(&palette.light_surface, (245, 250, 248), 255),
                    color_from_hex(&palette.light_surface_var, (226, 240, 237), 255),
                    Color::WHITE,
                    color_from_hex(&palette.sticker_border, (0, 80, 79), 255),
                    color_from_hex(&palette.sticker_shadow, (0, 62, 61), 255),
                    text_color_from_hex(&palette.sticker_border, (0, 80, 79), 255),
                    text_color_from_hex(&palette.sticker_border, (0, 80, 79), 150),
                    text_color_from_hex(&palette.sticker_border, (0, 80, 79), 255),
                )
            } else {
                let (dr, dg, db) = hex_rgb(&palette.deep);
                let (sr, sg, sb) = hex_rgb(&palette.surface);
                let (wr, wg, wb) = hex_rgb(&palette.light_surface);
                let (mr, mg, mb) = hex_rgb(&palette.primary);
                (
                    Color::from_rgba8(dr.saturating_add(4), dg.saturating_add(14), db.saturating_add(16), 255),
                    Color::from_rgba8(sr.saturating_add(10), sg.saturating_add(24), sb.saturating_add(26), 255),
                    Color::from_rgba8(sr.saturating_add(6), sg.saturating_add(18), sb.saturating_add(20), 255),
                    Color::from_rgba8(mr, mg, mb, 165),
                    Color::from_rgba8(0, 0, 0, 145),
                    TextColor::rgba(wr, wg, wb, 255),
                    TextColor::rgba(wr, wg, wb, 165),
                    TextColor::rgba(dr, dg, db, 255),
                )
            };

        pixmap.fill(surf_col);

        // Top header: Left clock + date, Right live network down/up rates.
        // Center x=275..379, y=14..60 stays cleanly clear for the ROG camera lens.
        self.draw_text(
            &mut pixmap,
            clock_hm,
            56.0,
            34.0,
            190.0,
            30.0,
            24.0,
            26.0,
            true,
            Align::Left,
            ink_tc,
        );
        self.draw_text(
            &mut pixmap,
            date_str,
            56.0,
            63.0,
            210.0,
            26.0,
            18.5,
            22.0,
            false,
            Align::Left,
            ink_tc,
        );

        let down_label = format!("{} ↓", format_rate(down_bps));
        let up_label = format!("{} ↑", format_rate(up_bps));
        self.draw_text(
            &mut pixmap,
            &down_label,
            398.0,
            36.0,
            200.0,
            26.0,
            18.5,
            22.0,
            true,
            Align::Right,
            ink_tc,
        );
        self.draw_text(
            &mut pixmap,
            &up_label,
            398.0,
            62.0,
            200.0,
            26.0,
            18.0,
            22.0,
            false,
            Align::Right,
            ink_tc,
        );

        // Search pill + shadow
        fill_rounded_rect(&mut pixmap, 38.0, 126.0, 586.0, 68.0, 34.0, shadow_col);
        fill_rounded_rect(&mut pixmap, 34.0, 122.0, 586.0, 68.0, 34.0, card_bg);
        stroke_rounded_rect(&mut pixmap, 34.0, 122.0, 586.0, 68.0, 34.0, 2.4, border_col);

        // Magnifying glass vector glyph
        draw_search_icon(&mut pixmap, 64.0, 152.0, border_col);

        // Query / placeholder text
        let text_max_w = if query.is_empty() { 306.0 } else { 446.0 };
        if query.is_empty() {
            let placeholder = match filter {
                LauncherFilter::Web => "Web apps",
                LauncherFilter::Panel => "Niri panels",
                _ => "Search apps",
            };
            self.draw_text(
                &mut pixmap,
                placeholder,
                98.0,
                142.0,
                text_max_w,
                32.0,
                22.0,
                28.0,
                true,
                Align::Left,
                muted_tc,
            );
        } else {
            let shown = format!("{query}|");
            self.draw_text(
                &mut pixmap,
                &shown,
                98.0,
                142.0,
                text_max_w,
                32.0,
                22.0,
                28.0,
                true,
                Align::Left,
                ink_tc,
            );
        }

        // Inline Web / Niri chips (when empty) or Clear button (when typing)
        if query.is_empty() {
            self.draw_search_chip(
                &mut pixmap,
                416.0,
                136.0,
                90.0,
                40.0,
                "Web",
                filter == LauncherFilter::Web,
                mint_col,
                surf_var_col,
                border_col,
                if filter == LauncherFilter::Web { on_accent_tc } else { ink_tc },
            );
            self.draw_search_chip(
                &mut pixmap,
                514.0,
                136.0,
                90.0,
                40.0,
                "Niri",
                filter == LauncherFilter::Panel,
                mint_col,
                surf_var_col,
                border_col,
                if filter == LauncherFilter::Panel { on_accent_tc } else { ink_tc },
            );
        } else {
            self.draw_search_chip(
                &mut pixmap,
                560.0,
                136.0,
                44.0,
                40.0,
                "✕",
                false,
                mint_col,
                surf_var_col,
                border_col,
                ink_tc,
            );
        }

        // Inline Omni-Search answer / jump-to-window banner card (Calc, Unit, Hex, Translate, Window)
        if let Some(banner) = omni_banner {
            fill_rounded_rect(&mut pixmap, 38.0, 208.0, 586.0, 58.0, 22.0, shadow_col);
            fill_rounded_rect(&mut pixmap, 34.0, 204.0, 586.0, 58.0, 22.0, mint_col);
            stroke_rounded_rect(&mut pixmap, 34.0, 204.0, 586.0, 58.0, 22.0, 3.0, border_col);

            // Badge chip inside banner
            fill_rounded_rect(&mut pixmap, 46.0, 217.0, 82.0, 32.0, 12.0, border_col);
            self.draw_text(
                &mut pixmap,
                &compact_label(&banner.badge, 9),
                46.0,
                223.0,
                82.0,
                22.0,
                13.5,
                18.0,
                true,
                Align::Center,
                TextColor::rgba(255, 255, 255, 255),
            );

            let mut text_x = 138.0;
            if let Some((r, g, b)) = banner.swatch {
                let sw = Color::from_rgba8(r, g, b, 255);
                fill_rounded_rect(&mut pixmap, text_x, 217.0, 32.0, 32.0, 10.0, sw);
                stroke_rounded_rect(&mut pixmap, text_x, 217.0, 32.0, 32.0, 10.0, 2.5, border_col);
                text_x += 42.0;
            }
            let text_w = (512.0 - text_x).max(120.0);
            self.draw_text(
                &mut pixmap,
                &compact_label(&banner.text, 34),
                text_x,
                219.0,
                text_w,
                30.0,
                20.0,
                26.0,
                true,
                Align::Left,
                on_accent_tc,
            );
            self.draw_text(
                &mut pixmap,
                &banner.action_hint,
                516.0,
                221.0,
                88.0,
                26.0,
                15.0,
                22.0,
                true,
                Align::Right,
                on_accent_tc,
            );
        }

        // Clipped viewport below search/banner
        let grid_top = Self::grid_top(omni_banner.is_some());
        let mut clip_mask = Mask::new(SCREEN_W, SCREEN_H).expect("clip mask");
        let y0 = (grid_top.floor() as usize).min(SCREEN_H as usize);
        let y1 = (VIEWPORT_BOTTOM.ceil() as usize).min(SCREEN_H as usize);
        if y1 > y0 {
            let start = y0 * (SCREEN_W as usize);
            let end = y1 * (SCREEN_W as usize);
            clip_mask.data_mut()[start..end].fill(255);
        }

        // Prefix Omni-Search List Mode (`>`, `w:`, `c:`, `:`, `yt:`, `g:`, `aw:`, `gh:`, `tr:`)
        if omni_mode {
            if omni_items.is_empty() {
                self.draw_text(
                    &mut pixmap,
                    "Tidak ada hasil Omni-Search",
                    60.0,
                    grid_top + 100.0,
                    534.0,
                    36.0,
                    21.0,
                    28.0,
                    true,
                    Align::Center,
                    ink_tc,
                );
                self.draw_text(
                    &mut pixmap,
                    "Prefix: >cmd  w:win  c:clip  :kao  tr:teks  yt:/g:/aw:",
                    46.0,
                    grid_top + 144.0,
                    562.0,
                    30.0,
                    15.5,
                    22.0,
                    false,
                    Align::Center,
                    muted_tc,
                );
                return pixmap.take();
            }

            let start_row = (scroll_y / OMNI_ROW_H).floor().max(0.0) as usize;
            let visible_rows = ((VIEWPORT_BOTTOM - grid_top) / OMNI_ROW_H).ceil() as usize + 2;
            let end_idx = (start_row + visible_rows).min(omni_items.len());

            for (idx, item) in omni_items.iter().enumerate().take(end_idx).skip(start_row) {
                let ry = grid_top + (idx as f32) * OMNI_ROW_H - scroll_y;
                let lit = hover_idx == Some(idx) || idx == selected_idx;
                let card_fill = if lit { mint_col } else { card_bg };
                let row_title_tc = if lit { on_accent_tc } else { ink_tc };
                let row_sub_tc = if lit {
                    TextColor::rgba(on_accent_tc.r(), on_accent_tc.g(), on_accent_tc.b(), 195)
                } else {
                    muted_tc
                };
                fill_rounded_rect_masked(
                    &mut pixmap,
                    GRID_X + 4.0,
                    ry + 6.0,
                    GRID_W - 4.0,
                    OMNI_ROW_H - 12.0,
                    20.0,
                    shadow_col,
                    &clip_mask,
                );
                fill_rounded_rect_masked(
                    &mut pixmap,
                    GRID_X,
                    ry + 2.0,
                    GRID_W - 4.0,
                    OMNI_ROW_H - 12.0,
                    20.0,
                    card_fill,
                    &clip_mask,
                );
                stroke_rounded_rect_masked(
                    &mut pixmap,
                    GRID_X,
                    ry + 2.0,
                    GRID_W - 4.0,
                    OMNI_ROW_H - 12.0,
                    20.0,
                    if lit { 3.2 } else { 2.0 },
                    border_col,
                    &clip_mask,
                );

                // Badge pill
                let badge_bg = if lit { border_col } else { surf_var_col };
                let badge_fg = if lit {
                    TextColor::rgba(255, 255, 255, 255)
                } else {
                    ink_tc
                };
                fill_rounded_rect_masked(
                    &mut pixmap,
                    GRID_X + 14.0,
                    ry + 18.0,
                    72.0,
                    36.0,
                    12.0,
                    badge_bg,
                    &clip_mask,
                );
                self.draw_text_masked(
                    &mut pixmap,
                    &compact_label(&item.badge, 7),
                    GRID_X + 14.0,
                    ry + 26.0,
                    72.0,
                    22.0,
                    14.0,
                    18.0,
                    true,
                    Align::Center,
                    badge_fg,
                    Some(&clip_mask),
                );

                let mut tx = GRID_X + 98.0;
                if let Some((r, g, b)) = item.swatch {
                    let sw = Color::from_rgba8(r, g, b, 255);
                    fill_rounded_rect_masked(
                        &mut pixmap,
                        tx,
                        ry + 20.0,
                        32.0,
                        32.0,
                        10.0,
                        sw,
                        &clip_mask,
                    );
                    stroke_rounded_rect_masked(
                        &mut pixmap,
                        tx,
                        ry + 20.0,
                        32.0,
                        32.0,
                        10.0,
                        2.0,
                        border_col,
                        &clip_mask,
                    );
                    tx += 42.0;
                }
                let tw = (GRID_X + GRID_W - 18.0 - tx).max(160.0);
                self.draw_text_masked(
                    &mut pixmap,
                    &compact_label(&item.title, 44),
                    tx,
                    ry + 13.0,
                    tw,
                    26.0,
                    18.5,
                    22.0,
                    true,
                    Align::Left,
                    row_title_tc,
                    Some(&clip_mask),
                );
                self.draw_text_masked(
                    &mut pixmap,
                    &compact_label(&item.subtitle, 54),
                    tx,
                    ry + 41.0,
                    tw,
                    22.0,
                    14.0,
                    18.0,
                    false,
                    Align::Left,
                    row_sub_tc,
                    Some(&clip_mask),
                );
            }

            let max_scroll = Self::max_scroll_omni(omni_items.len(), omni_banner.is_some());
            if max_scroll > 1.0 {
                let vp_h = VIEWPORT_BOTTOM - grid_top;
                let total_h = vp_h + max_scroll;
                let thumb_h = (vp_h * (vp_h / total_h)).clamp(36.0, vp_h * 0.7);
                let frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
                let thumb_y = grid_top + frac * (vp_h - thumb_h);
                let track_col = color_from_hex(&palette.sticker_border, (0, 80, 79), 50);
                let thumb_col = color_from_hex(&palette.sticker_border, (0, 80, 79), 160);
                fill_rounded_rect(&mut pixmap, 632.0, grid_top, 5.0, vp_h, 2.5, track_col);
                fill_rounded_rect(&mut pixmap, 632.0, thumb_y, 5.0, thumb_h, 2.5, thumb_col);
            }
            return pixmap.take();
        }

        if apps.is_empty() {
            self.draw_text(
                &mut pixmap,
                "No matching apps",
                60.0,
                grid_top + 110.0,
                534.0,
                36.0,
                22.0,
                28.0,
                true,
                Align::Center,
                ink_tc,
            );
            self.draw_text(
                &mut pixmap,
                "Try another search or toggle Web / Niri",
                60.0,
                grid_top + 150.0,
                534.0,
                30.0,
                17.0,
                24.0,
                false,
                Align::Center,
                muted_tc,
            );
            return pixmap.take();
        }

        let start_row = (scroll_y / CELL_H).floor().max(0.0) as usize;
        let visible_rows = ((VIEWPORT_BOTTOM - grid_top) / CELL_H).ceil() as usize + 2;
        let start_idx = start_row * COLS;
        let end_idx = ((start_row + visible_rows) * COLS).min(apps.len());

        for (idx, &app) in apps.iter().enumerate().take(end_idx).skip(start_idx) {
            let col = idx % COLS;
            let row = idx / COLS;
            let tx = GRID_X + (col as f32) * CELL_W;
            let ty = grid_top + (row as f32) * CELL_H - scroll_y;
            let lit = hover_idx == Some(idx) || (key_nav && idx == selected_idx);

            if lit {
                fill_rounded_rect_masked(
                    &mut pixmap,
                    tx + 10.0,
                    ty + 8.0,
                    CELL_W - 16.0,
                    CELL_H - 10.0,
                    26.0,
                    shadow_col,
                    &clip_mask,
                );
                fill_rounded_rect_masked(
                    &mut pixmap,
                    tx + 6.0,
                    ty + 4.0,
                    CELL_W - 16.0,
                    CELL_H - 10.0,
                    26.0,
                    mint_col,
                    &clip_mask,
                );
                stroke_rounded_rect_masked(
                    &mut pixmap,
                    tx + 6.0,
                    ty + 4.0,
                    CELL_W - 16.0,
                    CELL_H - 10.0,
                    26.0,
                    3.2,
                    border_col,
                    &clip_mask,
                );
            }

            let icon_x = tx + (CELL_W - (ICON_SIZE as f32)) * 0.5;
            let icon_y = ty + 14.0;
            // Uniform subtle rounded backplate so tiny & boxed app icons align cohesively
            if !lit {
                let plate_col = if is_light {
                    Color::from_rgba8(0, 80, 79, 14)
                } else {
                    Color::from_rgba8(255, 255, 255, 18)
                };
                fill_rounded_rect_masked(
                    &mut pixmap,
                    icon_x - 8.0,
                    icon_y - 6.0,
                    (ICON_SIZE as f32) + 16.0,
                    (ICON_SIZE as f32) + 12.0,
                    20.0,
                    plate_col,
                    &clip_mask,
                );
            }

            let cached = self.get_or_load_icon(app).cloned();
            if let Some(icon_pm) = cached {
                let scale = if lit { 1.07 } else { 1.0 };
                let off = (ICON_SIZE as f32) * (1.0 - scale) * 0.5;
                let paint = PixmapPaint {
                    quality: tiny_skia::FilterQuality::Bilinear,
                    ..Default::default()
                };
                pixmap.draw_pixmap(
                    0,
                    0,
                    icon_pm.as_ref(),
                    &paint,
                    Transform::from_scale(scale, scale).post_translate(icon_x + off, icon_y + off),
                    Some(&clip_mask),
                );
            } else {
                self.draw_fallback_badge(
                    &mut pixmap,
                    app,
                    icon_x + 2.0,
                    icon_y + 2.0,
                    mint_col,
                    surf_var_col,
                    border_col,
                    ink_tc,
                    &clip_mask,
                );
            }

            let label = compact_label(&app.name, 22);
            self.draw_text_masked(
                &mut pixmap,
                &label,
                tx + 4.0,
                ty + 92.0,
                CELL_W - 8.0,
                50.0,
                14.0,
                17.5,
                true,
                Align::Center,
                if lit { on_accent_tc } else { ink_tc },
                Some(&clip_mask),
            );
        }

        // Scrollbar when scrollable
        let max_scroll = Self::max_scroll(apps.len(), omni_banner.is_some());
        if max_scroll > 1.0 {
            let vp_h = VIEWPORT_BOTTOM - grid_top;
            let total_h = vp_h + max_scroll;
            let thumb_h = (vp_h * (vp_h / total_h)).clamp(36.0, vp_h * 0.7);
            let frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
            let thumb_y = grid_top + frac * (vp_h - thumb_h);
            let track_col = color_from_hex(&palette.sticker_border, (0, 80, 79), 50);
            let thumb_col = color_from_hex(&palette.sticker_border, (0, 80, 79), 160);
            fill_rounded_rect(&mut pixmap, 632.0, grid_top, 5.0, vp_h, 2.5, track_col);
            fill_rounded_rect(&mut pixmap, 632.0, thumb_y, 5.0, thumb_h, 2.5, thumb_col);
        }

        pixmap.take()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_search_chip(
        &mut self,
        pixmap: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        mint_col: Color,
        surf_var_col: Color,
        border_col: Color,
        ink_tc: TextColor,
    ) {
        let fill = if active { mint_col } else { surf_var_col };
        fill_rounded_rect(pixmap, x, y, w, h, h * 0.5, fill);
        stroke_rounded_rect(
            pixmap,
            x,
            y,
            w,
            h,
            h * 0.5,
            if active { 2.5 } else { 1.8 },
            border_col,
        );
        self.draw_text(
            pixmap,
            label,
            x,
            y + 9.0,
            w,
            h - 8.0,
            16.5,
            20.0,
            true,
            Align::Center,
            ink_tc,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_fallback_badge(
        &mut self,
        pixmap: &mut Pixmap,
        app: &AppEntry,
        x: f32,
        y: f32,
        mint_col: Color,
        surf_var_col: Color,
        border_col: Color,
        ink_tc: TextColor,
        mask: &Mask,
    ) {
        let fill = match app.kind {
            AppKind::Desktop => surf_var_col,
            AppKind::Web => mint_col,
            AppKind::Panel => Color::from_rgba8(253, 230, 138, 255),
        };
        fill_rounded_rect_masked(pixmap, x, y, 68.0, 68.0, 20.0, fill, mask);
        stroke_rounded_rect_masked(pixmap, x, y, 68.0, 68.0, 20.0, 2.2, border_col, mask);
        let ch = app
            .name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .unwrap_or('W');
        self.draw_text_masked(
            pixmap,
            &ch.to_string(),
            x,
            y + 18.0,
            68.0,
            34.0,
            28.0,
            32.0,
            true,
            Align::Center,
            ink_tc,
            Some(mask),
        );
    }

    fn get_or_load_icon(&mut self, app: &AppEntry) -> Option<&Pixmap> {
        if !self.icons.contains_key(&app.id) {
            let loaded = app.icon_path.as_deref().and_then(load_icon_pixmap);
            self.icons.insert(app.id.clone(), loaded);
        }
        self.icons.get(&app.id).and_then(|opt| opt.as_ref())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        content: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        font_size: f32,
        line_h: f32,
        bold: bool,
        align: Align,
        color: TextColor,
    ) {
        self.draw_text_masked(
            pixmap, content, x, y, w, h, font_size, line_h, bold, align, color, None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_masked(
        &mut self,
        pixmap: &mut Pixmap,
        content: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        font_size: f32,
        line_h: f32,
        bold: bool,
        align: Align,
        color: TextColor,
        mask: Option<&Mask>,
    ) {
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_size, line_h));
        buffer.set_wrap(&mut self.font_system, Wrap::WordOrGlyph);
        buffer.set_size(&mut self.font_system, Some(w), Some(h));
        let attrs = Attrs::new()
            .family(Family::Name("Google Sans Flex"))
            .weight(if bold { Weight::BOLD } else { Weight::MEDIUM });
        buffer.set_text(
            &mut self.font_system,
            content,
            &attrs,
            Shaping::Advanced,
            Some(align),
        );
        buffer.shape_until_scroll(&mut self.font_system, false);

        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let ox = x.round() as i32;
        let oy = y.round() as i32;
        let max_x = (x + w).ceil() as i32;
        let max_y = (y + h).ceil() as i32;
        let mask_data = mask.map(|m| m.data());
        let data = pixmap.data_mut();

        buffer.draw(&mut self.font_system, &mut self.swash_cache, color, |gx, gy, _, _, c| {
            let px = ox + gx;
            let py = oy + gy;
            if px < 0 || py < 0 || px >= pw || py >= ph || px >= max_x || py >= max_y {
                return;
            }
            let a = c.a();
            if a == 0 {
                return;
            }
            let idx_pixel = (py as usize) * (pw as usize) + (px as usize);
            if let Some(m) = mask_data
                && m[idx_pixel] == 0
            {
                return;
            }
            blend_premul_pixel(&mut data[idx_pixel * 4..idx_pixel * 4 + 4], c.r(), c.g(), c.b(), a);
        });
    }
}

fn blend_premul_pixel(dst: &mut [u8], r: u8, g: u8, b: u8, a: u8) {
    let sa = a as u16;
    let inv = 255 - sa;
    let sr = ((r as u16 * sa) + 127) / 255;
    let sg = ((g as u16 * sa) + 127) / 255;
    let sb = ((b as u16 * sa) + 127) / 255;
    dst[0] = (sr + (dst[0] as u16 * inv + 127) / 255).min(255) as u8;
    dst[1] = (sg + (dst[1] as u16 * inv + 127) / 255).min(255) as u8;
    dst[2] = (sb + (dst[2] as u16 * inv + 127) / 255).min(255) as u8;
    dst[3] = (sa + (dst[3] as u16 * inv + 127) / 255).min(255) as u8;
}

fn load_icon_pixmap(path: &str) -> Option<Pixmap> {
    let low = path.to_ascii_lowercase();
    if low.ends_with(".svg") {
        let data = fs::read(path).ok()?;
        let opt = usvg::Options::default();
        let tree = usvg::Tree::from_data(&data, &opt).ok()?;
        let size = tree.size();
        if size.width() <= 0.0 || size.height() <= 0.0 {
            return None;
        }
        let scale = ((ICON_SIZE as f32) / size.width()).min((ICON_SIZE as f32) / size.height());
        let tx = ((ICON_SIZE as f32) - size.width() * scale) * 0.5;
        let ty = ((ICON_SIZE as f32) - size.height() * scale) * 0.5;
        let mut pm = Pixmap::new(ICON_SIZE, ICON_SIZE)?;
        let mut pm_mut = pm.as_mut();
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale).post_translate(tx, ty),
            &mut pm_mut,
        );
        return Some(pm);
    }

    let img = image::open(path).ok()?;
    let rgba = img.resize(ICON_SIZE, ICON_SIZE, FilterType::Triangle).to_rgba8();
    let mut pm = Pixmap::new(ICON_SIZE, ICON_SIZE)?;
    let ox = (ICON_SIZE.saturating_sub(rgba.width())) / 2;
    let oy = (ICON_SIZE.saturating_sub(rgba.height())) / 2;
    let dst = pm.data_mut();
    for (py, row) in rgba.rows().enumerate() {
        for (px, p) in row.enumerate() {
            let dx = ox + px as u32;
            let dy = oy + py as u32;
            if dx < ICON_SIZE && dy < ICON_SIZE {
                let off = ((dy * ICON_SIZE + dx) * 4) as usize;
                let a = p[3] as u16;
                dst[off] = ((p[0] as u16 * a + 127) / 255) as u8;
                dst[off + 1] = ((p[1] as u16 * a + 127) / 255) as u8;
                dst[off + 2] = ((p[2] as u16 * a + 127) / 255) as u8;
                dst[off + 3] = a as u8;
            }
        }
    }
    Some(pm)
}

pub(crate) fn color_from_hex(hex: &str, fallback: (u8, u8, u8), alpha: u8) -> Color {
    let (r, g, b) = if hex.trim_start_matches('#').len() >= 6 {
        hex_rgb(hex)
    } else {
        fallback
    };
    Color::from_rgba8(r, g, b, alpha)
}

pub(crate) fn text_color_from_hex(hex: &str, fallback: (u8, u8, u8), alpha: u8) -> TextColor {
    let (r, g, b) = if hex.trim_start_matches('#').len() >= 6 {
        hex_rgb(hex)
    } else {
        fallback
    };
    TextColor::rgba(r, g, b, alpha)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text_into(
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    pixmap: &mut Pixmap,
    content: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    font_size: f32,
    line_h: f32,
    bold: bool,
    align: Align,
    color: TextColor,
) {
    let mut buffer = Buffer::new(font_system, Metrics::new(font_size, line_h));
    buffer.set_wrap(font_system, Wrap::WordOrGlyph);
    buffer.set_size(font_system, Some(w), Some(h));
    let attrs = Attrs::new()
        .family(Family::Name("Google Sans Flex"))
        .weight(if bold { Weight::BOLD } else { Weight::MEDIUM });
    buffer.set_text(font_system, content, &attrs, Shaping::Advanced, Some(align));
    buffer.shape_until_scroll(font_system, false);

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let ox = x.round() as i32;
    let oy = y.round() as i32;
    let max_x = (x + w).ceil() as i32;
    let max_y = (y + h).ceil() as i32;
    let data = pixmap.data_mut();

    buffer.draw(font_system, swash_cache, color, |gx, gy, _, _, c| {
        let px = ox + gx;
        let py = oy + gy;
        if px < 0 || py < 0 || px >= pw || py >= ph || px >= max_x || py >= max_y {
            return;
        }
        let a = c.a();
        if a == 0 {
            return;
        }
        let idx_pixel = (py as usize) * (pw as usize) + (px as usize);
        blend_premul_pixel(&mut data[idx_pixel * 4..idx_pixel * 4 + 4], c.r(), c.g(), c.b(), a);
    });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_into(
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    pixmap: &mut Pixmap,
    glyph: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    font_size: f32,
    color: TextColor,
) {
    let mut buffer = Buffer::new(font_system, Metrics::new(font_size, font_size * 1.05));
    buffer.set_wrap(font_system, Wrap::None);
    buffer.set_size(font_system, Some(w), Some(h));
    let attrs = Attrs::new()
        .family(Family::Name("Material Symbols Rounded"))
        .weight(Weight::SEMIBOLD);
    buffer.set_text(font_system, glyph, &attrs, Shaping::Advanced, Some(Align::Center));
    buffer.shape_until_scroll(font_system, false);

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let ox = x.round() as i32;
    let oy = (y + (h - font_size) * 0.5).round() as i32;
    let max_x = (x + w).ceil() as i32;
    let max_y = (y + h).ceil() as i32;
    let data = pixmap.data_mut();

    buffer.draw(font_system, swash_cache, color, |gx, gy, _, _, c| {
        let px = ox + gx;
        let py = oy + gy;
        if px < 0 || py < 0 || px >= pw || py >= ph || px >= max_x || py >= max_y {
            return;
        }
        let a = c.a();
        if a == 0 {
            return;
        }
        let idx_pixel = (py as usize) * (pw as usize) + (px as usize);
        blend_premul_pixel(&mut data[idx_pixel * 4..idx_pixel * 4 + 4], c.r(), c.g(), c.b(), a);
    });
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}

pub(crate) fn fill_rounded_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
fn fill_rounded_rect_masked(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: Color,
    mask: &Mask,
) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), Some(mask));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stroke_rounded_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    width: f32,
    color: Color,
) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        ..Default::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
fn stroke_rounded_rect_masked(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    width: f32,
    color: Color,
    mask: &Mask,
) {
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        ..Default::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), Some(mask));
}

fn draw_search_icon(pixmap: &mut Pixmap, cx: f32, cy: f32, color: Color) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, 10.0);
    if let Some(circle) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 3.0,
            ..Default::default()
        };
        pixmap.stroke_path(&circle, &paint, &stroke, Transform::identity(), None);
    }
    let mut hpb = PathBuilder::new();
    hpb.move_to(cx + 7.2, cy + 7.2);
    hpb.line_to(cx + 14.5, cy + 14.5);
    if let Some(handle) = hpb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 3.2,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pixmap.stroke_path(&handle, &paint, &stroke, Transform::identity(), None);
    }
}

fn format_rate(bps: u64) -> String {
    if bps >= 1_048_576 {
        format!("{:.1} MB/s", (bps as f64) / 1_048_576.0)
    } else if bps >= 1024 {
        format!("{} KB/s", (bps + 512) / 1024)
    } else {
        format!("{bps} B/s")
    }
}

fn compact_label(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = chars.into_iter().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
