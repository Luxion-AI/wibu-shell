//! Floating Click-Through Desktop Lyrics Overlay (`wibu-ctl ui lyrics`)
//! plus shared synced-line timing helpers used by both the floating HUD and Media Popup.

use crate::desktop_info::DesktopExtras;
use crate::sekai::{BOLD_FONT, MED_FONT, SekaiPalette, sekai_diamond};
use iced::widget::{Space, column, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Vector};
use wibu_proto::{LyricLine, LyricsSnapshot, ThemePalette};

pub const LYRICS_HUD_SZ: (u32, u32) = (860, 126);

/// Returns the index of the currently active synced lyric line for `pos_ms`.
pub fn active_lyric_index(lines: &[LyricLine], pos_ms: i64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let mut best: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if (line.time_ms as i64) <= pos_ms {
            best = Some(i);
        } else {
            break;
        }
    }
    best
}

fn truncate_line(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Renders a lyric line with smooth word-by-word karaoke sweep highlighting when
/// `line.words` is present, falling back gracefully to clean whole-line highlighting.
pub fn karaoke_line_widget<'a, M: 'a>(
    line: &'a LyricLine,
    pos_ms: i64,
    size: f32,
    is_dark: bool,
    c: SekaiPalette,
) -> Element<'a, M> {
    let active_hi = if is_dark { c.accent_mint } else { c.accent_cyan };
    let cur_word = if is_dark { c.yellow } else { c.ink };
    if line.words.is_empty() {
        return text(truncate_line(&line.text, 70))
            .font(BOLD_FONT)
            .size(size)
            .color(if is_dark { c.accent_mint } else { c.ink })
            .into();
    }
    let mut r = row![].spacing(0).align_y(Alignment::Center);
    let mut chars_used = 0usize;
    for w in &line.words {
        if chars_used >= 68 {
            break;
        }
        chars_used += w.text.chars().count();
        let col = if pos_ms >= w.end_ms as i64 {
            active_hi
        } else if pos_ms >= w.start_ms as i64 {
            cur_word
        } else {
            Color { a: 0.45, ..c.ink }
        };
        r = r.push(text(w.text.as_str()).font(BOLD_FONT).size(size).color(col));
    }
    r.into()
}

/// Renders the transparent bottom-of-screen Floating Desktop Lyrics HUD.
pub fn view_lyrics_hud<'a, M: 'a>(
    palette: &'a ThemePalette,
    extras: &'a DesktopExtras,
    lyrics: &'a LyricsSnapshot,
    pos_ms: i64,
) -> Element<'a, M> {
    let c = SekaiPalette::from_theme(palette);

    let title_str = if extras.media_title.trim().is_empty() {
        "Wibu-Shell Lyrics".to_string()
    } else if extras.media_artist.trim().is_empty() {
        truncate_line(&extras.media_title, 44)
    } else {
        truncate_line(
            &format!("{} · {}", extras.media_title, extras.media_artist),
            56,
        )
    };

    let mut meta_row = row![
        sekai_diamond(
            6.5,
            if extras.media_playing {
                c.accent_mint
            } else {
                c.ink_sub
            },
            Color::TRANSPARENT,
        ),
        text(title_str).font(BOLD_FONT).size(10.0).color(c.ink_sub),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if !lyrics.source.is_empty() {
        meta_row = meta_row.push(
            container(
                text(lyrics.source.to_ascii_uppercase())
                    .font(BOLD_FONT)
                    .size(8.5)
                    .color(c.on_accent),
            )
            .padding([1, 6])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.accent_cyan)),
                border: Border {
                    radius: 6.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
    }
    if lyrics.offset_ms != 0 {
        meta_row = meta_row.push(
            text(format!("{:+}ms", lyrics.offset_ms))
                .font(BOLD_FONT)
                .size(9.0)
                .color(c.yellow),
        );
    }

    let content: Element<'a, M> = if extras.media_title.trim().is_empty() {
        column![
            text("Play music in Spotify, Firefox, or any MPRIS player for synced lyrics")
                .font(BOLD_FONT)
                .size(14.5)
                .color(c.ink),
            text("Tip: toggle via Media Popup → Float or wibu-ctl ui lyrics")
                .font(MED_FONT)
                .size(11.0)
                .color(c.ink_sub),
        ]
        .spacing(4)
        .align_x(Alignment::Center)
        .into()
    } else if lyrics.state == "loading" {
        text("Searching synced lyrics from LRCLIB & NetEase…")
            .font(BOLD_FONT)
            .size(15.0)
            .color(if palette.is_dark { c.accent_mint } else { c.ink })
            .into()
    } else if lyrics.state == "instrumental" {
        text("♪  Instrumental  ♪")
            .font(BOLD_FONT)
            .size(18.0)
            .color(c.accent_mint)
            .into()
    } else if lyrics.synced && !lyrics.lines.is_empty() {
        let cur = active_lyric_index(&lyrics.lines, pos_ms);
        let prev_txt = cur
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| lyrics.lines.get(i))
            .map(|l| truncate_line(&l.text, 78))
            .unwrap_or_default();
        let active_txt = cur
            .and_then(|i| lyrics.lines.get(i))
            .map(|l| truncate_line(&l.text, 70))
            .unwrap_or_else(|| "♪  ·  ·  ·  ♪".to_string());
        let next_txt = match cur {
            Some(i) => lyrics
                .lines
                .get(i + 1)
                .map(|l| truncate_line(&l.text, 78))
                .unwrap_or_default(),
            None => lyrics
                .lines
                .first()
                .map(|l| truncate_line(&l.text, 78))
                .unwrap_or_default(),
        };

        let mut lines_col = column![].spacing(2).align_x(Alignment::Center);
        if !prev_txt.is_empty() {
            lines_col = lines_col.push(
                text(prev_txt)
                    .font(MED_FONT)
                    .size(11.5)
                    .color(Color { a: 0.56, ..c.ink_sub }),
            );
        }
        // Light themes need dark ink on the active line for strong contrast.
        let active_color = if palette.is_dark {
            c.accent_mint
        } else {
            c.ink
        };
        lines_col = lines_col.push(match cur.and_then(|i| lyrics.lines.get(i)) {
            Some(line) if !line.words.is_empty() => {
                karaoke_line_widget(line, pos_ms, 19.0, palette.is_dark, c)
            }
            _ => text(active_txt)
                .font(BOLD_FONT)
                .size(19.0)
                .color(active_color)
                .into(),
        });
        if !next_txt.is_empty() {
            lines_col = lines_col.push(
                text(next_txt)
                    .font(MED_FONT)
                    .size(12.0)
                    .color(Color { a: 0.72, ..c.ink_sub }),
            );
        }
        lines_col.into()
    } else if !lyrics.lines.is_empty() {
        let first = lyrics
            .lines
            .iter()
            .map(|l| l.text.trim())
            .find(|l| !l.is_empty())
            .unwrap_or("");
        column![
            text(truncate_line(first, 70))
                .font(BOLD_FONT)
                .size(16.5)
                .color(c.ink),
            text("(Unsynced lyrics — open Media Popup for full text)")
                .font(MED_FONT)
                .size(10.5)
                .color(c.ink_sub),
        ]
        .spacing(3)
        .align_x(Alignment::Center)
        .into()
    } else {
        text("No lyrics found for this track")
            .font(MED_FONT)
            .size(14.0)
            .color(c.ink_sub)
            .into()
    };

    let pill = container(
        container(
            column![meta_row, content]
                .spacing(5)
                .align_x(Alignment::Center),
        )
        .max_width(820.0)
        .padding([10, 24])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.92,
                ..c.surface
            })),
            border: Border {
                color: c.ring_white,
                width: 1.8,
                radius: 17.0.into(),
            },
            ..Default::default()
        }),
    )
    .padding(2.0)
    .style(move |_| container::Style {
        background: Some(Background::Color(c.line)),
        border: Border {
            color: c.line,
            width: 1.2,
            radius: 19.0.into(),
        },
        shadow: Shadow {
            color: c.line_shadow,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 0.0,
        },
        ..Default::default()
    });

    container(column![Space::new().height(Length::Fill), pill].align_x(Alignment::Center))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .padding([4, 12])
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_exact_active_lyric_line_for_timestamp() {
        let lines = vec![
            LyricLine { time_ms: 1000, text: "A".into(), words: vec![] },
            LyricLine { time_ms: 5000, text: "B".into(), words: vec![] },
            LyricLine { time_ms: 9500, text: "C".into(), words: vec![] },
        ];
        assert_eq!(active_lyric_index(&lines, 500), None);
        assert_eq!(active_lyric_index(&lines, 1000), Some(0));
        assert_eq!(active_lyric_index(&lines, 4999), Some(0));
        assert_eq!(active_lyric_index(&lines, 5000), Some(1));
        assert_eq!(active_lyric_index(&lines, 25000), Some(2));
    }
}
