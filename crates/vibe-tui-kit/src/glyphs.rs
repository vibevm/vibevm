//! Single-cell drawing vocabulary, independent of the output backend.
use crate::UiTier;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Glyphs {
    /// Top left, top right, bottom left, bottom right.
    pub corners: [char; 4],
    pub horizontal: char,
    pub vertical: char,
    pub junction: char,
    pub close: char,
    pub minimize: char,
    pub maximize: char,
    pub spinner: [char; 4],
    pub left: char,
    pub right: char,
    pub up: char,
    pub down: char,
}

impl Glyphs {
    pub const fn for_tier(tier: UiTier) -> Self {
        match tier {
            UiTier::T3 => Self {
                corners: ['╭', '╮', '╰', '╯'],
                horizontal: '─',
                vertical: '│',
                junction: '┼',
                close: '●',
                minimize: '●',
                maximize: '●',
                spinner: ['⠋', '⠙', '⠹', '⠸'],
                left: '←',
                right: '→',
                up: '↑',
                down: '↓',
            },
            UiTier::T0 => Self {
                corners: ['+'; 4],
                horizontal: '-',
                vertical: '|',
                junction: '+',
                close: 'x',
                minimize: '_',
                maximize: '+',
                spinner: ['|', '/', '-', '\\'],
                left: '<',
                right: '>',
                up: '^',
                down: 'v',
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthChar;

    #[test]
    fn glyphs_fit_one_cell_and_basic_terminals_need_only_printable_ascii() {
        for tier in [UiTier::T0, UiTier::T3] {
            let g = Glyphs::for_tier(tier);
            for ch in g.corners.into_iter().chain(g.spinner).chain([
                g.horizontal,
                g.vertical,
                g.junction,
                g.close,
                g.minimize,
                g.maximize,
                g.left,
                g.right,
                g.up,
                g.down,
            ]) {
                assert_eq!(ch.width(), Some(1));
                if tier == UiTier::T0 {
                    assert!(ch.is_ascii_graphic());
                }
            }
        }
        assert_eq!(Glyphs::for_tier(UiTier::T3).corners, ['╭', '╮', '╰', '╯']);
    }
}
