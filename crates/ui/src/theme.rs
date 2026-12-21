use iced::Color;

pub fn hex_color(hex: &str) -> Color {
    let s = hex.trim_start_matches('#');
    if let (Some(rs), Some(gs), Some(bs)) = (s.get(0..2), s.get(2..4), s.get(4..6))
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(rs, 16),
            u8::from_str_radix(gs, 16),
            u8::from_str_radix(bs, 16),
        )
    {
        return Color::from_rgb8(r, g, b);
    }
    Color::from_rgb8(0x00, 0x50, 0x4f)
}

pub fn hex_rgb(hex: &str) -> (u8, u8, u8) {
    let s = hex.trim_start_matches('#');
    if let (Some(rs), Some(gs), Some(bs)) = (s.get(0..2), s.get(2..4), s.get(4..6))
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(rs, 16),
            u8::from_str_radix(gs, 16),
            u8::from_str_radix(bs, 16),
        )
    {
        return (r, g, b);
    }
    (128, 213, 211)
}
