//! Crisp 654×1214 `tiny-skia` + `cosmic-text` renderer for WibuPhone OS 2.5.
//! Records exact `Vec<(HitRect, PocketHit)>` bounds during draw so every touch target
//! matches its rendered pixels 1:1 through the 2.5D GPU homography.

use crate::config::local_clock_formatted;
use crate::pocket_phone::{
    CARRIERS, HitRect, PhonePosePreset, PhonePosition, PhoneWallpaper, PocketApp, PocketData,
    PocketHit, PocketPhoneState, PocketScreen, SNAKE_COLS, SNAKE_ROWS, SettingsPage, SnakeDir,
    quick_replies_for,
};
use crate::sekai::skia::{
    SkiaSekai, draw_diamond, draw_sekai_card, draw_sekai_pill, draw_sekai_plate,
    draw_slanted_gauge, draw_sticker_text, to_text,
};
use crate::theme::hex_rgb;
use cosmic_text::{
    Align, Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache,
    Weight, Wrap,
};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point,
    SpreadMode, Stroke, Transform,
};
use wibu_proto::ThemePalette;

const W: u32 = 654;
const H: u32 = 1214;
const WF: f32 = W as f32;
const HF: f32 = H as f32;

#[derive(Clone, Copy)]
struct OsColors {
    dark: bool,
    bg: Color,
    card: Color,
    card_hi: Color,
    ink: Color,
    ink_sub: Color,
    accent: Color,
    accent2: Color,
    on_accent: Color,
    coral: Color,
    yellow: Color,
    green: Color,
    lavender: Color,
    skia: SkiaSekai,
}

impl OsColors {
    fn from_state(palette: &ThemePalette, dark: bool) -> Self {
        let d = hex_rgb(&palette.deep);
        let s = hex_rgb(&palette.surface);
        let sh = hex_rgb(&palette.surface_high);

        let mut themed = palette.clone();
        themed.theme_mode = if dark { "dark".into() } else { "light".into() };
        themed.is_dark = dark;
        let skia = SkiaSekai::from_theme(&themed);

        let from_tc = |tc: TextColor| Color::from_rgba8(tc.r(), tc.g(), tc.b(), tc.a());
        let accent = skia.accent_mint;
        let accent2 = skia.accent_alt;
        if dark {
            Self {
                dark: true,
                bg: mix_c(rgba(d.0, d.1, d.2, 255), rgba(8, 15, 16, 255), 0.55),
                card: skia.surface,
                card_hi: mix_c(rgba(sh.0, sh.1, sh.2, 248), accent, 0.14),
                ink: from_tc(skia.ink_text),
                ink_sub: from_tc(skia.ink_sub_text),
                accent,
                accent2,
                on_accent: from_tc(skia.on_accent_text),
                coral: skia.coral,
                yellow: skia.yellow,
                green: skia.green,
                lavender: skia.lavender,
                skia,
            }
        } else {
            Self {
                dark: false,
                bg: mix_c(rgba(s.0, s.1, s.2, 255), rgba(242, 247, 247, 255), 0.65),
                card: skia.surface,
                card_hi: skia.surface_hover,
                ink: from_tc(skia.ink_text),
                ink_sub: from_tc(skia.ink_sub_text),
                accent: skia.accent_cyan,
                accent2: skia.accent_alt,
                on_accent: from_tc(skia.on_accent_text),
                coral: skia.coral,
                yellow: skia.yellow,
                green: skia.green,
                lavender: skia.lavender,
                skia,
            }
        }
    }
}

pub fn render_pocket_screen(st: &mut PocketPhoneState, data: PocketData<'_>) -> Vec<u8> {
    st.hits.clear();
    let Some(mut pm) = Pixmap::new(W, H) else {
        return Vec::new();
    };
    let c = OsColors::from_state(data.palette, st.persist.dark_mode);
    let (clock_hm, date_str) = local_clock_formatted(true, false);

    // 1. Wallpaper / App Background
    draw_wallpaper(&mut pm, st.persist.wallpaper, data.palette, c.dark);

    // 2. Main Screen Content
    match st.screen {
        PocketScreen::Locked => draw_lock_screen(st, &mut pm, data, &clock_hm, &date_str, c),
        PocketScreen::Home => draw_home_screen(st, &mut pm, data, &clock_hm, &date_str, c),
        PocketScreen::Recents => draw_recents_screen(st, &mut pm, c),
        PocketScreen::App(app) => {
            // Clean opaque app canvas
            fill_rect(&mut pm, 0.0, 0.0, WF, HF, c.bg);
            match app {
                PocketApp::Settings => draw_app_settings(st, &mut pm, data, c),
                PocketApp::Chat => draw_app_chat(st, &mut pm, c),
                PocketApp::Dialer => draw_app_dialer(st, &mut pm, c),
                PocketApp::SekaiGram => draw_app_gram(st, &mut pm, c),
                PocketApp::Gacha => draw_app_gacha(st, &mut pm, c),
                PocketApp::Snake => draw_app_snake(st, &mut pm, c),
                PocketApp::Camera => draw_app_camera(st, &mut pm, c),
                PocketApp::Store => draw_app_store(st, &mut pm, c),
                PocketApp::Calculator => draw_app_calculator(st, &mut pm, c),
                PocketApp::Notes => draw_app_notes(st, &mut pm, c),
            }
        }
    }

    // 3. Bottom Navigation Gesture Bar (on Home, Apps, Recents)
    if st.screen != PocketScreen::Locked {
        draw_nav_bar(st, &mut pm, c);
    }

    // 4. Pull-down Quick Control Shade overlay (real laptop controls!)
    if st.shade_progress > 0.01 {
        draw_quick_shade(st, &mut pm, data, &date_str, c);
    }

    // 5. Status Bar + Punch-Hole Camera / Dynamic Island (always top-most!)
    draw_status_bar_and_island(st, &mut pm, data, &clock_hm, c);

    // 6. USSD Modal overlay (if open in Dialer)
    if let Some((ref title, ref body)) = st.ussd_modal.clone() {
        draw_ussd_modal(st, &mut pm, title, body, c);
    }

    // 7. Virtual Flashlight Top Halo & Virtual Brightness Dimmer
    if st.flashlight_on {
        fill_vgrad(
            &mut pm,
            0.0,
            0.0,
            WF,
            190.0,
            rgba(255, 250, 215, 130),
            rgba(255, 250, 215, 0),
        );
    }
    if st.persist.brightness < 0.99 {
        let dim = ((1.0 - st.persist.brightness).clamp(0.0, 0.65) * 255.0) as u8;
        fill_rect(&mut pm, 0.0, 0.0, WF, HF, rgba(0, 0, 0, dim));
    }

    // Convert tiny-skia premultiplied RGBA -> straight RGBA for PhoneScreenShader
    let mut out = pm.take();
    for px in out.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a > 0 && a < 255 {
            let inv = 255.0 / f32::from(a);
            px[0] = ((f32::from(px[0]) * inv).min(255.0)) as u8;
            px[1] = ((f32::from(px[1]) * inv).min(255.0)) as u8;
            px[2] = ((f32::from(px[2]) * inv).min(255.0)) as u8;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Wallpapers, Status Bar, Dynamic Island & Navigation Bar
// ---------------------------------------------------------------------------

fn draw_wallpaper(pm: &mut Pixmap, wp: PhoneWallpaper, palette: &ThemePalette, dark: bool) {
    let p = hex_rgb(&palette.primary);
    let t = hex_rgb(&palette.tertiary);
    let d = hex_rgb(&palette.deep);
    let (top, bot, dot_col) = match wp {
        PhoneWallpaper::DesktopSync => {
            if dark {
                (
                    mix_c(rgba(d.0, d.1, d.2, 255), rgba(p.0, p.1, p.2, 255), 0.22),
                    rgba(7, 16, 18, 255),
                    rgba(p.0, p.1, p.2, 34),
                )
            } else {
                (
                    mix_c(rgba(p.0, p.1, p.2, 255), rgba(248, 252, 252, 255), 0.58),
                    mix_c(rgba(t.0, t.1, t.2, 255), rgba(240, 246, 252, 255), 0.68),
                    rgba(10, 62, 62, 26),
                )
            }
        }
        PhoneWallpaper::SekaiMint => (
            rgba(18, 92, 92, 255),
            rgba(7, 26, 30, 255),
            rgba(148, 242, 232, 36),
        ),
        PhoneWallpaper::SakuraPop => (
            rgba(128, 46, 86, 255),
            rgba(26, 16, 40, 255),
            rgba(255, 186, 212, 38),
        ),
        PhoneWallpaper::CyberGrid => (
            rgba(12, 24, 58, 255),
            rgba(6, 12, 26, 255),
            rgba(92, 224, 255, 40),
        ),
        PhoneWallpaper::MidnightOled => (
            rgba(6, 10, 12, 255),
            rgba(2, 4, 6, 255),
            rgba(120, 218, 214, 22),
        ),
        PhoneWallpaper::MatrixDev => (
            rgba(4, 26, 14, 255),
            rgba(2, 10, 6, 255),
            rgba(72, 245, 138, 42),
        ),
    };

    fill_vgrad(pm, 0.0, 0.0, WF, HF, top, bot);

    // Subtle SekaiPop diagonal sheen bands
    let mut pb = PathBuilder::new();
    pb.move_to(120.0, 0.0);
    pb.line_to(280.0, 0.0);
    pb.line_to(80.0, HF);
    pb.line_to(-80.0, HF);
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(rgba(255, 255, 255, if dark { 10 } else { 32 }));
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    match wp {
        PhoneWallpaper::CyberGrid => {
            for i in 0..12 {
                let x = 28.0 + (i as f32) * 54.0;
                fill_rect(pm, x, 0.0, 1.5, HF, dot_col);
            }
            for j in 0..22 {
                let y = 40.0 + (j as f32) * 56.0;
                fill_rect(pm, 0.0, y, WF, 1.5, dot_col);
            }
        }
        PhoneWallpaper::MatrixDev => {
            for i in 0..16 {
                let x = 22.0 + (i as f32) * 40.0;
                let h = 160.0 + ((i * 73) % 420) as f32;
                let y = ((i * 197) % 700) as f32;
                fill_rounded_rect(pm, x, y, 4.0, h, 2.0, dot_col);
            }
        }
        _ => {
            // Clean halftone diamond/dot accents
            for row in 0..10 {
                for col in 0..7 {
                    let x = 44.0 + (col as f32) * 92.0 + if row % 2 == 1 { 46.0 } else { 0.0 };
                    let y = 110.0 + (row as f32) * 108.0;
                    fill_circle(pm, x, y, 3.2, dot_col);
                }
            }
        }
    }
}

fn draw_status_bar_and_island(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    data: PocketData<'_>,
    clock_hm: &str,
    c: OsColors,
) {
    // Hit area across the whole top bar to pull down Quick Shade
    st.hits
        .push((HitRect::new(0.0, 0.0, WF, 78.0), PocketHit::StatusBar));

    let txt_col = if st.screen == PocketScreen::App(PocketApp::Camera) || st.shade_progress > 0.3 {
        rgba(244, 250, 250, 255)
    } else if st.screen == PocketScreen::Home || st.screen == PocketScreen::Locked {
        if c.dark {
            rgba(244, 250, 250, 255)
        } else {
            rgba(12, 34, 36, 255)
        }
    } else {
        c.ink
    };

    if let Some(isl) = st.island.clone() {
        // Expanded Dynamic Island Pill (SekaiPop dark enamel + hard drop shadow + double ring!)
        let pill_x = 80.0;
        let pill_y = 14.0;
        let pill_w = WF - 160.0;
        let pill_h = 66.0;
        let acc = match isl.accent_kind {
            1 => c.yellow,
            2 => c.coral,
            3 => c.lavender,
            _ => c.accent,
        };
        fill_rounded_rect(pm, pill_x, pill_y + 4.0, pill_w, pill_h, 33.0, c.skia.line_shadow);
        fill_rounded_rect(pm, pill_x, pill_y, pill_w, pill_h, 33.0, c.skia.line);
        fill_rounded_rect(pm, pill_x + 2.2, pill_y + 2.2, pill_w - 4.4, pill_h - 4.4, 30.8, c.skia.ring_white);
        fill_rounded_rect(pm, pill_x + 4.2, pill_y + 4.2, pill_w - 8.4, pill_h - 8.4, 28.8, c.skia.chip_fill);
        fill_circle(pm, pill_x + 36.0, pill_y + 33.0, 21.0, acc);
        stroke_circle(pm, pill_x + 36.0, pill_y + 33.0, 21.0, 1.8, c.skia.ring_white);
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            isl.icon,
            pill_x + 16.0,
            pill_y + 16.0,
            40.0,
            34.0,
            24.0,
            rgba(8, 24, 26, 255),
        );
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            &trim_chars(&isl.title, 26),
            pill_x + 68.0,
            pill_y + 10.0,
            pill_w - 86.0,
            24.0,
            16.5,
            true,
            Align::Left,
            rgba(246, 252, 252, 255),
        );
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            &trim_chars(&isl.subtitle, 34),
            pill_x + 68.0,
            pill_y + 34.0,
            pill_w - 86.0,
            22.0,
            13.5,
            false,
            Align::Left,
            rgba(182, 212, 212, 235),
        );
        return;
    }

    // Left: Clock + Real Wi-Fi SSID / Airplane / Carrier
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        clock_hm,
        44.0,
        24.0,
        88.0,
        28.0,
        20.0,
        true,
        Align::Left,
        txt_col,
    );
    let carrier_lbl = if data.sysctl.airplane_on {
        "AIRPLANE".to_string()
    } else if !data.sysctl.wifi_ssid.is_empty() {
        trim_chars(&data.sysctl.wifi_ssid, 14)
    } else if st.persist.dev_mode {
        format!("{} · DEV", trim_chars(&st.persist.carrier, 10))
    } else if data.sysctl.wifi_enabled {
        "Wi-Fi Ready".to_string()
    } else {
        "Offline".to_string()
    };
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &carrier_lbl,
        128.0,
        27.0,
        170.0,
        22.0,
        13.5,
        true,
        Align::Left,
        with_alpha(txt_col, 195),
    );

    // Center: ROG Phone 9 Punch-Hole Camera lens + metallic gunmetal bezel ring
    fill_circle(pm, WF * 0.5, 36.0, 16.2, with_alpha(c.skia.ring_white, 64));
    fill_circle(pm, WF * 0.5, 36.0, 14.5, rgba(7, 11, 13, 255));
    stroke_circle(pm, WF * 0.5, 36.0, 14.5, 1.5, rgba(96, 128, 132, 160));
    fill_circle(pm, WF * 0.5, 36.0, 7.2, rgba(14, 38, 46, 255));
    fill_circle(pm, WF * 0.5 - 2.6, 33.2, 2.6, rgba(140, 232, 240, 210));

    // Right: Signal bars / Airplane + Wi-Fi + Real Laptop Battery % + Icon
    let mut rx = WF - 38.0;
    let bat = data.laptop.power_supply.battery_capacity.clamp(0, 100) as u8;
    let ac = data.laptop.power_supply.ac_online;
    let bat_col = if ac {
        c.green
    } else if bat <= 20 {
        c.coral
    } else {
        c.accent
    };
    let bat_w = 40.0;
    rx -= bat_w;
    fill_rounded_rect(pm, rx, 26.0, bat_w, 20.0, 6.0, with_alpha(txt_col, 28));
    stroke_rounded_rect(pm, rx, 26.0, bat_w, 20.0, 6.0, 1.8, with_alpha(txt_col, 195));
    fill_rounded_rect(pm, rx + bat_w + 1.0, 31.0, 3.0, 10.0, 1.5, with_alpha(txt_col, 195));
    let fill_w = ((bat_w - 6.0) * (f32::from(bat) / 100.0)).max(5.0);
    fill_rounded_rect(pm, rx + 3.0, 29.0, fill_w, 14.0, 3.5, bat_col);

    // Crisp battery percentage label beside the battery icon
    rx -= 52.0;
    let bat_lbl = if ac {
        format!("⚡{bat}%")
    } else {
        format!("{bat}%")
    };
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &bat_lbl,
        rx,
        26.0,
        48.0,
        22.0,
        14.0,
        true,
        Align::Right,
        txt_col,
    );

    // Real Wi-Fi icon
    rx -= 30.0;
    if data.sysctl.wifi_enabled && !data.sysctl.airplane_on {
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "\u{e63e}",
            rx,
            22.0,
            24.0,
            26.0,
            20.0,
            if !data.sysctl.wifi_ssid.is_empty() { txt_col } else { with_alpha(txt_col, 130) },
        );
    }

    // Real BT / DND / Airplane icon
    rx -= 28.0;
    if data.sysctl.airplane_on {
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "\u{e195}",
            rx,
            22.0,
            24.0,
            26.0,
            20.0,
            c.yellow,
        );
    } else if data.notifs.dnd {
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "\u{e7f6}",
            rx,
            22.0,
            24.0,
            26.0,
            19.0,
            c.coral,
        );
    } else if data.sysctl.bt_enabled {
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "\u{e1a7}",
            rx,
            22.0,
            24.0,
            26.0,
            19.0,
            c.accent2,
        );
    }
}

fn draw_nav_bar(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    let y = HF - 62.0;
    let bar_bg = if st.screen == PocketScreen::Home {
        rgba(0, 0, 0, 0)
    } else {
        with_alpha(c.card, 210)
    };
    if bar_bg.alpha() > 0.0 {
        fill_rect(pm, 0.0, y, WF, 62.0, bar_bg);
    }
    let ic_col = if st.screen == PocketScreen::Home && c.dark {
        rgba(240, 248, 248, 215)
    } else {
        c.ink_sub
    };

    // Back (left)
    let r_back = HitRect::new(66.0, y + 6.0, 110.0, 48.0);
    if st.hover_hit == PocketHit::NavBack {
        fill_rounded_rect(pm, r_back.x, r_back.y, r_back.w, r_back.h, 16.0, with_alpha(c.accent, 45));
    }
    draw_icon(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        "\u{e5c4}",
        r_back.x,
        r_back.y + 8.0,
        r_back.w,
        32.0,
        24.0,
        ic_col,
    );
    st.hits.push((r_back, PocketHit::NavBack));

    // Home gesture pill (center)
    let r_home = HitRect::new(WF * 0.5 - 92.0, y + 6.0, 184.0, 48.0);
    let pill_col = if st.hover_hit == PocketHit::NavHome {
        c.accent
    } else {
        with_alpha(ic_col, 230)
    };
    fill_rounded_rect(pm, WF * 0.5 - 74.0, y + 26.0, 148.0, 8.0, 4.0, pill_col);
    st.hits.push((r_home, PocketHit::NavHome));

    // Recents (right)
    let r_rec = HitRect::new(WF - 176.0, y + 6.0, 110.0, 48.0);
    if st.hover_hit == PocketHit::NavRecents {
        fill_rounded_rect(pm, r_rec.x, r_rec.y, r_rec.w, r_rec.h, 16.0, with_alpha(c.accent, 45));
    }
    draw_icon(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        "\u{e3c0}",
        r_rec.x,
        r_rec.y + 8.0,
        r_rec.w,
        32.0,
        22.0,
        ic_col,
    );
    st.hits.push((r_rec, PocketHit::NavRecents));
}

// ---------------------------------------------------------------------------
// Lock Screen & Home Screen
// ---------------------------------------------------------------------------

fn draw_lock_screen(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    data: PocketData<'_>,
    clock_hm: &str,
    date_str: &str,
    c: OsColors,
) {
    let fg = if c.dark {
        rgba(246, 252, 252, 255)
    } else {
        rgba(12, 34, 36, 255)
    };
    draw_sticker_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        clock_hm,
        40.0,
        146.0,
        WF - 80.0,
        118.0,
        96.0,
        106.0,
        Align::Center,
        c.skia.number_fill_text,
        to_text(c.skia.ring_white),
        to_text(c.skia.line),
    );
    draw_diamond(pm, WF * 0.5, 256.0, 6.0, c.skia.accent_mint, None);
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        date_str,
        40.0,
        268.0,
        WF - 80.0,
        34.0,
        23.0,
        true,
        Align::Center,
        with_alpha(fg, 220),
    );

    // Real desktop notifications on lock screen (falls back cleanly when empty)
    let mut ny = 356.0;
    if data.notifs.items.is_empty() {
        let r = HitRect::new(42.0, ny, WF - 84.0, 74.0);
        draw_sekai_card(pm, r.x, r.y, r.w, r.h, 24.0, c.skia);
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "All caught up · No desktop notifications",
            r.x + 20.0,
            r.y + 24.0,
            r.w - 40.0,
            26.0,
            15.5,
            true,
            Align::Center,
            c.ink_sub,
        );
    } else {
        for n in data.notifs.items.iter().take(3) {
            let r = HitRect::new(42.0, ny, WF - 84.0, 92.0);
            draw_sekai_card(pm, r.x, r.y, r.w, r.h, 24.0, c.skia);
            let badge_col = if n.urgency >= 2 { c.coral } else { c.accent };
            fill_rounded_rect(pm, r.x + 16.0, r.y + 20.0, 52.0, 52.0, 15.0, badge_col);
            stroke_rounded_rect(pm, r.x + 16.0, r.y + 20.0, 52.0, 52.0, 15.0, 1.8, c.skia.ring_white);
            draw_icon(
                &mut st.font_system,
                &mut st.swash_cache,
                pm,
                if n.urgency >= 2 { "\u{e002}" } else { "\u{e7f4}" },
                r.x + 16.0,
                r.y + 26.0,
                52.0,
                40.0,
                26.0,
                c.on_accent,
            );
            draw_text(
                &mut st.font_system,
                &mut st.swash_cache,
                pm,
                &trim_chars(&n.summary, 28),
                r.x + 82.0,
                r.y + 18.0,
                340.0,
                24.0,
                17.5,
                true,
                Align::Left,
                c.ink,
            );
            draw_text(
                &mut st.font_system,
                &mut st.swash_cache,
                pm,
                &trim_chars(if n.body.is_empty() { &n.app_name } else { &n.body }, 38),
                r.x + 82.0,
                r.y + 46.0,
                r.w - 102.0,
                26.0,
                14.5,
                false,
                Align::Left,
                c.ink_sub,
            );
            st.hits.push((r, PocketHit::ShadeNotifDismiss(n.id)));
            ny += 106.0;
        }
    }

    // Double-ring Fingerprint Unlock Medallion
    let cx = WF * 0.5;
    let cy = 994.0;
    let hov = st.hover_hit == PocketHit::Unlock;
    draw_sekai_pill(
        pm,
        cx - 56.0,
        cy - 56.0,
        112.0,
        112.0,
        56.0,
        hov,
        hov,
        c.skia.accent_mint,
        c.skia,
    );
    draw_icon(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        "\u{e90d}",
        cx - 32.0,
        cy - 30.0,
        64.0,
        60.0,
        46.0,
        if hov { c.on_accent } else { c.skia.accent_mint },
    );
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        "Tap Fingerprint to Unlock",
        40.0,
        1074.0,
        WF - 80.0,
        28.0,
        16.5,
        true,
        Align::Center,
        with_alpha(fg, 225),
    );
    st.hits
        .push((HitRect::new(cx - 88.0, cy - 72.0, 176.0, 160.0), PocketHit::Unlock));
}

fn draw_home_screen(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    data: PocketData<'_>,
    clock_hm: &str,
    date_str: &str,
    c: OsColors,
) {
    // Widget 1: SekaiPop Dark Enamel Hero Clock + Halftone Weather Plate
    let wr = HitRect::new(30.0, 92.0, WF - 60.0, 172.0);
    draw_sekai_card(pm, wr.x, wr.y, wr.w, wr.h, 30.0, c.skia);
    draw_sticker_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        clock_hm,
        wr.x + 26.0,
        wr.y + 18.0,
        280.0,
        74.0,
        62.0,
        70.0,
        Align::Left,
        c.skia.number_fill_text,
        to_text(c.skia.ring_white),
        to_text(c.skia.line),
    );
    draw_diamond(pm, wr.x + 34.0, wr.y + 109.0, 5.5, c.skia.accent_mint, None);
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        date_str,
        wr.x + 48.0,
        wr.y + 96.0,
        260.0,
        26.0,
        18.0,
        true,
        Align::Left,
        c.skia.accent_mint,
    );
    let city = if data.extras.weather_feels.is_empty() {
        "WibuOS 3.0 · 144 Hz".to_string()
    } else {
        format!(
            "Feels {} · Hum {}%",
            data.extras.weather_feels, data.extras.weather_humidity
        )
    };
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &city,
        wr.x + 28.0,
        wr.y + 128.0,
        290.0,
        24.0,
        14.0,
        true,
        Align::Left,
        c.ink_sub,
    );

    // Right side halftone SekaiPlate weather sticker badge inside Widget 1
    let temp = if data.extras.weather_temp.is_empty() {
        "26°C".to_string()
    } else {
        data.extras.weather_temp.clone()
    };
    let desc = if data.extras.weather_label.is_empty() {
        "Clear".to_string()
    } else {
        trim_chars(&data.extras.weather_label, 14)
    };
    let wx = wr.x + wr.w - 186.0;
    let wy = wr.y + 20.0;
    draw_sekai_plate(
        pm,
        wx,
        wy,
        162.0,
        132.0,
        24.0,
        c.skia.accent_mint,
        c.skia.accent_cyan,
        c.skia,
    );
    draw_sticker_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &temp,
        wx + 8.0,
        wy + 24.0,
        146.0,
        48.0,
        36.0,
        42.0,
        Align::Center,
        c.skia.number_fill_text,
        to_text(c.skia.ring_white),
        to_text(c.skia.line),
    );
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &desc,
        wx + 12.0,
        wy + 88.0,
        138.0,
        24.0,
        14.5,
        true,
        Align::Center,
        c.on_accent,
    );

    // Widget 2: SekaiPop Live Media Sync Card with double-ring album frame & progress hairline
    let mr = HitRect::new(30.0, 278.0, WF - 60.0, 122.0);
    draw_sekai_card(pm, mr.x, mr.y, mr.w, mr.h, 26.0, c.skia);
    fill_rounded_rect(pm, mr.x + 16.0, mr.y + 22.0, 74.0, 74.0, 19.0, c.skia.line_shadow);
    fill_rounded_rect(pm, mr.x + 16.0, mr.y + 18.0, 74.0, 74.0, 19.0, c.skia.line);
    fill_rounded_rect(pm, mr.x + 18.4, mr.y + 20.4, 69.2, 69.2, 16.6, c.skia.ring_white);
    fill_vgrad_rounded(
        pm,
        mr.x + 20.4,
        mr.y + 22.4,
        65.2,
        65.2,
        14.6,
        mix_c(c.skia.accent_mint, rgba(255, 255, 255, 255), 0.2),
        c.skia.accent_cyan,
    );
    draw_icon(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        "\u{e405}",
        mr.x + 18.0,
        mr.y + 28.0,
        70.0,
        54.0,
        38.0,
        c.on_accent,
    );
    let clean_title = strip_tofu_chars(&data.extras.media_title);
    let clean_artist = strip_tofu_chars(&data.extras.media_artist);
    let track = if clean_title.is_empty() {
        "Nothing Playing".to_string()
    } else {
        trim_chars(&clean_title, 17)
    };
    let artist = if clean_artist.is_empty() {
        "MPRIS Desktop Sync".to_string()
    } else {
        trim_chars(&clean_artist, 24)
    };
    draw_text_nowrap(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &track,
        mr.x + 106.0,
        mr.y + 22.0,
        280.0,
        28.0,
        19.0,
        true,
        Align::Left,
        c.ink,
    );
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &artist,
        mr.x + 106.0,
        mr.y + 52.0,
        270.0,
        22.0,
        14.0,
        true,
        Align::Left,
        c.ink_sub,
    );
    // Live progress hairline track inside Media Card
    let pb_x = mr.x + 106.0;
    let pb_y = mr.y + 84.0;
    let pb_w = 276.0;
    fill_rounded_rect(pm, pb_x, pb_y, pb_w, 6.0, 3.0, with_alpha(c.skia.line, 160));
    let frac = if data.extras.media_len_secs > 0 {
        (data.extras.media_pos_secs as f32 / data.extras.media_len_secs as f32).clamp(0.0, 1.0)
    } else if data.extras.media_playing {
        0.38
    } else {
        0.0
    };
    if frac > 0.01 {
        fill_rounded_rect(
            pm,
            pb_x,
            pb_y,
            (pb_w * frac).max(10.0),
            6.0,
            3.0,
            c.skia.accent_mint,
        );
    }
    let media_btns = [
        (mr.x + mr.w - 178.0, "\u{e045}", PocketHit::MediaPrev),
        (
            mr.x + mr.w - 122.0,
            if data.extras.media_playing { "\u{e034}" } else { "\u{e037}" },
            PocketHit::MediaToggle,
        ),
        (mr.x + mr.w - 66.0, "\u{e044}", PocketHit::MediaNext),
    ];
    for (bx, cp, hit) in media_btns {
        let br = HitRect::new(bx, mr.y + 35.0, 50.0, 50.0);
        let is_play = hit == PocketHit::MediaToggle;
        let hov = st.hover_hit == hit;
        draw_sekai_pill(
            pm,
            br.x,
            br.y,
            br.w,
            br.h,
            25.0,
            is_play,
            hov,
            c.skia.accent_mint,
            c.skia,
        );
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            cp,
            br.x,
            br.y + 11.0,
            50.0,
            28.0,
            24.0,
            if is_play { c.on_accent } else { c.ink },
        );
        st.hits.push((br, hit));
    }

    // 4×2 App Grid
    let unread_chat: u8 = st.persist.chats.iter().map(|t| t.unread).sum();
    let gx0 = 40.0;
    let gy0 = 426.0;
    let cell_w = (WF - 80.0) / 4.0;
    let cell_h = 160.0;
    for (i, &app) in PocketApp::HOME_APPS.iter().enumerate() {
        let col = i % 4;
        let row = i / 4;
        let cx = gx0 + (col as f32) * cell_w + cell_w * 0.5;
        let iy = gy0 + (row as f32) * cell_h;
        let badge = if app == PocketApp::Chat { unread_chat } else { 0 };
        draw_app_icon_tile(st, pm, app, cx, iy, badge, c, true);
    }

    // Live Laptop Sync Status Strip
    let hint_txt = format!(
        "Wi-Fi {} · BT {} · Vol {}% · Bright {}% · Shade ↓",
        if data.sysctl.wifi_enabled && !data.sysctl.airplane_on { "ON" } else { "OFF" },
        if data.sysctl.bt_enabled { "ON" } else { "OFF" },
        if data.extras.volume_muted { 0 } else { data.extras.volume_pct },
        data.laptop.backlight.percent.clamp(0, 100),
    );
    fill_rounded_rect(pm, 58.0, 916.0, WF - 116.0, 38.0, 19.0, c.skia.line_shadow);
    fill_rounded_rect(pm, 58.0, 913.0, WF - 116.0, 38.0, 19.0, c.skia.line);
    fill_rounded_rect(pm, 60.0, 915.0, WF - 120.0, 34.0, 17.0, c.skia.chip_fill);
    draw_diamond(pm, 82.0, 932.0, 4.5, c.skia.accent_mint, None);
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &hint_txt,
        92.0,
        922.0,
        WF - 166.0,
        22.0,
        13.2,
        true,
        Align::Center,
        rgba(232, 248, 248, 245),
    );

    // Floating Double-Ring SekaiPop Bottom Dock
    let dr = HitRect::new(30.0, 970.0, WF - 60.0, 150.0);
    draw_sekai_card(pm, dr.x, dr.y, dr.w, dr.h, 36.0, c.skia);
    let d_step = (dr.w - 32.0) / 4.0;
    for (i, &app) in PocketApp::DOCK_APPS.iter().enumerate() {
        let cx = dr.x + 16.0 + (i as f32) * d_step + d_step * 0.5;
        let badge = if app == PocketApp::Chat { unread_chat } else { 0 };
        draw_app_icon_tile(st, pm, app, cx, dr.y + 18.0, badge, c, true);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_app_icon_tile(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    app: PocketApp,
    cx: f32,
    y: f32,
    badge: u8,
    c: OsColors,
    show_label: bool,
) {
    let sz = 88.0;
    let ix = cx - sz * 0.5;
    let hit = PocketHit::OpenApp(app);
    let hov = st.hover_hit == hit;
    let base = app_color(app, c);
    let hi = mix_c(base, rgba(255, 255, 255, 255), if hov { 0.28 } else { 0.14 });
    let lo = mix_c(base, rgba(0, 0, 0, 255), 0.20);

    // 2.5D Enamel Sticker App Tile: hard shadow -> outer dark rim -> white inner ring -> gradient + specular curve!
    let dy = if hov { -3.0 } else { 0.0 };
    fill_rounded_rect(pm, ix, y + 6.0, sz, sz, 25.0, c.skia.line_shadow);
    fill_rounded_rect(pm, ix, y + dy, sz, sz, 25.0, c.skia.line);
    let ring_col = if hov {
        rgba(255, 255, 255, 255)
    } else {
        c.skia.ring_white
    };
    fill_rounded_rect(pm, ix + 2.4, y + dy + 2.4, sz - 4.8, sz - 4.8, 22.6, ring_col);
    fill_vgrad_rounded(pm, ix + 4.8, y + dy + 4.8, sz - 9.6, sz - 9.6, 20.2, hi, lo);
    // Crisp top curved specular highlight sheen
    fill_rounded_rect(
        pm,
        ix + 14.0,
        y + dy + 9.0,
        sz - 28.0,
        14.0,
        7.0,
        rgba(255, 255, 255, if hov { 72 } else { 48 }),
    );
    draw_icon(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        app.icon_cp(),
        ix,
        y + dy + 20.0,
        sz,
        52.0,
        42.0,
        rgba(0, 0, 0, 68),
    );
    draw_icon(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        app.icon_cp(),
        ix,
        y + dy + 18.0,
        sz,
        52.0,
        42.0,
        rgba(255, 255, 255, 255),
    );

    if badge > 0 {
        let bx = ix + sz - 10.0;
        let by = y + 4.0;
        fill_circle(pm, bx, by, 14.0, rgba(235, 68, 86, 255));
        stroke_circle(pm, bx, by, 14.0, 2.0, rgba(255, 255, 255, 240));
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            &badge.to_string(),
            bx - 14.0,
            by - 10.0,
            28.0,
            20.0,
            13.5,
            true,
            Align::Center,
            rgba(255, 255, 255, 255),
        );
    }

    if show_label {
        let lbl_col = if c.dark {
            rgba(244, 252, 252, 255)
        } else {
            rgba(12, 34, 36, 255)
        };
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            app.short_label(),
            cx - 64.0,
            y + sz + 10.0,
            128.0,
            24.0,
            15.0,
            true,
            Align::Center,
            lbl_col,
        );
    }
    st.hits
        .push((HitRect::new(ix - 8.0, y - 6.0, sz + 16.0, sz + 40.0), hit));
}

// ---------------------------------------------------------------------------
// Pull-Down Quick Shade & Recents Switcher
// ---------------------------------------------------------------------------

fn draw_quick_shade(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    data: PocketData<'_>,
    date_str: &str,
    c: OsColors,
) {
    let p = st.shade_progress.clamp(0.0, 1.0);
    fill_rect(pm, 0.0, 0.0, WF, HF, rgba(4, 10, 12, (p * 196.0) as u8));
    st.hits
        .push((HitRect::new(0.0, 0.0, WF, HF), PocketHit::ShadeClose));

    let panel_h = 918.0;
    let py = -panel_h * (1.0 - p);
    draw_sekai_card(pm, 18.0, py + 74.0, WF - 36.0, panel_h - 62.0, 32.0, c.skia);
    st.hits.push((
        HitRect::new(18.0, py + 74.0, WF - 36.0, panel_h - 62.0),
        PocketHit::None,
    ));

    // Header row
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        date_str,
        46.0,
        py + 102.0,
        240.0,
        28.0,
        20.0,
        true,
        Align::Left,
        c.ink,
    );
    draw_pill_btn(
        st,
        pm,
        HitRect::new(WF - 332.0, py + 96.0, 92.0, 40.0),
        "Shot",
        false,
        c.accent,
        c,
        PocketHit::RealTakeShot,
    );
    draw_pill_btn(
        st,
        pm,
        HitRect::new(WF - 232.0, py + 96.0, 92.0, 40.0),
        "Lock",
        false,
        c.coral,
        c,
        PocketHit::LockNow,
    );
    draw_pill_btn(
        st,
        pm,
        HitRect::new(WF - 132.0, py + 96.0, 88.0, 40.0),
        "Close",
        true,
        c.accent,
        c,
        PocketHit::ShadeClose,
    );

    // 3×2 REAL Laptop Control Quick Toggles
    let wifi_lbl = if !data.sysctl.wifi_ssid.is_empty() {
        trim_chars(&data.sysctl.wifi_ssid, 11)
    } else {
        "Wi-Fi".to_string()
    };
    let tiles = [
        ("\u{e63e}", wifi_lbl.as_str(), data.sysctl.wifi_enabled && !data.sysctl.airplane_on, c.skia.accent_mint, PocketHit::ShadeToggleWifi),
        ("\u{e1a7}", "Bluetooth", data.sysctl.bt_enabled, c.skia.lavender, PocketHit::ShadeToggleBt),
        ("\u{e518}", "Night Light", data.sysctl.night_light_on, c.skia.yellow, PocketHit::ShadeToggleNightLight),
        ("\u{e7f6}", "DND", data.notifs.dnd, c.skia.coral, PocketHit::ShadeToggleDnd),
        ("\u{e541}", "Caffeine", data.sysctl.caffeine_on, c.skia.green, PocketHit::ShadeToggleCaffeine),
        ("\u{e195}", "Airplane", data.sysctl.airplane_on, c.skia.accent_alt, PocketHit::ShadeToggleAirplane),
    ];
    for (i, (cp, lbl, on, col, hit)) in tiles.into_iter().enumerate() {
        let gx = 42.0 + ((i % 3) as f32) * 194.0;
        let gy = py + 158.0 + ((i / 3) as f32) * 112.0;
        let r = HitRect::new(gx, gy, 180.0, 98.0);
        let hov = st.hover_hit == hit;
        draw_sekai_pill(pm, r.x, r.y, r.w, r.h, 24.0, on, hov, col, c.skia);
        let fg = if on { c.on_accent } else { c.skia.ring_white };
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            cp,
            r.x + 16.0,
            r.y + 12.0,
            40.0,
            38.0,
            29.0,
            fg,
        );
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            lbl,
            r.x + 18.0,
            r.y + 58.0,
            148.0,
            26.0,
            16.5,
            true,
            Align::Left,
            fg,
        );
        st.hits.push((r, hit));
    }

    // REAL Laptop Display Brightness Strip
    let by = py + 392.0;
    let br_pct = data.laptop.backlight.percent.clamp(0, 100) as i32;
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &format!("BRIGHTNESS · {br_pct}%"),
        46.0,
        by,
        240.0,
        22.0,
        13.5,
        true,
        Align::Left,
        c.ink_sub,
    );
    draw_slanted_gauge(
        pm,
        304.0,
        by - 2.0,
        304.0,
        20.0,
        (br_pct as f32 / 100.0).clamp(0.05, 1.0),
        c.skia.yellow,
        c.skia,
    );
    for (i, (pct, lbl)) in [(25u8, "25%"), (50, "50%"), (75, "75%"), (100, "100%")].into_iter().enumerate() {
        let act = (br_pct - i32::from(pct)).abs() <= 12;
        draw_pill_btn(
            st,
            pm,
            HitRect::new(42.0 + (i as f32) * 144.0, by + 28.0, 134.0, 42.0),
            lbl,
            act,
            c.skia.yellow,
            c,
            PocketHit::ShadeBrightness(pct),
        );
    }

    // REAL Laptop Speaker Volume Strip
    let vy = py + 478.0;
    let vol_pct = if data.extras.volume_muted { 0 } else { data.extras.volume_pct as i32 };
    let vol_lbl = if data.extras.volume_muted {
        "VOLUME · MUTED".to_string()
    } else {
        format!("VOLUME · {vol_pct}%")
    };
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &vol_lbl,
        46.0,
        vy,
        240.0,
        22.0,
        13.5,
        true,
        Align::Left,
        c.ink_sub,
    );
    draw_slanted_gauge(
        pm,
        304.0,
        vy - 2.0,
        304.0,
        20.0,
        (vol_pct as f32 / 100.0).clamp(0.03, 1.0),
        if data.extras.volume_muted { c.skia.coral } else { c.skia.accent_mint },
        c.skia,
    );
    draw_pill_btn(st, pm, HitRect::new(42.0, vy + 28.0, 134.0, 42.0), if data.extras.volume_muted { "Unmute" } else { "Mute" }, data.extras.volume_muted, c.skia.coral, c, PocketHit::ShadeToggleMute);
    for (i, (pct, lbl)) in [(30u8, "30%"), (65, "65%"), (100, "100%")].into_iter().enumerate() {
        let act = !data.extras.volume_muted && (vol_pct - i32::from(pct)).abs() <= 14;
        draw_pill_btn(
            st,
            pm,
            HitRect::new(186.0 + (i as f32) * 144.0, vy + 28.0, 134.0, 42.0),
            lbl,
            act,
            c.skia.accent_mint,
            c,
            PocketHit::ShadeVolume(pct),
        );
    }

    // REAL Desktop Notifications inside Quick Shade
    let ny0 = py + 568.0;
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &format!("NOTIFICATIONS ({})", data.notifs.items.len()),
        46.0,
        ny0,
        240.0,
        22.0,
        13.5,
        true,
        Align::Left,
        c.ink_sub,
    );
    if !data.notifs.items.is_empty() {
        draw_pill_btn(
            st,
            pm,
            HitRect::new(WF - 166.0, ny0 - 6.0, 122.0, 34.0),
            "Clear",
            false,
            c.coral,
            c,
            PocketHit::ShadeClearNotifs,
        );
    }
    if data.notifs.items.is_empty() {
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "No new desktop notifications",
            46.0,
            ny0 + 62.0,
            WF - 92.0,
            26.0,
            16.5,
            false,
            Align::Center,
            c.ink_sub,
        );
    } else {
        let mut ny = ny0 + 38.0;
        for n in data.notifs.items.iter().take(3) {
            let r = HitRect::new(42.0, ny, WF - 84.0, 82.0);
            draw_sekai_card(pm, r.x, r.y, r.w, r.h, 20.0, c.skia);
            let body_trim = n.body.trim();
            if body_trim.is_empty() {
                draw_text(
                    &mut st.font_system,
                    &mut st.swash_cache,
                    pm,
                    &trim_chars(&format!("{}  ·  {}", n.summary, n.app_name), 36),
                    r.x + 18.0,
                    r.y + 29.0,
                    r.w - 36.0,
                    24.0,
                    15.5,
                    true,
                    Align::Left,
                    if n.urgency >= 2 { c.coral } else { c.accent },
                );
            } else {
                draw_text(
                    &mut st.font_system,
                    &mut st.swash_cache,
                    pm,
                    &trim_chars(&format!("{}  ·  {}", n.summary, n.app_name), 34),
                    r.x + 18.0,
                    r.y + 14.0,
                    r.w - 36.0,
                    24.0,
                    15.5,
                    true,
                    Align::Left,
                    if n.urgency >= 2 { c.coral } else { c.accent },
                );
                draw_text(
                    &mut st.font_system,
                    &mut st.swash_cache,
                    pm,
                    &trim_chars(body_trim, 46),
                    r.x + 18.0,
                    r.y + 44.0,
                    r.w - 36.0,
                    24.0,
                    14.5,
                    false,
                    Align::Left,
                    c.ink,
                );
            }
            st.hits.push((r, PocketHit::ShadeNotifDismiss(n.id)));
            ny += 92.0;
        }
    }
}

fn draw_recents_screen(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    fill_rect(pm, 0.0, 0.0, WF, HF, rgba(4, 12, 14, 170));
    draw_sticker_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        "Recent Apps",
        38.0,
        92.0,
        360.0,
        46.0,
        28.0,
        34.0,
        Align::Left,
        c.skia.number_fill_text,
        to_text(c.skia.ring_white),
        to_text(c.skia.line),
    );
    draw_pill_btn(
        st,
        pm,
        HitRect::new(WF - 190.0, 96.0, 152.0, 42.0),
        "Close All",
        false,
        c.coral,
        c,
        PocketHit::RecentsClearAll,
    );

    if st.open_apps.is_empty() {
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "No open apps",
            40.0,
            520.0,
            WF - 80.0,
            34.0,
            22.0,
            true,
            Align::Center,
            rgba(220, 238, 238, 230),
        );
        return;
    }

    let apps = st.open_apps.clone();
    for (i, app) in apps.into_iter().take(6).enumerate() {
        let col = i % 2;
        let row = i / 2;
        let rx = 38.0 + (col as f32) * 296.0;
        let ry = 170.0 + (row as f32) * 304.0;
        let r = HitRect::new(rx, ry, 280.0, 284.0);
        let col_app = app_color(app, c);

        draw_sekai_card(pm, r.x, r.y, r.w, r.h, 24.0, c.skia);
        fill_rounded_rect(pm, r.x + 4.0, r.y + 4.0, r.w - 8.0, 56.0, 20.0, col_app);
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            app.icon_cp(),
            r.x + 12.0,
            r.y + 14.0,
            34.0,
            34.0,
            26.0,
            c.on_accent,
        );
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            app.title(),
            r.x + 54.0,
            r.y + 18.0,
            170.0,
            26.0,
            17.5,
            true,
            Align::Left,
            c.on_accent,
        );
        // Body preview placeholder
        fill_rounded_rect(pm, r.x + 18.0, r.y + 82.0, r.w - 36.0, 48.0, 12.0, c.card_hi);
        fill_rounded_rect(pm, r.x + 18.0, r.y + 144.0, r.w - 76.0, 24.0, 8.0, with_alpha(c.ink, 28));
        fill_rounded_rect(pm, r.x + 18.0, r.y + 180.0, r.w - 110.0, 24.0, 8.0, with_alpha(c.ink, 20));
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "Tap to resume",
            r.x + 18.0,
            r.y + 236.0,
            r.w - 36.0,
            24.0,
            14.5,
            true,
            Align::Center,
            c.accent,
        );
        st.hits.push((r, PocketHit::RecentsFocus(app)));

        // Close button top-right of card
        let xr = HitRect::new(r.x + r.w - 48.0, r.y + 12.0, 36.0, 36.0);
        fill_circle(pm, xr.x + 18.0, xr.y + 18.0, 16.0, rgba(0, 0, 0, 95));
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "×",
            xr.x,
            xr.y + 3.0,
            36.0,
            30.0,
            22.0,
            true,
            Align::Center,
            rgba(255, 255, 255, 255),
        );
        st.hits.push((xr, PocketHit::RecentsClose(app)));
    }
}

// ---------------------------------------------------------------------------
// App 1: Phone Settings (Pengaturan WibuOS)
// ---------------------------------------------------------------------------

fn draw_app_header(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    title: &str,
    sub: &str,
    back_hit: Option<PocketHit>,
    c: OsColors,
) {
    draw_sekai_plate(
        pm,
        14.0,
        78.0,
        WF - 28.0,
        88.0,
        22.0,
        c.skia.accent_mint,
        c.skia.accent_cyan,
        c.skia,
    );
    let mut tx = 36.0;
    if let Some(bh) = back_hit {
        let br = HitRect::new(26.0, 96.0, 50.0, 50.0);
        draw_sekai_pill(pm, br.x, br.y, br.w, br.h, 25.0, false, st.hover_hit == bh, c.skia.accent_mint, c.skia);
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "\u{e5c4}",
            br.x,
            br.y + 11.0,
            50.0,
            30.0,
            23.0,
            c.skia.ring_white,
        );
        st.hits.push((br, bh));
        tx = 88.0;
    }
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        title,
        tx,
        94.0,
        WF - tx - 30.0,
        34.0,
        26.0,
        true,
        Align::Left,
        c.on_accent,
    );
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        sub,
        tx,
        130.0,
        WF - tx - 30.0,
        24.0,
        14.5,
        false,
        Align::Left,
        with_alpha(c.on_accent, 215),
    );
}

fn draw_app_settings(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    data: PocketData<'_>,
    c: OsColors,
) {
    let sub_page = st.settings_page;
    let back = if sub_page == SettingsPage::Main {
        None
    } else {
        Some(PocketHit::SettingsOpen(SettingsPage::Main))
    };
    let (hdr, sub) = match sub_page {
        SettingsPage::Main => ("Settings", "WibuOS 4.0 · Real Laptop Bridge"),
        SettingsPage::Network => ("Wi-Fi & Network", "Live nmcli networks & airplane mode"),
        SettingsPage::Bluetooth => ("Bluetooth", "Live paired & nearby devices"),
        SettingsPage::Sound => ("Sound & EQ", "Volume, mic, EasyEffects & DSP"),
        SettingsPage::Display => ("Display & Phone 3D", "Brightness, night light, theme & pose"),
        SettingsPage::Shell => ("Wibu-Shell", "Top bar, dock, clock & lockscreen"),
        SettingsPage::Battery => ("Battery & Power", "Hardware profile, fan & Fn lock"),
        SettingsPage::Storage => ("Storage & Memory", "Live disk usage & temp cache"),
        SettingsPage::About => ("About System", "Hardware info & quick actions"),
    };
    draw_app_header(st, pm, hdr, sub, back, c);

    match sub_page {
        SettingsPage::Main => {
            // Real user@hostname profile card
            let pr = HitRect::new(28.0, 182.0, WF - 56.0, 96.0);
            draw_sekai_card(pm, pr.x, pr.y, pr.w, pr.h, 24.0, c.skia);
            draw_sekai_pill(pm, pr.x + 18.0, pr.y + 16.0, 64.0, 64.0, 32.0, true, false, c.skia.accent_mint, c.skia);
            let initial = st.real_sys.user.chars().next().unwrap_or('L').to_ascii_uppercase().to_string();
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &initial, pr.x + 18.0, pr.y + 28.0, 64.0, 40.0, 32.0, true, Align::Center, c.on_accent);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{} @ {}", st.real_sys.user, st.real_sys.hostname), pr.x + 98.0, pr.y + 20.0, 440.0, 28.0, 20.5, true, Align::Left, c.ink);
            let sub_meta = if st.real_sys.kernel.is_empty() {
                "WibuOS 4.0 · Wayland Native".to_string()
            } else {
                format!("Kernel {} · {}", trim_chars(&st.real_sys.kernel, 22), data.laptop.mode)
            };
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &sub_meta, pr.x + 98.0, pr.y + 52.0, 450.0, 22.0, 14.0, false, Align::Left, c.accent);

            // 2×4 Real SekaiPop Settings Grid (zero overflow, instant access!)
            let wifi_sub = if !data.sysctl.wifi_enabled || data.sysctl.airplane_on {
                "Off".to_string()
            } else if !data.sysctl.wifi_ssid.is_empty() {
                trim_chars(&data.sysctl.wifi_ssid, 16)
            } else {
                "Ready".to_string()
            };
            let bt_conn = data.sysctl.bt_devices.iter().filter(|d| d.connected).count();
            let bt_sub = if !data.sysctl.bt_enabled {
                "Off".to_string()
            } else if bt_conn > 0 {
                format!("{bt_conn} connected")
            } else {
                "On · Ready".to_string()
            };
            let vol_sub = if data.extras.volume_muted {
                "Muted".to_string()
            } else {
                format!("{}% · {}", data.extras.volume_pct, if data.extras.mic_muted { "Mic OFF" } else { "Mic ON" })
            };
            let br_sub = format!("{}% · {}", data.laptop.backlight.percent.clamp(0, 100), if data.sysctl.night_light_on { "Warm" } else { "Normal" });
            let shell_sub = format!("{} · {}", data.shell_cfg.theme_mode, data.shell_cfg.bar_style);
            let bat_sub = format!("{}% · {}", data.laptop.power_supply.battery_capacity, if data.laptop.power_supply.ac_online { "AC" } else { "BAT" });
            let stor_sub = if st.real_sys.disk_total_gb > 0.0 {
                format!("{:.0}/{:.0} GB", st.real_sys.disk_used_gb, st.real_sys.disk_total_gb)
            } else {
                "Tap to scan".into()
            };

            let cards = [
                (SettingsPage::Network, "\u{e63e}", "Wi-Fi & Net", wifi_sub, c.skia.accent_mint),
                (SettingsPage::Bluetooth, "\u{e1a7}", "Bluetooth", bt_sub, c.skia.lavender),
                (SettingsPage::Sound, "\u{e050}", "Sound & EQ", vol_sub, c.skia.accent_cyan),
                (SettingsPage::Display, "\u{e3ac}", "Display & 3D", br_sub, c.skia.yellow),
                (SettingsPage::Shell, "\u{e8f1}", "Wibu-Shell", shell_sub, c.skia.pink),
                (SettingsPage::Battery, "\u{e1a4}", "Battery & Fan", bat_sub, c.skia.green),
                (SettingsPage::Storage, "\u{e1db}", "Storage & RAM", stor_sub, c.skia.coral),
                (SettingsPage::About, "\u{e88e}", "About System", format!("{} ws · {} wins", data.niri.workspaces.len(), data.niri.windows.len()), c.skia.accent_alt),
            ];
            for (i, (page, cp, title, desc, col)) in cards.into_iter().enumerate() {
                let cx = 28.0 + ((i % 2) as f32) * 304.0;
                let cy = 296.0 + ((i / 2) as f32) * 164.0;
                let r = HitRect::new(cx, cy, 294.0, 148.0);
                let hov = st.hover_hit == PocketHit::SettingsOpen(page);
                draw_sekai_card(pm, r.x, r.y, r.w, r.h, 24.0, c.skia);
                if hov {
                    fill_rounded_rect(pm, r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 10.0, 20.0, with_alpha(col, 34));
                }
                draw_sekai_pill(pm, r.x + 18.0, r.y + 18.0, 52.0, 52.0, 16.0, true, false, col, c.skia);
                draw_icon(&mut st.font_system, &mut st.swash_cache, pm, cp, r.x + 18.0, r.y + 24.0, 52.0, 40.0, 26.0, c.on_accent);
                draw_text(&mut st.font_system, &mut st.swash_cache, pm, title, r.x + 20.0, r.y + 82.0, r.w - 36.0, 26.0, 18.5, true, Align::Left, c.ink);
                draw_text(&mut st.font_system, &mut st.swash_cache, pm, &desc, r.x + 20.0, r.y + 112.0, r.w - 36.0, 22.0, 13.8, false, Align::Left, c.ink_sub);
                st.hits.push((r, PocketHit::SettingsOpen(page)));
            }

            // Bottom quick launch bar to full desktop studios
            draw_section_lbl(st, pm, "OPEN DESKTOP STUDIOS", 34.0, 962.0, c);
            draw_pill_btn(st, pm, HitRect::new(28.0, 994.0, 190.0, 56.0), "Settings", false, c.accent, c, PocketHit::RealOpenPanel("settings"));
            draw_pill_btn(st, pm, HitRect::new(232.0, 994.0, 190.0, 56.0), "Sys Monitor", false, c.skia.accent_cyan, c, PocketHit::RealOpenPanel("monitor"));
            draw_pill_btn(st, pm, HitRect::new(436.0, 994.0, 190.0, 56.0), "Power Menu", false, c.skia.coral, c, PocketHit::RealOpenPanel("powermenu"));
        }
        SettingsPage::Network => {
            draw_toggle_card(
                st,
                pm,
                188.0,
                "Wi-Fi Radio (Real)",
                if !data.sysctl.wifi_ssid.is_empty() {
                    &data.sysctl.wifi_ssid
                } else if data.sysctl.wifi_enabled {
                    "Enabled · Not connected"
                } else {
                    "Disabled"
                },
                data.sysctl.wifi_enabled && !data.sysctl.airplane_on,
                c,
                PocketHit::ShadeToggleWifi,
            );
            draw_toggle_card(
                st,
                pm,
                302.0,
                "Airplane Mode (Real)",
                "Disable Wi-Fi & Bluetooth radios",
                data.sysctl.airplane_on,
                c,
                PocketHit::ShadeToggleAirplane,
            );
            draw_section_lbl(st, pm, "AVAILABLE NETWORKS", 34.0, 418.0, c);
            draw_pill_btn(st, pm, HitRect::new(WF - 166.0, 408.0, 132.0, 40.0), "Scan", true, c.accent, c, PocketHit::RealWifiScan);

            if data.sysctl.wifi_networks.is_empty() {
                draw_sekai_card(pm, 30.0, 460.0, WF - 60.0, 110.0, 22.0, c.skia);
                draw_text(&mut st.font_system, &mut st.swash_cache, pm, "No networks listed · Tap Scan above", 50.0, 502.0, WF - 100.0, 26.0, 16.0, true, Align::Center, c.ink_sub);
            } else {
                let mut ny = 458.0;
                for net in data.sysctl.wifi_networks.iter().take(6) {
                    let r = HitRect::new(30.0, ny, WF - 60.0, 82.0);
                    draw_sekai_card(pm, r.x, r.y, r.w, r.h, 20.0, c.skia);
                    draw_diamond(pm, r.x + 26.0, r.y + 41.0, 6.5, if net.active { c.skia.green } else { c.skia.accent_mint }, Some(c.skia.line));
                    let lock_mark = if net.secured { " · Lock" } else { "" };
                    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(&net.ssid, 22), r.x + 48.0, r.y + 18.0, 320.0, 26.0, 17.5, true, Align::Left, c.ink);
                    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("Signal {}%{lock_mark}", net.signal), r.x + 48.0, r.y + 46.0, 280.0, 22.0, 13.5, false, Align::Left, c.ink_sub);
                    let btn_hit = if net.active {
                        PocketHit::RealWifiDisconnect
                    } else {
                        PocketHit::RealWifiConnect(net.ssid.clone())
                    };
                    draw_pill_btn(st, pm, HitRect::new(r.x + r.w - 146.0, r.y + 19.0, 128.0, 44.0), if net.active { "Disconnect" } else { "Connect" }, net.active, if net.active { c.coral } else { c.accent }, c, btn_hit);
                    ny += 90.0;
                }
            }
            draw_section_lbl(st, pm, "VIRTUAL SIM CARRIER (DEV)", 34.0, 1020.0, c);
            for (i, &name) in CARRIERS.iter().take(3).enumerate() {
                draw_pill_btn(st, pm, HitRect::new(30.0 + (i as f32) * 202.0, 1050.0, 192.0, 44.0), name, st.persist.carrier == name, c.accent2, c, PocketHit::SettingsCarrier(i));
            }
        }
        SettingsPage::Bluetooth => {
            draw_toggle_card(
                st,
                pm,
                188.0,
                "Bluetooth Radio (Real)",
                if data.sysctl.bt_enabled { "Adapter powered ON" } else { "Adapter powered OFF" },
                data.sysctl.bt_enabled,
                c,
                PocketHit::ShadeToggleBt,
            );
            draw_section_lbl(st, pm, "PAIRED & NEARBY DEVICES", 34.0, 310.0, c);
            draw_pill_btn(st, pm, HitRect::new(WF - 178.0, 300.0, 144.0, 40.0), if data.sysctl.bt_scanning { "Stop Scan" } else { "Scan BT" }, data.sysctl.bt_scanning, c.lavender, c, PocketHit::RealBtScan);

            if data.sysctl.bt_devices.is_empty() {
                draw_sekai_card(pm, 30.0, 358.0, WF - 60.0, 130.0, 24.0, c.skia);
                draw_text(&mut st.font_system, &mut st.swash_cache, pm, "No Bluetooth devices yet\nEnable adapter & tap Scan BT", 50.0, 396.0, WF - 100.0, 62.0, 16.5, true, Align::Center, c.ink_sub);
            } else {
                let mut by = 356.0;
                for dev in data.sysctl.bt_devices.iter().take(6) {
                    let r = HitRect::new(30.0, by, WF - 60.0, 90.0);
                    draw_sekai_card(pm, r.x, r.y, r.w, r.h, 22.0, c.skia);
                    draw_sekai_pill(pm, r.x + 16.0, r.y + 20.0, 50.0, 50.0, 16.0, dev.connected, false, c.skia.lavender, c.skia);
                    draw_icon(&mut st.font_system, &mut st.swash_cache, pm, "\u{e1a7}", r.x + 16.0, r.y + 26.0, 50.0, 38.0, 25.0, if dev.connected { c.on_accent } else { c.skia.ring_white });
                    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(&dev.name, 22), r.x + 80.0, r.y + 18.0, 320.0, 26.0, 17.5, true, Align::Left, c.ink);
                    let bat_txt = dev.battery_pct.map(|b| format!(" · {b}%")).unwrap_or_default();
                    let status_txt = if dev.connected { "Connected" } else if dev.paired { "Paired" } else { "Available" };
                    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{status_txt}{bat_txt}"), r.x + 80.0, r.y + 48.0, 300.0, 22.0, 13.5, false, Align::Left, c.ink_sub);
                    draw_pill_btn(
                        st,
                        pm,
                        HitRect::new(r.x + r.w - 148.0, r.y + 23.0, 130.0, 44.0),
                        if dev.connected { "Disconnect" } else { "Connect" },
                        dev.connected,
                        if dev.connected { c.coral } else { c.lavender },
                        c,
                        PocketHit::RealBtToggleDev(dev.mac.clone(), !dev.connected),
                    );
                    by += 104.0;
                }
            }
            draw_pill_btn(st, pm, HitRect::new(30.0, 1020.0, WF - 60.0, 54.0), "Open Full Network Hub", false, c.accent, c, PocketHit::RealOpenPanel("hub"));
        }
        SettingsPage::Sound => {
            let vol = if data.extras.volume_muted { 0 } else { data.extras.volume_pct as i32 };
            draw_sekai_card(pm, 30.0, 192.0, WF - 60.0, 186.0, 26.0, c.skia);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, "MASTER OUTPUT VOLUME", 54.0, 212.0, 320.0, 22.0, 13.5, true, Align::Left, c.ink_sub);
            draw_sticker_text(&mut st.font_system, &mut st.swash_cache, pm, &if data.extras.volume_muted { "MUTED".to_string() } else { format!("{vol}%") }, 54.0, 236.0, 260.0, 48.0, 38.0, 44.0, Align::Left, c.skia.number_fill_text, to_text(c.skia.ring_white), to_text(c.skia.line));
            draw_slanted_gauge(pm, 54.0, 294.0, WF - 108.0, 22.0, (vol as f32 / 100.0).clamp(0.03, 1.0), if data.extras.volume_muted { c.skia.coral } else { c.skia.accent_mint }, c.skia);
            for (i, (pct, lbl)) in [(20u8, "20%"), (45, "45%"), (70, "70%"), (100, "100%")].into_iter().enumerate() {
                let act = !data.extras.volume_muted && (vol - i32::from(pct)).abs() <= 13;
                draw_pill_btn(st, pm, HitRect::new(48.0 + (i as f32) * 142.0, 326.0, 132.0, 40.0), lbl, act, c.accent, c, PocketHit::RealSoundVol(pct));
            }
            draw_toggle_card(st, pm, 398.0, "Speaker Output Mute", "Toggle default PipeWire sink mute", data.extras.volume_muted, c, PocketHit::RealSoundMute);
            draw_toggle_card(st, pm, 512.0, "Microphone Mute", "Toggle default PipeWire input mute", data.extras.mic_muted, c, PocketHit::RealSoundMicMute);

            let active_sink = data.audio.sinks.iter().find(|s| s.is_default).map(|s| s.description.as_str()).unwrap_or("Default Output");
            draw_sekai_card(pm, 30.0, 628.0, WF - 60.0, 126.0, 24.0, c.skia);
            draw_diamond(pm, 58.0, 662.0, 6.0, c.skia.accent_cyan, None);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, "ACTIVE OUTPUT & DSP", 76.0, 650.0, 340.0, 22.0, 13.5, true, Align::Left, c.ink_sub);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(active_sink, 34), 56.0, 682.0, WF - 112.0, 28.0, 18.0, true, Align::Left, c.ink);
            let dsp_txt = if data.audio.easyeffects.running {
                format!("EasyEffects: {} ({})", if data.audio.easyeffects.bypassed { "Bypassed" } else { "Active" }, trim_chars(&data.audio.easyeffects.active_preset, 20))
            } else {
                "EasyEffects: Not running".into()
            };
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &dsp_txt, 56.0, 714.0, WF - 112.0, 22.0, 14.0, false, Align::Left, c.accent);

            draw_pill_btn(st, pm, HitRect::new(30.0, 780.0, WF - 60.0, 64.0), "Open ROG Ally EQ Pad", true, c.accent, c, PocketHit::RealOpenPanel("eqpad"));
            draw_pill_btn(st, pm, HitRect::new(30.0, 862.0, WF - 60.0, 58.0), "Open Now Playing Control Hub", false, c.accent2, c, PocketHit::RealOpenPanel("hub"));
        }
        SettingsPage::Display => {
            let br_pct = data.laptop.backlight.percent.clamp(0, 100) as i32;
            draw_sekai_card(pm, 30.0, 188.0, WF - 60.0, 142.0, 24.0, c.skia);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("LAPTOP BRIGHTNESS · {br_pct}%"), 54.0, 206.0, 340.0, 22.0, 13.5, true, Align::Left, c.ink_sub);
            draw_slanted_gauge(pm, 54.0, 236.0, WF - 108.0, 20.0, (br_pct as f32 / 100.0).clamp(0.05, 1.0), c.skia.yellow, c.skia);
            for (i, (pct, lbl)) in [(25u8, "25%"), (50, "50%"), (75, "75%"), (100, "100%")].into_iter().enumerate() {
                draw_pill_btn(st, pm, HitRect::new(48.0 + (i as f32) * 142.0, 270.0, 132.0, 42.0), lbl, (br_pct - i32::from(pct)).abs() <= 12, c.skia.yellow, c, PocketHit::ShadeBrightness(pct));
            }

            draw_toggle_card(st, pm, 344.0, "Night Light (Real)", "Warm screen color temperature", data.sysctl.night_light_on, c, PocketHit::ShadeToggleNightLight);
            draw_toggle_card(st, pm, 456.0, "Caffeine / Stay Awake", "Prevent screen idle & auto-suspend", data.sysctl.caffeine_on, c, PocketHit::ShadeToggleCaffeine);

            draw_section_lbl(st, pm, "PHONE WALLPAPER", 34.0, 574.0, c);
            for (i, wp) in PhoneWallpaper::ALL.into_iter().enumerate() {
                let bx = 34.0 + ((i % 3) as f32) * 198.0;
                let by = 602.0 + ((i / 3) as f32) * 56.0;
                draw_pill_btn(st, pm, HitRect::new(bx, by, 188.0, 46.0), wp.label(), st.persist.wallpaper == wp, c.accent, c, PocketHit::SettingsWallpaper(wp));
            }

            draw_section_lbl(st, pm, "3D CHASSIS ANGLE & SIDE", 34.0, 728.0, c);
            for (i, pr) in [PhonePosePreset::RightTilt, PhonePosePreset::LeftTilt, PhonePosePreset::Flat].into_iter().enumerate() {
                draw_pill_btn(st, pm, HitRect::new(34.0 + (i as f32) * 198.0, 756.0, 188.0, 46.0), pr.label(), st.persist.pose_preset == pr, c.accent2, c, PocketHit::SettingsPose(pr));
            }
            for (i, pos) in [PhonePosition::Left, PhonePosition::Center, PhonePosition::Right].into_iter().enumerate() {
                draw_pill_btn(st, pm, HitRect::new(34.0 + (i as f32) * 198.0, 812.0, 188.0, 44.0), pos.label(), st.persist.position == pos, c.green, c, PocketHit::SettingsPosition(pos));
            }

            draw_toggle_card(st, pm, 872.0, "Phone Enamel Dark Mode", "Toggle WibuPhone interior Dark / Light", st.persist.dark_mode, c, PocketHit::SettingsToggleDark);
            draw_toggle_card(st, pm, 984.0, "Phone Lock Screen", "Require fingerprint tap when opened", st.persist.lock_screen_enabled, c, PocketHit::SettingsToggleLockScreen);
        }
        SettingsPage::Shell => {
            draw_section_lbl(st, pm, "SHELL THEME MODE (REAL)", 34.0, 190.0, c);
            for (i, (val, lbl)) in [("dark", "Dark"), ("darker", "Darker"), ("light", "Light")].into_iter().enumerate() {
                draw_pill_btn(st, pm, HitRect::new(34.0 + (i as f32) * 198.0, 220.0, 188.0, 50.0), lbl, data.shell_cfg.theme_mode == val, c.accent, c, PocketHit::RealCfgThemeMode(val.into()));
            }
            draw_section_lbl(st, pm, "TOP BAR STYLE", 34.0, 290.0, c);
            for (i, (val, lbl)) in [("float", "Float"), ("capsule", "Capsule"), ("straight", "Straight"), ("glass", "Glass")].into_iter().enumerate() {
                draw_pill_btn(st, pm, HitRect::new(34.0 + (i as f32) * 148.0, 320.0, 138.0, 48.0), lbl, data.shell_cfg.bar_style == val, c.accent2, c, PocketHit::RealCfgBarStyle(val.into()));
            }
            draw_section_lbl(st, pm, "DOCK POSITION", 34.0, 388.0, c);
            for (i, (val, lbl)) in [("left", "Left"), ("right", "Right"), ("bottom", "Bottom")].into_iter().enumerate() {
                draw_pill_btn(st, pm, HitRect::new(34.0 + (i as f32) * 198.0, 418.0, 188.0, 48.0), lbl, data.shell_cfg.dock_position == val, c.green, c, PocketHit::RealCfgDockPos(val.into()));
            }
            draw_section_lbl(st, pm, "LOCKSCREEN STYLE", 34.0, 486.0, c);
            for (i, (val, lbl)) in [("gacha", "Gacha Card"), ("poster", "Calendar Poster")].into_iter().enumerate() {
                draw_pill_btn(st, pm, HitRect::new(34.0 + (i as f32) * 298.0, 516.0, 286.0, 48.0), lbl, data.shell_cfg.lock_style == val, c.lavender, c, PocketHit::RealCfgLockStyle(val.into()));
            }
            draw_toggle_card(st, pm, 584.0, "Auto-Show Top Bar", "Reveal bar when cursor hits top edge", data.shell_cfg.auto_show_bar, c, PocketHit::RealCfgToggleAutoBar);
            draw_toggle_card(st, pm, 696.0, "Auto-Show Dock", "Reveal dock when cursor hits dock edge", data.shell_cfg.auto_show_dock, c, PocketHit::RealCfgToggleAutoDock);
            draw_toggle_card(st, pm, 808.0, "24-Hour Clock & Seconds", "Click toggles 24h · toggle seconds below", data.shell_cfg.clock_24h, c, PocketHit::RealCfgToggleClock24h);
            draw_pill_btn(st, pm, HitRect::new(34.0, 922.0, 186.0, 48.0), if data.shell_cfg.clock_seconds { "Sec: ON" } else { "Sec: OFF" }, data.shell_cfg.clock_seconds, c.yellow, c, PocketHit::RealCfgToggleClockSec);
            draw_pill_btn(st, pm, HitRect::new(232.0, 922.0, 190.0, 48.0), if data.shell_cfg.desktop_widgets_enabled { "Widgets: ON" } else { "Widgets: OFF" }, data.shell_cfg.desktop_widgets_enabled, c.accent, c, PocketHit::RealCfgToggleWidgets);
            draw_pill_btn(st, pm, HitRect::new(434.0, 922.0, 186.0, 48.0), if data.shell_cfg.updates_check_aur { "AUR: ON" } else { "AUR: OFF" }, data.shell_cfg.updates_check_aur, c.green, c, PocketHit::RealCfgToggleAur);

            draw_pill_btn(st, pm, HitRect::new(34.0, 992.0, 286.0, 56.0), "Wallpaper Studio", true, c.accent, c, PocketHit::RealOpenPanel("wallpapers"));
            draw_pill_btn(st, pm, HitRect::new(334.0, 992.0, 286.0, 56.0), "Keybinds Cheatsheet", false, c.accent2, c, PocketHit::RealOpenPanel("keybinds"));
        }
        SettingsPage::Battery => {
            let cap = data.laptop.power_supply.battery_capacity.clamp(0, 100);
            let ac = data.laptop.power_supply.ac_online;
            draw_sekai_card(pm, 34.0, 188.0, WF - 68.0, 210.0, 28.0, c.skia);
            draw_sticker_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{cap}%"), 40.0, 206.0, WF - 80.0, 76.0, 62.0, 70.0, Align::Center, c.skia.number_fill_text, to_text(c.skia.ring_white), to_text(c.skia.line));
            draw_slanted_gauge(pm, 78.0, 294.0, WF - 156.0, 22.0, (cap as f32 / 100.0).clamp(0.03, 1.0), if ac { c.skia.green } else if cap <= 20 { c.skia.coral } else { c.skia.accent_mint }, c.skia);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, if ac { "AC Connected · Charging" } else { "Discharging on Battery" }, 40.0, 332.0, WF - 80.0, 26.0, 18.0, true, Align::Center, c.ink);
            let cpu_t = if data.laptop.telemetry.cpu_temp >= 0 {
                format!("CPU {}°C", data.laptop.telemetry.cpu_temp)
            } else {
                "CPU N/A".into()
            };
            let fan_t = if data.laptop.telemetry.cpu_fan >= 0 {
                format!(" · Fan {} RPM", data.laptop.telemetry.cpu_fan)
            } else {
                String::new()
            };
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{cpu_t}{fan_t} · Limits {}–{}%", data.laptop.battery.charge_start, data.laptop.battery.charge_end), 40.0, 364.0, WF - 80.0, 22.0, 13.8, false, Align::Center, c.ink_sub);

            draw_section_lbl(st, pm, "POWER PROFILE (REAL)", 34.0, 420.0, c);
            let cur_mode = data.laptop.mode.to_ascii_lowercase();
            for (i, (m, lbl, col)) in [("battery", "Saver", c.green), ("balanced", "Balanced", c.accent), ("performance", "Perf", c.coral)].into_iter().enumerate() {
                let act = cur_mode.contains(m) || (m == "battery" && (cur_mode.contains("quiet") || cur_mode.contains("saver")));
                draw_pill_btn(st, pm, HitRect::new(34.0 + (i as f32) * 198.0, 450.0, 188.0, 58.0), lbl, act, col, c, PocketHit::RealPowerMode(m.into()));
            }
            draw_section_lbl(st, pm, "FAN CONTROL (REAL)", 34.0, 530.0, c);
            let cur_fan = data.laptop.fan_mode.to_ascii_lowercase();
            for (i, (fm, lbl)) in [("balanced", "Auto"), ("silent", "Silent"), ("max", "Turbo")].into_iter().enumerate() {
                draw_pill_btn(st, pm, HitRect::new(34.0 + (i as f32) * 198.0, 560.0, 188.0, 54.0), lbl, cur_fan.contains(fm), c.lavender, c, PocketHit::RealFanMode(fm.into()));
            }
            if data.laptop.keyboard.fn_lock_supported {
                draw_toggle_card(st, pm, 640.0, "Hardware Fn Lock", "Toggle primary F1–F12 key behavior", data.laptop.keyboard.fn_lock, c, PocketHit::RealToggleFnLock);
            }
            draw_sekai_card(pm, 34.0, 766.0, WF - 68.0, 146.0, 24.0, c.skia);
            let pwr_t = if data.laptop.telemetry.cpu_power_w >= 0.0 {
                format!("{:.1}W", data.laptop.telemetry.cpu_power_w)
            } else {
                "N/A".into()
            };
            let gpu_t = match (data.laptop.telemetry.gpu_temp >= 0, data.laptop.telemetry.gpu_clock_mhz >= 0) {
                (true, true) => format!("{}°C / {} MHz", data.laptop.telemetry.gpu_temp, data.laptop.telemetry.gpu_clock_mhz),
                (true, false) => format!("{}°C (idle)", data.laptop.telemetry.gpu_temp),
                (false, true) => format!("{} MHz", data.laptop.telemetry.gpu_clock_mhz),
                (false, false) => "N/A".into(),
            };
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("CPU Power: {pwr_t}  ·  GPU: {gpu_t}"), 56.0, 804.0, WF - 112.0, 26.0, 16.5, true, Align::Left, c.ink);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("Active Profile: {}", data.laptop.active_profile_name), 56.0, 846.0, WF - 112.0, 24.0, 14.5, false, Align::Left, c.accent);
        }
        SettingsPage::Storage => {
            let used = st.real_sys.disk_used_gb;
            let total = st.real_sys.disk_total_gb.max(1.0);
            let frac = (used / total).clamp(0.03, 1.0);
            let cr = HitRect::new(34.0, 196.0, WF - 68.0, 196.0);
            draw_sekai_card(pm, cr.x, cr.y, cr.w, cr.h, 26.0, c.skia);
            draw_sticker_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{used:.1} / {total:.0} GB"), cr.x + 24.0, cr.y + 22.0, cr.w - 48.0, 44.0, 32.0, 38.0, Align::Left, c.skia.number_fill_text, to_text(c.skia.ring_white), to_text(c.skia.line));
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, "Real Root Filesystem (df /)", cr.x + 24.0, cr.y + 72.0, 360.0, 24.0, 15.0, false, Align::Left, c.ink_sub);
            draw_slanted_gauge(pm, cr.x + 24.0, cr.y + 118.0, cr.w - 48.0, 26.0, frac, if frac > 0.85 { c.skia.coral } else { c.skia.accent_mint }, c.skia);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{:.1}% used · {:.1} GB free", frac * 100.0, (total - used).max(0.0)), cr.x + 24.0, cr.y + 154.0, cr.w - 48.0, 22.0, 14.0, true, Align::Left, c.accent);

            let mem_frac = if st.real_sys.mem_total_gb > 0.0 {
                (st.real_sys.mem_used_gb / st.real_sys.mem_total_gb).clamp(0.03, 1.0)
            } else {
                0.0
            };
            draw_sekai_card(pm, 34.0, 414.0, WF - 68.0, 140.0, 24.0, c.skia);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, "REAL SYSTEM MEMORY (RAM)", 58.0, 434.0, 360.0, 22.0, 13.5, true, Align::Left, c.ink_sub);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{:.2} / {:.2} GB", st.real_sys.mem_used_gb, st.real_sys.mem_total_gb), 58.0, 464.0, WF - 116.0, 30.0, 22.0, true, Align::Left, c.ink);
            draw_slanted_gauge(pm, 58.0, 506.0, WF - 116.0, 22.0, mem_frac, c.skia.accent_cyan, c.skia);

            draw_sekai_card(pm, 34.0, 578.0, WF - 68.0, 96.0, 22.0, c.skia);
            draw_diamond(pm, 64.0, 626.0, 7.0, c.skia.yellow, Some(c.skia.line));
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, "Wibu-Shell Cache (~/.cache/wibu-shell)", 86.0, 598.0, 480.0, 26.0, 16.5, true, Align::Left, c.ink);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{:.1} MB total (thumbnails & temp frames)", st.real_sys.cache_mb), 86.0, 630.0, 480.0, 22.0, 14.0, false, Align::Left, c.ink_sub);

            draw_pill_btn(st, pm, HitRect::new(34.0, 704.0, 286.0, 58.0), "Refresh Stats", false, c.accent2, c, PocketHit::RealRefreshStorage);
            draw_pill_btn(st, pm, HitRect::new(334.0, 704.0, 286.0, 58.0), "Clean Temp Cache", true, c.accent, c, PocketHit::SettingsCleanCache);
            draw_pill_btn(st, pm, HitRect::new(34.0, 782.0, WF - 68.0, 56.0), "Open Clipboard Studio", false, c.lavender, c, PocketHit::RealOpenPanel("clipboard"));
        }
        SettingsPage::About => {
            let hero = HitRect::new(34.0, 188.0, WF - 68.0, 148.0);
            draw_sekai_plate(pm, hero.x, hero.y, hero.w, hero.h, 28.0, c.skia.accent_mint, c.skia.accent_cyan, c.skia);
            draw_sticker_text(&mut st.font_system, &mut st.swash_cache, pm, "WibuOS 4.0", hero.x, hero.y + 24.0, hero.w, 54.0, 42.0, 48.0, Align::Center, c.skia.number_fill_text, to_text(c.skia.ring_white), to_text(c.skia.line));
            draw_text(
                &mut st.font_system,
                &mut st.swash_cache,
                pm,
                if st.persist.dev_mode {
                    "Developer Mode Active! (Tap 5x Easter Egg)"
                } else {
                    "Real Desktop Bridge · Tap 5x for Dev Mode"
                },
                hero.x + 20.0,
                hero.y + 92.0,
                hero.w - 40.0,
                26.0,
                15.0,
                true,
                Align::Center,
                c.on_accent,
            );
            st.hits.push((hero, PocketHit::SettingsAboutTap));

            let rows = [
                ("Host", format!("{}@{}", st.real_sys.user, st.real_sys.hostname)),
                ("Kernel", if st.real_sys.kernel.is_empty() { "Linux Wayland".into() } else { st.real_sys.kernel.clone() }),
                ("CPU", if st.real_sys.cpu_model.is_empty() { "Unknown".into() } else { trim_chars(&st.real_sys.cpu_model, 48) }),
                ("Niri Session", format!("{} workspaces · {} open windows", data.niri.workspaces.len(), data.niri.windows.len())),
                ("UI Engine", "Rust + Iced Wayland + tiny-skia".to_string()),
            ];
            let mut ay = 356.0;
            for (k, v) in rows {
                draw_sekai_card(pm, 34.0, ay, WF - 68.0, 74.0, 20.0, c.skia);
                draw_text(&mut st.font_system, &mut st.swash_cache, pm, k, 56.0, ay + 12.0, 500.0, 20.0, 13.0, true, Align::Left, c.ink_sub);
                draw_text(&mut st.font_system, &mut st.swash_cache, pm, &v, 56.0, ay + 36.0, WF - 116.0, 26.0, 17.5, true, Align::Left, c.ink);
                ay += 86.0;
            }
            draw_section_lbl(st, pm, "REAL SYSTEM ACTIONS", 34.0, 804.0, c);
            draw_pill_btn(st, pm, HitRect::new(34.0, 834.0, 286.0, 56.0), "Reload Niri", false, c.accent, c, PocketHit::RealReloadNiri);
            draw_pill_btn(st, pm, HitRect::new(334.0, 834.0, 286.0, 56.0), "Lock Desktop", true, c.coral, c, PocketHit::RealLockDesktop);
            draw_pill_btn(st, pm, HitRect::new(34.0, 906.0, 286.0, 56.0), "System Monitor", false, c.accent2, c, PocketHit::RealOpenPanel("monitor"));
            draw_pill_btn(st, pm, HitRect::new(334.0, 906.0, 286.0, 56.0), "Power Menu", false, c.yellow, c, PocketHit::RealOpenPanel("powermenu"));
        }
    }
}

// ---------------------------------------------------------------------------
// App 2: WibuChat (NPC Messenger)
// ---------------------------------------------------------------------------

fn draw_app_chat(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    if let Some(tid) = st.active_chat {
        let Some(th) = st.persist.chats.get(tid).cloned() else {
            st.active_chat = None;
            return;
        };
        let typing = st
            .pending_reply
            .as_ref()
            .map(|p| p.thread_idx == tid)
            .unwrap_or(false);
        let sub = if typing {
            "typing…".to_string()
        } else {
            th.status.clone()
        };
        draw_app_header(st, pm, &th.name, &sub, Some(PocketHit::ChatBackList), c);

        // Chat bubbles (last 6 messages)
        let mut by = 192.0;
        let skip = th.messages.len().saturating_sub(6);
        for m in th.messages.iter().skip(skip) {
            let bw = 446.0;
            let bx = if m.from_me { WF - 30.0 - bw } else { 30.0 };
            let bh = if m.text.chars().count() > 36 { 104.0 } else { 78.0 };
            let fg = if m.from_me { c.on_accent } else { c.ink };
            if m.from_me {
                draw_sekai_pill(pm, bx, by, bw, bh, 22.0, true, false, c.skia.accent_mint, c.skia);
            } else {
                draw_sekai_card(pm, bx, by, bw, bh, 22.0, c.skia);
            }
            draw_text(
                &mut st.font_system,
                &mut st.swash_cache,
                pm,
                &m.text,
                bx + 18.0,
                by + 12.0,
                bw - 36.0,
                bh - 34.0,
                16.5,
                false,
                Align::Left,
                fg,
            );
            draw_text(
                &mut st.font_system,
                &mut st.swash_cache,
                pm,
                &m.time,
                bx + 18.0,
                by + bh - 26.0,
                bw - 36.0,
                18.0,
                11.5,
                true,
                Align::Right,
                with_alpha(fg, 185),
            );
            by += bh + 14.0;
            if by > 880.0 {
                break;
            }
        }
        if typing {
            let ty = by.min(890.0);
            draw_sekai_card(pm, 30.0, ty, 152.0, 44.0, 20.0, c.skia);
            draw_diamond(pm, 52.0, ty + 21.0, 4.5, c.skia.accent_mint, None);
            draw_diamond(pm, 70.0, ty + 21.0, 4.5, c.skia.accent_cyan, None);
            draw_diamond(pm, 88.0, ty + 21.0, 4.5, c.skia.accent_alt, None);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, "typing", 104.0, ty + 11.0, 68.0, 22.0, 14.0, true, Align::Left, c.accent);
        }

        // Quick-Reply chips
        let replies = quick_replies_for(tid);
        let qy = 978.0;
        let qw = (WF - 76.0) / 3.0;
        for (i, &rep) in replies.iter().take(3).enumerate() {
            draw_pill_btn(
                st,
                pm,
                HitRect::new(28.0 + (i as f32) * (qw + 10.0), qy, qw, 48.0),
                &trim_chars(rep, 13),
                false,
                c.accent,
                c,
                PocketHit::ChatQuickReply(i),
            );
        }

        // Input bar + Send
        let ir = HitRect::new(28.0, 1044.0, WF - 128.0, 68.0);
        draw_sekai_card(pm, ir.x, ir.y, ir.w, ir.h, 22.0, c.skia);
        let show = if st.chat_input.is_empty() {
            "Type message + Enter…".to_string()
        } else {
            format!("{}|", st.chat_input)
        };
        draw_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            &show,
            ir.x + 18.0,
            ir.y + 20.0,
            ir.w - 36.0,
            28.0,
            17.0,
            false,
            Align::Left,
            if st.chat_input.is_empty() { c.ink_sub } else { c.ink },
        );
        let sr = HitRect::new(WF - 88.0, 1044.0, 62.0, 68.0);
        draw_sekai_pill(pm, sr.x, sr.y, sr.w, sr.h, 22.0, true, st.hover_hit == PocketHit::ChatSend, c.skia.accent_mint, c.skia);
        draw_icon(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            "\u{e163}",
            sr.x,
            sr.y + 18.0,
            sr.w,
            34.0,
            26.0,
            c.on_accent,
        );
        st.hits.push((sr, PocketHit::ChatSend));
    } else {
        draw_app_header(st, pm, "WibuChat", "5 active contacts · NPC auto-reply", None, c);
        let threads = st.persist.chats.clone();
        let mut cy = 190.0;
        for (idx, th) in threads.iter().enumerate() {
            let r = HitRect::new(28.0, cy, WF - 56.0, 120.0);
            let hov = st.hover_hit == PocketHit::ChatOpenThread(idx);
            draw_sekai_card(pm, r.x, r.y, r.w, r.h, 24.0, c.skia);
            if hov {
                fill_rounded_rect(pm, r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 10.0, 20.0, with_alpha(c.skia.accent_mint, 26));
            }
            let acol = accent_by_idx(th.accent_idx, c);
            draw_sekai_pill(pm, r.x + 18.0, r.y + 26.0, 68.0, 68.0, 34.0, true, false, acol, c.skia);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &th.avatar_char, r.x + 18.0, r.y + 38.0, 68.0, 44.0, 30.0, true, Align::Center, c.on_accent);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &th.name, r.x + 104.0, r.y + 22.0, 340.0, 28.0, 21.0, true, Align::Left, c.ink);
            let last = th.messages.last().map(|m| m.text.as_str()).unwrap_or("");
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(last, 36), r.x + 104.0, r.y + 60.0, 390.0, 26.0, 15.5, false, Align::Left, c.ink_sub);
            if th.unread > 0 {
                draw_sekai_pill(pm, r.x + r.w - 56.0, r.y + 42.0, 36.0, 36.0, 18.0, true, false, c.skia.accent_mint, c.skia);
                draw_text(&mut st.font_system, &mut st.swash_cache, pm, &th.unread.to_string(), r.x + r.w - 56.0, r.y + 48.0, 36.0, 24.0, 15.5, true, Align::Center, c.on_accent);
            }
            st.hits.push((r, PocketHit::ChatOpenThread(idx)));
            cy += 134.0;
        }
    }
}

// ---------------------------------------------------------------------------
// App 3: Telepon (Dialer + Secret USSD + Fake Call)
// ---------------------------------------------------------------------------

fn draw_app_dialer(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    if let Some(call) = st.active_call.clone() {
        fill_vgrad(pm, 0.0, 0.0, WF, HF, mix_c(c.skia.chip_fill, c.skia.accent_cyan, 0.16), c.skia.chip_fill);
        let secs = call.started_at.elapsed().as_secs();
        let timer = format!("{:02}:{:02}", secs / 60, secs % 60);
        // Double-ring pulsing avatar medallion
        fill_circle(pm, WF * 0.5, 310.0, 108.0, with_alpha(c.skia.accent_mint, 44));
        draw_sekai_pill(pm, WF * 0.5 - 82.0, 228.0, 164.0, 164.0, 82.0, true, false, c.skia.accent_mint, c.skia);
        let init = call.name.chars().next().unwrap_or('W').to_string();
        draw_sticker_text(&mut st.font_system, &mut st.swash_cache, pm, &init, WF * 0.5 - 60.0, 272.0, 120.0, 76.0, 62.0, 70.0, Align::Center, c.skia.number_fill_text, to_text(c.skia.ring_white), to_text(c.skia.line));
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, &call.name, 40.0, 446.0, WF - 80.0, 44.0, 34.0, true, Align::Center, c.skia.ring_white);
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{} · {timer}", call.number), 40.0, 498.0, WF - 80.0, 30.0, 20.0, true, Align::Center, c.skia.accent_mint);

        // Live NPC voice subtitle card
        let lines = [
            "\"Hey! Can you hear me clearly?\"",
            "\"Your Niri desktop is looking super sharp~\"",
            "\"Try secret dial code *#1337# sometime!\"",
            "\"Alright, keep shipping awesome code!\"",
        ];
        let line = lines[((secs / 3) as usize) % lines.len()];
        draw_sekai_card(pm, 44.0, 580.0, WF - 88.0, 104.0, 24.0, c.skia);
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, line, 66.0, 610.0, WF - 132.0, 64.0, 18.0, true, Align::Center, c.ink);

        // Call action buttons
        draw_pill_btn(st, pm, HitRect::new(96.0, 770.0, 210.0, 70.0), if call.muted { "Mic: MUTE" } else { "Mic: ON" }, call.muted, c.yellow, c, PocketHit::CallToggleMute);
        draw_pill_btn(st, pm, HitRect::new(WF - 306.0, 770.0, 210.0, 70.0), if call.speaker { "Speaker: ON" } else { "Speaker" }, call.speaker, c.accent, c, PocketHit::CallToggleSpeaker);

        // Double-ring Hangup button
        let hr = HitRect::new(WF * 0.5 - 56.0, 910.0, 112.0, 112.0);
        draw_sekai_pill(pm, hr.x, hr.y, hr.w, hr.h, 56.0, true, st.hover_hit == PocketHit::CallHangup, c.skia.coral, c.skia);
        draw_icon(&mut st.font_system, &mut st.swash_cache, pm, "\u{e0b1}", hr.x, hr.y + 28.0, 112.0, 56.0, 44.0, c.on_accent);
        st.hits.push((hr, PocketHit::CallHangup));
        return;
    }

    draw_app_header(st, pm, "Phone", "Try *#06# · *#1337# · 911 or contacts", None, c);

    // Quick contacts strip
    let qcontacts = [("Ibuki", 0), ("Miku AI", 1), ("Courier", 2)];
    for (i, (nm, idx)) in qcontacts.into_iter().enumerate() {
        draw_pill_btn(
            st,
            pm,
            HitRect::new(34.0 + (i as f32) * 198.0, 188.0, 188.0, 54.0),
            &format!("☎ {nm}"),
            false,
            c.green,
            c,
            PocketHit::DialQuickContact(idx),
        );
    }

    // Dialed number readout
    draw_sekai_card(pm, 34.0, 266.0, WF - 68.0, 94.0, 24.0, c.skia);
    let show = if st.dial_input.is_empty() {
        "Enter number…".to_string()
    } else {
        st.dial_input.clone()
    };
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &show,
        50.0,
        290.0,
        WF - 100.0,
        52.0,
        36.0,
        true,
        Align::Center,
        if st.dial_input.is_empty() { c.ink_sub } else { c.ink },
    );

    // 3×4 Double-Ring Tactile Keycaps
    let keys = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '*', '0', '#'];
    for (i, ch) in keys.into_iter().enumerate() {
        let col = i % 3;
        let row = i / 3;
        let kx = 74.0 + (col as f32) * 176.0;
        let ky = 392.0 + (row as f32) * 136.0;
        let r = HitRect::new(kx, ky, 154.0, 114.0);
        let hit = PocketHit::DialKey(ch);
        let hov = st.hover_hit == hit;
        draw_sekai_pill(pm, r.x, r.y, r.w, r.h, 28.0, hov, hov, c.skia.accent_mint, c.skia);
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, &ch.to_string(), r.x, r.y + 30.0, r.w, 54.0, 40.0, true, Align::Center, if hov { c.on_accent } else { c.skia.ring_white });
        st.hits.push((r, hit));
    }

    // Call & Backspace double-ring pills
    let cr = HitRect::new(WF * 0.5 - 76.0, 956.0, 152.0, 112.0);
    draw_sekai_pill(pm, cr.x, cr.y, cr.w, cr.h, 38.0, true, st.hover_hit == PocketHit::DialCall, c.skia.green, c.skia);
    draw_icon(&mut st.font_system, &mut st.swash_cache, pm, "\u{e0b0}", cr.x, cr.y + 30.0, cr.w, 54.0, 44.0, c.on_accent);
    st.hits.push((cr, PocketHit::DialCall));

    let br = HitRect::new(WF - 188.0, 976.0, 114.0, 74.0);
    draw_sekai_pill(pm, br.x, br.y, br.w, br.h, 24.0, false, st.hover_hit == PocketHit::DialBackspace, c.skia.coral, c.skia);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, "⌫", br.x, br.y + 18.0, br.w, 40.0, 28.0, true, Align::Center, c.skia.ring_white);
    st.hits.push((br, PocketHit::DialBackspace));
}

fn draw_ussd_modal(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    title: &str,
    body: &str,
    c: OsColors,
) {
    fill_rect(pm, 0.0, 0.0, WF, HF, rgba(0, 0, 0, 165));
    let r = HitRect::new(56.0, 390.0, WF - 112.0, 320.0);
    draw_sekai_card(pm, r.x, r.y, r.w, r.h, 28.0, c.skia);
    draw_sekai_plate(pm, r.x + 8.0, r.y + 8.0, r.w - 16.0, 62.0, 20.0, c.skia.accent_mint, c.skia.accent_cyan, c.skia);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, title, r.x + 26.0, r.y + 24.0, r.w - 52.0, 34.0, 22.0, true, Align::Center, c.on_accent);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, body, r.x + 28.0, r.y + 98.0, r.w - 56.0, 120.0, 17.5, false, Align::Center, c.ink);
    draw_pill_btn(st, pm, HitRect::new(r.x + 120.0, r.y + 242.0, r.w - 240.0, 52.0), "Awesome!", true, c.accent, c, PocketHit::NavBack);
}

// ---------------------------------------------------------------------------
// App 4: SekaiGram (Fake Social Feed)
// ---------------------------------------------------------------------------

fn draw_app_gram(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    draw_app_header(st, pm, "SekaiGram", "Scroll with wheel · Tap ♥ Like", None, c);
    draw_pill_btn(st, pm, HitRect::new(WF - 156.0, 102.0, 126.0, 44.0), "Refresh", true, c.accent, c, PocketHit::GramRefresh);

    let posts = st.gram_posts.clone();
    let mut py = 186.0 - st.gram_scroll;
    for (idx, p) in posts.iter().enumerate() {
        let card_h = 446.0;
        if py + card_h > 170.0 && py < HF - 64.0 {
            let r = HitRect::new(28.0, py, WF - 56.0, card_h);
            draw_sekai_card(pm, r.x, r.y, r.w, r.h, 24.0, c.skia);

            // Author row
            draw_sekai_pill(pm, r.x + 16.0, r.y + 14.0, 40.0, 40.0, 20.0, true, false, accent_by_idx(p.scene_kind, c), c.skia);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &p.author, r.x + 68.0, r.y + 14.0, 320.0, 24.0, 17.5, true, Align::Left, c.ink);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &p.handle, r.x + 68.0, r.y + 38.0, 260.0, 20.0, 13.5, false, Align::Left, c.ink_sub);

            // Procedural vector artwork "photo"
            let pr = HitRect::new(r.x + 16.0, r.y + 68.0, r.w - 32.0, 236.0);
            draw_procedural_scene(pm, pr, p.scene_kind, c);
            draw_diamond(pm, pr.x + pr.w - 22.0, pr.y + 22.0, 7.0, c.skia.yellow, Some(c.skia.line));

            // Like & Save double-ring pills
            let lr = HitRect::new(r.x + 18.0, r.y + 316.0, 146.0, 44.0);
            draw_pill_btn(
                st,
                pm,
                lr,
                &format!("{}  {}", if p.liked { "♥" } else { "♡" }, p.likes),
                p.liked,
                c.coral,
                c,
                PocketHit::GramLike(idx),
            );

            let sr = HitRect::new(r.x + r.w - 134.0, r.y + 316.0, 116.0, 44.0);
            draw_pill_btn(st, pm, sr, if p.saved { "Saved" } else { "Save" }, p.saved, c.yellow, c, PocketHit::GramSave(idx));

            // Caption
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &p.caption, r.x + 20.0, r.y + 372.0, r.w - 40.0, 62.0, 15.5, false, Align::Left, c.ink);
        }
        py += card_h + 18.0;
    }
}

fn draw_procedural_scene(pm: &mut Pixmap, r: HitRect, kind: u8, c: OsColors) {
    let (top, bot) = match kind % 4 {
        0 => (rgba(24, 98, 120, 255), rgba(10, 22, 42, 255)),
        1 => (rgba(82, 32, 118, 255), rgba(14, 24, 48, 255)),
        2 => (rgba(154, 64, 52, 255), rgba(38, 18, 32, 255)),
        _ => (rgba(18, 92, 86, 255), rgba(10, 28, 36, 255)),
    };
    fill_vgrad_rounded(pm, r.x, r.y, r.w, r.h, 18.0, top, bot);
    match kind % 4 {
        0 => {
            // Glowing moon + mountain silhouette
            fill_circle(pm, r.x + r.w * 0.72, r.y + 68.0, 34.0, c.yellow);
            let mut pb = PathBuilder::new();
            pb.move_to(r.x, r.y + r.h);
            pb.line_to(r.x + r.w * 0.34, r.y + 92.0);
            pb.line_to(r.x + r.w * 0.65, r.y + 158.0);
            pb.line_to(r.x + r.w * 0.88, r.y + 108.0);
            pb.line_to(r.x + r.w, r.y + r.h);
            pb.close();
            if let Some(p) = pb.finish() {
                let mut paint = Paint::default();
                paint.set_color(rgba(8, 22, 34, 230));
                pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
        1 => {
            // Audiophile glowing EQ bars
            for i in 0..14 {
                let h = 36.0 + (((i * 37 + 19) % 120) as f32);
                let bx = r.x + 28.0 + (i as f32) * 36.0;
                fill_rounded_rect(pm, bx, r.y + r.h - 24.0 - h, 22.0, h, 8.0, if i % 2 == 0 { c.accent } else { c.lavender });
            }
        }
        2 => {
            // Cozy sunset horizon + ramen sun
            fill_circle(pm, r.x + r.w * 0.5, r.y + 126.0, 56.0, c.yellow);
            fill_rounded_rect(pm, r.x + 24.0, r.y + 148.0, r.w - 48.0, 68.0, 14.0, rgba(24, 12, 22, 220));
        }
        _ => {
            // Geometric SekaiPop cards
            fill_rounded_rect(pm, r.x + 48.0, r.y + 38.0, 220.0, 140.0, 22.0, with_alpha(c.accent, 210));
            fill_rounded_rect(pm, r.x + 190.0, r.y + 68.0, 240.0, 132.0, 22.0, with_alpha(c.coral, 200));
        }
    }
}

// ---------------------------------------------------------------------------
// App 5: WibuGacha (1x / 10x Simulator + 3★/4★/5★ SSR + Pity)
// ---------------------------------------------------------------------------

fn draw_app_gacha(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    draw_app_header(st, pm, "WibuGacha", "Free Gacha Simulator · Hard Pity 80", None, c);

    // WibuGem bar + Claim button
    draw_sekai_card(pm, 30.0, 184.0, WF - 60.0, 68.0, 20.0, c.skia);
    draw_diamond(pm, 54.0, 218.0, 7.0, c.skia.yellow, Some(c.skia.line));
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{} WibuGem", st.persist.wibugems), 72.0, 204.0, 280.0, 30.0, 21.0, true, Align::Left, c.yellow);
    draw_pill_btn(st, pm, HitRect::new(WF - 210.0, 194.0, 168.0, 48.0), "+1600 Claim", true, c.yellow, c, PocketHit::GachaClaimGems);

    // Halftone Event Banner Plate
    let br = HitRect::new(30.0, 268.0, WF - 60.0, 224.0);
    draw_sekai_plate(pm, br.x, br.y, br.w, br.h, 28.0, c.skia.yellow, c.skia.coral, c.skia);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, "★ LIMITED RATE-UP BANNER ★", br.x + 20.0, br.y + 22.0, br.w - 40.0, 24.0, 14.5, true, Align::Center, c.on_accent);
    draw_sticker_text(&mut st.font_system, &mut st.swash_cache, pm, "Arch-Chan EX & Miku", br.x + 18.0, br.y + 56.0, br.w - 36.0, 48.0, 30.0, 36.0, Align::Center, c.skia.number_fill_text, to_text(c.skia.ring_white), to_text(c.skia.line));
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        &format!("Pity {}/80 · Pulls {} · SSR {}", st.persist.gacha_pity, st.persist.gacha_total, st.persist.gacha_ssr.len()),
        br.x + 20.0,
        br.y + 120.0,
        br.w - 40.0,
        24.0,
        15.5,
        true,
        Align::Center,
        c.on_accent,
    );
    draw_slanted_gauge(
        pm,
        br.x + 34.0,
        br.y + 164.0,
        br.w - 68.0,
        22.0,
        (st.persist.gacha_pity as f32 / 80.0).clamp(0.03, 1.0),
        c.skia.accent_mint,
        c.skia,
    );

    // Pull Buttons
    draw_pill_btn(st, pm, HitRect::new(30.0, 512.0, 286.0, 74.0), "1x Pull (160)", false, c.accent, c, PocketHit::GachaPull1);
    draw_pill_btn(st, pm, HitRect::new(WF - 316.0, 512.0, 286.0, 74.0), "10x Pull (1600)", true, c.yellow, c, PocketHit::GachaPull10);

    // Results Grid
    if st.gacha_last.is_empty() {
        draw_sekai_card(pm, 30.0, 610.0, WF - 60.0, 480.0, 26.0, c.skia);
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, "Tap 1x or 10x Pull!\nGood luck rolling 5★ SSR!", 60.0, 800.0, WF - 120.0, 96.0, 21.0, true, Align::Center, c.ink_sub);
    } else {
        let items = st.gacha_last.clone();
        for (i, it) in items.iter().take(10).enumerate() {
            let col = i % 2;
            let row = i / 2;
            let rx = 30.0 + (col as f32) * 302.0;
            let ry = 608.0 + (row as f32) * 102.0;
            let rcol = match it.stars {
                5 => c.skia.yellow,
                4 => c.skia.lavender,
                _ => c.skia.accent_alt,
            };
            if it.stars == 5 {
                draw_sekai_plate(pm, rx, ry, 290.0, 90.0, 20.0, mix_c(rcol, c.skia.ring_white, 0.25), rcol, c.skia);
            } else {
                draw_sekai_card(pm, rx, ry, 290.0, 90.0, 20.0, c.skia);
            }
            let stars_lbl = match it.stars {
                5 => "★★★★★ SSR",
                4 => "★★★★ SR",
                _ => "★★★",
            };
            let title_fg = if it.stars == 5 { c.on_accent } else { c.ink };
            let sub_fg = if it.stars == 5 { with_alpha(c.on_accent, 210) } else { c.ink_sub };
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, stars_lbl, rx + 16.0, ry + 12.0, 250.0, 22.0, 14.0, true, Align::Left, if it.stars == 5 { c.on_accent } else { rcol });
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(&it.name, 22), rx + 16.0, ry + 38.0, 258.0, 26.0, 17.0, true, Align::Left, title_fg);
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(&it.tag, 26), rx + 16.0, ry + 64.0, 250.0, 20.0, 12.5, false, Align::Left, sub_fg);
        }
    }

    if st.gacha_flash > 0.01 {
        fill_rect(pm, 0.0, 76.0, WF, HF - 138.0, rgba(255, 240, 160, (st.gacha_flash * 120.0) as u8));
    }
}

// ---------------------------------------------------------------------------
// App 6: Playable Neon Snake Arcade
// ---------------------------------------------------------------------------

fn draw_app_snake(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    draw_app_header(st, pm, "Neon Snake", "Arrow / WASD or D-Pad below", None, c);

    // Score bar
    draw_sekai_card(pm, 34.0, 182.0, WF - 68.0, 56.0, 20.0, c.skia);
    draw_diamond(pm, WF * 0.5, 210.0, 6.0, c.skia.accent_mint, None);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("SCORE: {}", st.snake.score), 56.0, 198.0, 240.0, 28.0, 20.0, true, Align::Left, c.accent);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("BEST: {}", st.persist.snake_high_score), WF - 296.0, 198.0, 240.0, 28.0, 20.0, true, Align::Right, c.yellow);

    // Arena board (14×16 cells of 38px = 532×608) wrapped in SekaiPop enamel frame
    let cell = 38.0;
    let bw = (SNAKE_COLS as f32) * cell;
    let bh = (SNAKE_ROWS as f32) * cell;
    let bx = (WF - bw) * 0.5;
    let by = 254.0;
    draw_sekai_card(pm, bx - 10.0, by - 10.0, bw + 20.0, bh + 20.0, 24.0, c.skia);
    fill_rounded_rect(pm, bx - 2.0, by - 2.0, bw + 4.0, bh + 4.0, 16.0, c.skia.chip_fill);

    // Subtle theme-safe grid lines
    let grid_col = with_alpha(c.skia.surface_divider, 60);
    for gx in 1..SNAKE_COLS {
        fill_rect(pm, bx + (gx as f32) * cell, by, 1.0, bh, grid_col);
    }
    for gy in 1..SNAKE_ROWS {
        fill_rect(pm, bx, by + (gy as f32) * cell, bw, 1.0, grid_col);
    }

    // Food apple
    let fx = bx + (st.snake.food.0 as f32) * cell + cell * 0.5;
    let fy = by + (st.snake.food.1 as f32) * cell + cell * 0.5;
    fill_circle(pm, fx, fy, 13.0, c.skia.coral);
    fill_circle(pm, fx - 4.0, fy - 4.0, 4.0, c.skia.ring_white);

    // Snake body
    for (idx, &(sx, sy)) in st.snake.body.iter().enumerate() {
        let px = bx + (sx as f32) * cell + 3.0;
        let py = by + (sy as f32) * cell + 3.0;
        let col = if idx == 0 {
            c.skia.accent_mint
        } else {
            mix_c(c.skia.green, c.skia.accent_mint, 0.35)
        };
        fill_rounded_rect(pm, px, py, cell - 6.0, cell - 6.0, 9.0, col);
        if idx == 0 {
            stroke_rounded_rect(pm, px, py, cell - 6.0, cell - 6.0, 9.0, 1.6, c.skia.ring_white);
        }
    }

    // Start / Game Over overlay
    if !st.snake.playing {
        draw_sekai_card(pm, bx + 42.0, by + 196.0, bw - 84.0, 200.0, 26.0, c.skia);
        draw_sticker_text(
            &mut st.font_system,
            &mut st.swash_cache,
            pm,
            if st.snake.game_over { "GAME OVER!" } else { "NEON SNAKE" },
            bx + 54.0,
            by + 224.0,
            bw - 108.0,
            46.0,
            30.0,
            36.0,
            Align::Center,
            c.skia.number_fill_text,
            to_text(c.skia.ring_white),
            to_text(c.skia.line),
        );
        draw_pill_btn(
            st,
            pm,
            HitRect::new(bx + 126.0, by + 306.0, bw - 252.0, 62.0),
            if st.snake.game_over { "Play Again" } else { "Start Game" },
            true,
            if st.snake.game_over { c.skia.coral } else { c.skia.green },
            c,
            PocketHit::SnakeStart,
        );
    }

    // Tactile D-Pad below board
    let dy = 886.0;
    let cx = WF * 0.5;
    draw_pill_btn(st, pm, HitRect::new(cx - 58.0, dy, 116.0, 70.0), "▲", false, c.accent, c, PocketHit::SnakeDir(SnakeDir::Up));
    draw_pill_btn(st, pm, HitRect::new(cx - 190.0, dy + 82.0, 116.0, 70.0), "◀", false, c.accent, c, PocketHit::SnakeDir(SnakeDir::Left));
    draw_pill_btn(st, pm, HitRect::new(cx - 58.0, dy + 82.0, 116.0, 70.0), "▼", false, c.accent, c, PocketHit::SnakeDir(SnakeDir::Down));
    draw_pill_btn(st, pm, HitRect::new(cx + 74.0, dy + 82.0, 116.0, 70.0), "▶", false, c.accent, c, PocketHit::SnakeDir(SnakeDir::Right));
}

// ---------------------------------------------------------------------------
// App 7: Camera (Interactive Viewfinder + Filters + Mini Gallery)
// ---------------------------------------------------------------------------

fn draw_app_camera(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    fill_rect(pm, 0.0, 0.0, WF, HF, mix_c(c.skia.chip_fill, rgba(0, 0, 0, 255), 0.35));

    // Viewfinder area
    let vr = HitRect::new(24.0, 92.0, WF - 48.0, 690.0);
    let (top, bot) = match st.cam_filter {
        1 => (rgba(148, 58, 108, 255), rgba(32, 22, 68, 255)),
        2 => (rgba(14, 96, 68, 255), rgba(4, 24, 18, 255)),
        3 => (rgba(82, 86, 88, 255), rgba(18, 20, 22, 255)),
        _ => (rgba(24, 98, 112, 255), rgba(10, 28, 44, 255)),
    };
    fill_vgrad_rounded(pm, vr.x, vr.y, vr.w, vr.h, 28.0, top, bot);
    stroke_rounded_rect(pm, vr.x, vr.y, vr.w, vr.h, 28.0, 2.2, c.skia.ring_white);
    // Rule-of-thirds camera grid
    for k in 1..3 {
        let gx = vr.x + vr.w * (k as f32) / 3.0;
        let gy = vr.y + vr.h * (k as f32) / 3.0;
        fill_rect(pm, gx, vr.y + 18.0, 1.5, vr.h - 36.0, rgba(255, 255, 255, 42));
        fill_rect(pm, vr.x + 18.0, gy, vr.w - 36.0, 1.5, rgba(255, 255, 255, 42));
    }
    // Zoom-reactive centerpiece
    let zscale = [0.75, 1.0, 1.45][st.cam_zoom as usize];
    fill_circle(pm, WF * 0.5, vr.y + 270.0, 76.0 * zscale, with_alpha(c.yellow, 200));
    fill_rounded_rect(pm, WF * 0.5 - 120.0 * zscale, vr.y + 390.0, 240.0 * zscale, 130.0 * zscale, 26.0, rgba(8, 20, 26, 175));
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, "WibuCam Pro · AI 200MP", vr.x + 20.0, vr.y + 24.0, vr.w - 40.0, 24.0, 15.5, true, Align::Center, rgba(255, 255, 255, 220));

    // Focus reticle on tap
    if let Some((fx, fy, _)) = st.cam_focus {
        stroke_rounded_rect(pm, fx - 34.0, fy - 34.0, 68.0, 68.0, 12.0, 2.5, c.yellow);
    }
    st.hits.push((vr, PocketHit::CameraFocusTap((WF * 0.5) as u16, (vr.y + 340.0) as u16)));

    if st.cam_flash > 0.01 {
        fill_rounded_rect(pm, vr.x, vr.y, vr.w, vr.h, 28.0, rgba(255, 255, 255, (st.cam_flash * 210.0) as u8));
    }

    // Zoom selector (0.5x / 1x / 2x)
    for (i, lbl) in ["0.5×", "1×", "2×"].into_iter().enumerate() {
        draw_pill_btn(st, pm, HitRect::new(152.0 + (i as f32) * 120.0, 804.0, 108.0, 44.0), lbl, st.cam_zoom == i as u8, c.yellow, c, PocketHit::CameraLens(i as u8));
    }
    // Filter selector
    for (i, lbl) in ["Normal", "Anime", "CRT", "Mono"].into_iter().enumerate() {
        draw_pill_btn(st, pm, HitRect::new(36.0 + (i as f32) * 148.0, 864.0, 138.0, 46.0), lbl, st.cam_filter == i as u8, c.accent, c, PocketHit::CameraFilter(i as u8));
    }

    // Mini gallery card (left) + Double-ring Shutter Button (center) + Photo count (right)
    let gr = HitRect::new(56.0, 954.0, 96.0, 96.0);
    draw_sekai_card(pm, gr.x, gr.y, gr.w, gr.h, 22.0, c.skia);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("{}", st.persist.photos.len()), gr.x, gr.y + 22.0, gr.w, 34.0, 28.0, true, Align::Center, c.accent);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, "Photos", gr.x, gr.y + 60.0, gr.w, 22.0, 13.0, true, Align::Center, c.ink_sub);

    let sr = HitRect::new(WF * 0.5 - 58.0, 944.0, 116.0, 116.0);
    fill_circle(pm, WF * 0.5, 1002.0, 58.0, c.skia.line);
    fill_circle(pm, WF * 0.5, 1002.0, 54.0, c.skia.ring_white);
    fill_circle(pm, WF * 0.5, 1002.0, 44.0, if st.hover_hit == PocketHit::CameraShutter { c.skia.accent_mint } else { c.skia.chip_fill });
    fill_circle(pm, WF * 0.5, 1002.0, 38.0, c.skia.ring_white);
    st.hits.push((sr, PocketHit::CameraShutter));

    let last_lbl = st.persist.photos.first().map(|p| p.title.as_str()).unwrap_or("No photos yet");
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(last_lbl, 16), WF - 210.0, 954.0, 174.0, 24.0, 13.5, true, Align::Right, c.skia.ring_white);
    draw_pill_btn(st, pm, HitRect::new(WF - 196.0, 988.0, 160.0, 48.0), "Real Shot", true, c.skia.accent_mint, c, PocketHit::RealTakeShot);
}

// ---------------------------------------------------------------------------
// App 8: WibuStore (Virtual App Store w/ Animated Installer)
// ---------------------------------------------------------------------------

fn draw_app_store(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    draw_app_header(st, pm, "WibuStore", "Virtual app catalog · Zero malware", None, c);
    let items = st.store_items.clone();
    let mut sy = 196.0;
    for (idx, it) in items.iter().enumerate() {
        let r = HitRect::new(30.0, sy, WF - 60.0, 198.0);
        draw_sekai_card(pm, r.x, r.y, r.w, r.h, 24.0, c.skia);
        let col = accent_by_idx(idx as u8, c);
        draw_sekai_pill(pm, r.x + 20.0, r.y + 22.0, 74.0, 74.0, 20.0, true, false, col, c.skia);
        draw_icon(&mut st.font_system, &mut st.swash_cache, pm, "\u{e8cc}", r.x + 20.0, r.y + 38.0, 74.0, 44.0, 32.0, c.on_accent);
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(&it.name, 22), r.x + 112.0, r.y + 22.0, 300.0, 28.0, 19.5, true, Align::Left, c.ink);
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("★ {}  ·  {}", it.rating, it.size_lbl), r.x + 112.0, r.y + 54.0, 240.0, 22.0, 14.5, true, Align::Left, c.yellow);
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, &trim_chars(&it.desc, 64), r.x + 20.0, r.y + 108.0, r.w - 40.0, 42.0, 14.5, false, Align::Left, c.ink_sub);

        if let Some((inst_idx, prog)) = st.store_installing
            && inst_idx == idx
        {
            let px = r.x + 20.0;
            let pw = r.w - 40.0;
            // Label placed cleanly above the slanted gauge (never centered over two fills!)
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, &format!("Installing {}%…", (prog * 100.0) as u8), px, r.y + 142.0, pw, 20.0, 12.5, true, Align::Right, c.accent);
            draw_slanted_gauge(pm, px, r.y + 164.0, pw, 20.0, prog.clamp(0.05, 1.0), c.skia.accent_mint, c.skia);
        } else {
            draw_pill_btn(
                st,
                pm,
                HitRect::new(r.x + r.w - 154.0, r.y + 26.0, 134.0, 48.0),
                if it.installed { "Remove" } else { "Install" },
                !it.installed,
                if it.installed { c.coral } else { c.accent },
                c,
                PocketHit::StoreAction(idx),
            );
        }
        sy += 216.0;
    }
}

// ---------------------------------------------------------------------------
// App 9 & 10: Calculator & Notes
// ---------------------------------------------------------------------------

fn draw_app_calculator(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    draw_app_header(st, pm, "Calculator", "Use keyboard or tap buttons", None, c);

    // Double-ring Display screen + StickerText result
    draw_sekai_card(pm, 30.0, 190.0, WF - 60.0, 210.0, 26.0, c.skia);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &st.calc_expr, 52.0, 216.0, WF - 104.0, 40.0, 25.0, false, Align::Right, c.ink_sub);
    draw_sticker_text(&mut st.font_system, &mut st.swash_cache, pm, &st.calc_result, 52.0, 286.0, WF - 104.0, 82.0, 56.0, 64.0, Align::Right, c.skia.number_fill_text, to_text(c.skia.ring_white), to_text(c.skia.line));

    let keys: [[&str; 4]; 5] = [
        ["C", "⌫", "(", ")"],
        ["7", "8", "9", "/"],
        ["4", "5", "6", "*"],
        ["1", "2", "3", "-"],
        ["0", ".", "=", "+"],
    ];
    for (row, line) in keys.into_iter().enumerate() {
        for (col, k) in line.into_iter().enumerate() {
            let rx = 34.0 + (col as f32) * 149.0;
            let ry = 428.0 + (row as f32) * 136.0;
            let r = HitRect::new(rx, ry, 138.0, 122.0);
            let is_eq = k == "=";
            let is_op = matches!(k, "/" | "*" | "-" | "+" | "(" | ")");
            let is_clr = matches!(k, "C" | "⌫");
            let hit = PocketHit::CalcKey(k);
            let hov = st.hover_hit == hit;
            let accent = if is_eq {
                c.skia.accent_mint
            } else if is_clr {
                c.skia.coral
            } else if is_op {
                c.skia.accent_alt
            } else {
                c.skia.accent_cyan
            };
            let active = is_eq || is_clr || is_op;
            draw_sekai_pill(pm, r.x, r.y, r.w, r.h, 26.0, active, hov, accent, c.skia);
            let fg = if active { c.on_accent } else { c.skia.ring_white };
            draw_text(&mut st.font_system, &mut st.swash_cache, pm, k, r.x, r.y + 36.0, r.w, 50.0, 36.0, true, Align::Center, fg);
            st.hits.push((r, hit));
        }
    }
}

fn draw_app_notes(st: &mut PocketPhoneState, pm: &mut Pixmap, c: OsColors) {
    draw_app_header(st, pm, "Notes", "Type a note then press Enter / Add", None, c);

    // Input bar
    let ir = HitRect::new(30.0, 190.0, WF - 196.0, 66.0);
    draw_sekai_card(pm, ir.x, ir.y, ir.w, ir.h, 20.0, c.skia);
    let show = if st.note_input.is_empty() {
        "Write a new note…".to_string()
    } else {
        format!("{}|", st.note_input)
    };
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, &show, ir.x + 16.0, ir.y + 19.0, ir.w - 32.0, 28.0, 17.5, false, Align::Left, if st.note_input.is_empty() { c.ink_sub } else { c.ink });
    draw_pill_btn(st, pm, HitRect::new(WF - 154.0, 190.0, 124.0, 66.0), "Add", true, c.yellow, c, PocketHit::NotesAdd);

    let notes = st.persist.notes.clone();
    let mut ny = 280.0;
    for (idx, txt) in notes.iter().take(7).enumerate() {
        let r = HitRect::new(30.0, ny, WF - 60.0, 102.0);
        let stripe = accent_by_idx(idx as u8, c);
        draw_sekai_card(pm, r.x, r.y, r.w, r.h, 22.0, c.skia);
        draw_diamond(pm, r.x + 26.0, r.y + r.h * 0.5, 7.5, stripe, Some(c.skia.line));
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, txt, r.x + 48.0, r.y + 22.0, r.w - 114.0, 60.0, 17.0, true, Align::Left, c.ink);
        let dr = HitRect::new(r.x + r.w - 58.0, r.y + 30.0, 42.0, 42.0);
        draw_sekai_pill(pm, dr.x, dr.y, dr.w, dr.h, 21.0, false, st.hover_hit == PocketHit::NotesDelete(idx), c.skia.coral, c.skia);
        draw_text(&mut st.font_system, &mut st.swash_cache, pm, "×", dr.x, dr.y + 6.0, 42.0, 30.0, 22.0, true, Align::Center, c.skia.coral);
        st.hits.push((dr, PocketHit::NotesDelete(idx)));
        ny += 116.0;
    }
}

// ---------------------------------------------------------------------------
// Reusable UI Components & Skia Drawing Primitives
// ---------------------------------------------------------------------------

fn draw_section_lbl(st: &mut PocketPhoneState, pm: &mut Pixmap, txt: &str, x: f32, y: f32, c: OsColors) {
    draw_diamond(pm, x + 5.0, y + 11.0, 4.5, c.skia.accent_mint, None);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, txt, x + 16.0, y, WF - x - 46.0, 22.0, 13.5, true, Align::Left, c.ink_sub);
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_card(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    y: f32,
    title: &str,
    sub: &str,
    on: bool,
    c: OsColors,
    hit: PocketHit,
) {
    let r = HitRect::new(34.0, y, WF - 68.0, 98.0);
    draw_sekai_card(pm, r.x, r.y, r.w, r.h, 24.0, c.skia);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, title, r.x + 22.0, r.y + 20.0, 404.0, 28.0, 19.0, true, Align::Left, c.ink);
    draw_text(&mut st.font_system, &mut st.swash_cache, pm, sub, r.x + 22.0, r.y + 54.0, 404.0, 24.0, 14.0, false, Align::Left, c.ink_sub);
    // Double-outlined SekaiPop enamel toggle switch
    let sx = r.x + r.w - 96.0;
    let sy = r.y + 30.0;
    draw_sekai_pill(pm, sx, sy, 72.0, 38.0, 19.0, on, st.hover_hit == hit, c.skia.green, c.skia);
    let kx = if on { sx + 51.0 } else { sx + 21.0 };
    fill_circle(pm, kx, sy + 19.0, 12.5, c.skia.ring_white);
    stroke_circle(pm, kx, sy + 19.0, 12.5, 1.8, c.skia.line);
    st.hits.push((r, hit));
}

#[allow(clippy::too_many_arguments)]
fn draw_pill_btn(
    st: &mut PocketPhoneState,
    pm: &mut Pixmap,
    r: HitRect,
    label: &str,
    active: bool,
    accent: Color,
    c: OsColors,
    hit: PocketHit,
) {
    let hov = st.hover_hit == hit;
    let fg = if active { c.on_accent } else { c.skia.ring_white };
    draw_sekai_pill(
        pm,
        r.x,
        r.y,
        r.w,
        r.h,
        (r.h * 0.36).min(18.0),
        active,
        hov,
        accent,
        c.skia,
    );
    let fs = if r.h >= 60.0 { 18.0 } else { 15.5 };
    draw_text(
        &mut st.font_system,
        &mut st.swash_cache,
        pm,
        label,
        r.x + 8.0,
        r.y + (r.h - fs * 1.35) * 0.5,
        r.w - 16.0,
        fs * 1.4,
        fs,
        true,
        Align::Center,
        fg,
    );
    st.hits.push((r, hit));
}

fn app_color(app: PocketApp, c: OsColors) -> Color {
    match app {
        PocketApp::Chat => rgba(38, 178, 114, 255),
        PocketApp::SekaiGram => rgba(224, 86, 134, 255),
        PocketApp::Gacha => rgba(226, 166, 46, 255),
        PocketApp::Snake => rgba(36, 190, 146, 255),
        PocketApp::Store => rgba(64, 152, 232, 255),
        PocketApp::Calculator => rgba(92, 128, 138, 255),
        PocketApp::Notes => rgba(218, 174, 54, 255),
        PocketApp::Settings => mix_c(c.accent, rgba(46, 118, 128, 255), 0.45),
        PocketApp::Dialer => rgba(44, 186, 108, 255),
        PocketApp::Camera => rgba(138, 96, 212, 255),
    }
}

fn accent_by_idx(idx: u8, c: OsColors) -> Color {
    match idx % 5 {
        0 => c.accent,
        1 => c.coral,
        2 => c.lavender,
        3 => c.yellow,
        _ => c.green,
    }
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

fn with_alpha(c: Color, a: u8) -> Color {
    Color::from_rgba(c.red(), c.green(), c.blue(), f32::from(a) / 255.0).unwrap_or(c)
}

fn mix_c(a: Color, b: Color, t: f32) -> Color {
    let k = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.red() + (b.red() - a.red()) * k,
        a.green() + (b.green() - a.green()) * k,
        a.blue() + (b.blue() - a.blue()) * k,
        a.alpha() + (b.alpha() - a.alpha()) * k,
    )
    .unwrap_or(a)
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = r * 0.5522848;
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

fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, col: Color) {
    if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, w.max(0.5), h.max(0.5)) {
        let mut paint = Paint::default();
        paint.set_color(col);
        pm.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

fn fill_rounded_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_rounded_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, sw: f32, col: Color) {
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: sw,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn fill_vgrad(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, top: Color, bot: Color) {
    if let (Some(rect), Some(shader)) = (
        tiny_skia::Rect::from_xywh(x, y, w, h),
        LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y + h),
            vec![GradientStop::new(0.0, top), GradientStop::new(1.0, bot)],
            SpreadMode::Pad,
            Transform::identity(),
        ),
    ) {
        let paint = Paint {
            shader,
            ..Default::default()
        };
        pm.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_vgrad_rounded(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, top: Color, bot: Color) {
    if let (Some(path), Some(shader)) = (
        rounded_rect_path(x, y, w, h, r),
        LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y + h),
            vec![GradientStop::new(0.0, top), GradientStop::new(1.0, bot)],
            SpreadMode::Pad,
            Transform::identity(),
        ),
    ) {
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: Color) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn stroke_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, sw: f32, col: Color) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: sw,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    fs: &mut FontSystem,
    sc: &mut SwashCache,
    pm: &mut Pixmap,
    txt: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    bold: bool,
    align: Align,
    col: Color,
) {
    let attrs = Attrs::new()
        .family(Family::Name("Google Sans Flex"))
        .weight(if bold { Weight::BOLD } else { Weight::MEDIUM });
    draw_text_with_attrs(fs, sc, pm, txt, x, y, w, h, size, attrs, align, col, Wrap::Word);
}

/// Single-line variant: long titles truncate/clip instead of wrapping into the row below.
#[allow(clippy::too_many_arguments)]
fn draw_text_nowrap(
    fs: &mut FontSystem,
    sc: &mut SwashCache,
    pm: &mut Pixmap,
    txt: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    bold: bool,
    align: Align,
    col: Color,
) {
    let attrs = Attrs::new()
        .family(Family::Name("Google Sans Flex"))
        .weight(if bold { Weight::BOLD } else { Weight::MEDIUM });
    draw_text_with_attrs(fs, sc, pm, txt, x, y, w, h, size, attrs, align, col, Wrap::None);
}

#[allow(clippy::too_many_arguments)]
fn draw_icon(
    fs: &mut FontSystem,
    sc: &mut SwashCache,
    pm: &mut Pixmap,
    cp: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    col: Color,
) {
    let attrs = Attrs::new()
        .family(Family::Name("Material Symbols Rounded"))
        .weight(Weight::NORMAL);
    draw_text_with_attrs(fs, sc, pm, cp, x, y, w, h, size, attrs, Align::Center, col, Wrap::None);
}

#[allow(clippy::too_many_arguments)]
fn draw_text_with_attrs(
    fs: &mut FontSystem,
    sc: &mut SwashCache,
    pm: &mut Pixmap,
    txt: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    attrs: Attrs<'_>,
    align: Align,
    col: Color,
    wrap: Wrap,
) {
    if txt.is_empty() || w <= 2.0 || h <= 2.0 {
        return;
    }
    let mut buf = Buffer::new(fs, Metrics::new(size, size * 1.24));
    buf.set_wrap(fs, wrap);
    buf.set_size(fs, Some(w), Some(h));
    buf.set_text(fs, txt, &attrs, Shaping::Advanced, Some(align));
    buf.shape_until_scroll(fs, false);

    let r = (col.red() * 255.0).round() as u8;
    let g = (col.green() * 255.0).round() as u8;
    let b = (col.blue() * 255.0).round() as u8;
    let a = (col.alpha() * 255.0).round() as u8;
    let tc = TextColor::rgba(r, g, b, a);
    let pw = pm.width() as i32;
    let ph = pm.height() as i32;
    let data = pm.data_mut();

    buf.draw(fs, sc, tc, |gx, gy, _gw, _gh, gcol| {
        let px = x.round() as i32 + gx;
        let py = y.round() as i32 + gy;
        if px < 0 || py < 0 || px >= pw || py >= ph {
            return;
        }
        let ga = gcol.a();
        if ga == 0 {
            return;
        }
        let idx = ((py * pw + px) as usize) * 4;
        let sa = f32::from(ga) / 255.0;
        let sr = (f32::from(gcol.r()) / 255.0) * sa;
        let sg = (f32::from(gcol.g()) / 255.0) * sa;
        let sb = (f32::from(gcol.b()) / 255.0) * sa;

        let dr = f32::from(data[idx]) / 255.0;
        let dg = f32::from(data[idx + 1]) / 255.0;
        let db = f32::from(data[idx + 2]) / 255.0;
        let da = f32::from(data[idx + 3]) / 255.0;
        let inv = 1.0 - sa;

        data[idx] = ((sr + dr * inv).clamp(0.0, 1.0) * 255.0) as u8;
        data[idx + 1] = ((sg + dg * inv).clamp(0.0, 1.0) * 255.0) as u8;
        data[idx + 2] = ((sb + db * inv).clamp(0.0, 1.0) * 255.0) as u8;
        data[idx + 3] = ((sa + da * inv).clamp(0.0, 1.0) * 255.0) as u8;
    });
}

fn strip_tofu_chars(s: &str) -> String {
    s.chars()
        .filter(|&ch| {
            let cp = ch as u32;
            cp < 0x1F000 && !(0x2600..=0x27BF).contains(&cp) && !(0xFE00..=0xFE0F).contains(&cp)
        })
        .collect::<String>()
        .trim()
        .to_string()
}

fn trim_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
