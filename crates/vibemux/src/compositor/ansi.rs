use ratatui_core::{
    buffer::Buffer,
    style::{Color, Modifier},
    text::Span,
};
use vibe_tui_kit::theme::{
    UiTier,
    palette::{BG, TXT},
};

/// Pass None on the first frame or a capability change. A size change repaints everything.
pub fn encode_frame(previous: Option<&Buffer>, frame: &Buffer, tier: UiTier) -> Vec<u8> {
    let mut out = String::from("\x1b[?2026h");
    let before = previous.filter(|p| p.area == frame.area);
    let width = frame.area.width as usize;
    let mut emitted = false;
    for (y, row) in frame.content.chunks(width.max(1)).enumerate() {
        let old = before.map(|b| &b.content[y * width..(y + 1) * width]);
        if old == Some(row) {
            continue;
        }
        let mut style = None;
        let mut next = None;
        let mut x = 0;
        while x < width {
            let cell = &row[x];
            let symbol = cell.symbol();
            let len = if symbol.is_ascii() {
                1
            } else {
                Span::raw(symbol).width().max(1)
            };
            let end = (x + len).min(width);
            if cell.diff_option != ratatui_core::buffer::CellDiffOption::Skip
                && old.is_none_or(|o| o[x..end] != row[x..end])
            {
                if next != Some(x) {
                    out.push_str(&format!(
                        "\x1b[{};{}H",
                        frame.area.y as usize + y + 1,
                        frame.area.x as usize + x + 1
                    ));
                }
                let key = (cell.fg, cell.bg, cell.modifier);
                if style != Some(key) {
                    out.push_str("\x1b[0");
                    for (flag, code) in [
                        (Modifier::BOLD, ";1"),
                        (Modifier::DIM, ";2"),
                        (Modifier::ITALIC, ";3"),
                        (Modifier::UNDERLINED, ";4"),
                        (Modifier::SLOW_BLINK, ";5"),
                        (Modifier::RAPID_BLINK, ";6"),
                        (Modifier::REVERSED, ";7"),
                        (Modifier::HIDDEN, ";8"),
                        (Modifier::CROSSED_OUT, ";9"),
                    ] {
                        if cell.modifier.contains(flag) {
                            out.push_str(code);
                        }
                    }
                    if tier == UiTier::T3 {
                        for (channel, color, default) in [(38, cell.fg, TXT), (48, cell.bg, BG)] {
                            let [r, g, b] = rgb(color, default);
                            out.push_str(&format!(";{channel};2;{r};{g};{b}"));
                        }
                    }
                    out.push('m');
                    style = Some(key);
                    emitted = true;
                }
                if symbol.is_empty() || symbol.chars().any(char::is_control) || x + len > width {
                    out.push(' ');
                } else {
                    out.push_str(symbol);
                }
                next = Some(end);
            }
            x = end;
        }
    }
    if emitted {
        out.push_str("\x1b[0m");
    }
    out.push_str("\x1b[?2026l");
    out.into_bytes()
}

pub(super) fn rgb(color: Color, default: Color) -> [u8; 3] {
    use Color::*;
    let index = match color {
        Reset => {
            let Rgb(r, g, b) = default else {
                unreachable!()
            };
            return [r, g, b];
        }
        Rgb(r, g, b) => return [r, g, b],
        Indexed(i) => i,
        Black => 0,
        Red => 1,
        Green => 2,
        Yellow => 3,
        Blue => 4,
        Magenta => 5,
        Cyan => 6,
        Gray => 7,
        DarkGray => 8,
        LightRed => 9,
        LightGreen => 10,
        LightYellow => 11,
        LightBlue => 12,
        LightMagenta => 13,
        LightCyan => 14,
        White => 15,
    };
    match index {
        0..=15 => [
            [0, 0, 0],
            [128, 0, 0],
            [0, 128, 0],
            [128, 128, 0],
            [0, 0, 128],
            [128, 0, 128],
            [0, 128, 128],
            [192, 192, 192],
            [128, 128, 128],
            [255, 0, 0],
            [0, 255, 0],
            [255, 255, 0],
            [0, 0, 255],
            [255, 0, 255],
            [0, 255, 255],
            [255, 255, 255],
        ][index as usize],
        16..=231 => {
            let i = index - 16;
            let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
            [level(i / 36), level(i / 6 % 6), level(i % 6)]
        }
        _ => [8 + 10 * (index - 232); 3],
    }
}
