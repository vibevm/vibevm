#![deny(unsafe_code)]
use super::{SpecialChars, glyphs::ChromeGlyphs};
use crate::commands::tg_i18n::UiLang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HardBreakKind {
    TwoSpaces,
    Backslash,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Space,
    TrailingSpace,
    Tab,
    ParagraphEnd,
    LineEnd,
    HardBreak(HardBreakKind),
    Nbsp,
    SoftHyphen,
    ZeroWidth,
    Bidi,
    Control(char),
    Continuation,
    OverflowLeft,
    OverflowRight,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MarkGlyph {
    pub text: std::borrow::Cow<'static, str>,
    pub reversed: bool,
}
impl Mark {
    pub fn glyph(self, g: ChromeGlyphs) -> Option<MarkGlyph> {
        use Mark::*;
        let text = match self {
            Space => g.space,
            TrailingSpace if g.mono => "_",
            TrailingSpace => g.space,
            Tab => g.tab,
            ParagraphEnd => g.paragraph,
            LineEnd => g.line_end,
            HardBreak(_) if g.mono => "$",
            HardBreak(HardBreakKind::TwoSpaces) if g.space == "∙" => "∙∙↵",
            HardBreak(HardBreakKind::TwoSpaces) => "··↵",
            HardBreak(HardBreakKind::Backslash) => "\\↵",
            Nbsp => g.nbsp,
            SoftHyphen => g.soft_hyphen,
            ZeroWidth => g.zero_width,
            Bidi => g.bidi,
            Control(c) => {
                return Some(MarkGlyph {
                    text: String::from_iter(c0_caret_label(c)?).into(),
                    reversed: g.mono,
                });
            }
            Continuation => g.continuation,
            OverflowLeft => g.overflow_left,
            OverflowRight => g.overflow_right,
        };
        (!text.is_empty()).then_some(MarkGlyph {
            text: text.into(),
            reversed: g.mono && !matches!(self, OverflowLeft | OverflowRight),
        })
    }
    pub fn visible(self, level: SpecialChars, code: bool) -> bool {
        use Mark::*;
        match self {
            Bidi | Control(_) | OverflowLeft | OverflowRight | TrailingSpace => true,
            Continuation if code => true,
            Tab | HardBreak(_) | Nbsp | SoftHyphen | ZeroWidth => level != SpecialChars::Off,
            _ => level == SpecialChars::All,
        }
    }
    pub fn of(ch: char) -> Option<Self> {
        Some(match ch {
            ' ' => Self::Space,
            '\t' => Self::Tab,
            '\u{a0}' | '\u{202f}' | '\u{2007}' => Self::Nbsp,
            '\u{ad}' => Self::SoftHyphen,
            c if is_bidi_control(c) => Self::Bidi,
            c if is_zero_width_mark(c) => Self::ZeroWidth,
            c if c0_caret_label(c).is_some() => Self::Control(c),
            _ => return None,
        })
    }
}
pub(crate) fn is_exact_markdown_hard_break(
    line: &str,
    next_line_non_empty: bool,
) -> Option<HardBreakKind> {
    let line = line.trim_end_matches(['\r', '\n']);
    if !next_line_non_empty || line.trim().is_empty() {
        return None;
    }
    if line.len() - line.trim_end_matches(' ').len() == 2 {
        Some(HardBreakKind::TwoSpaces)
    } else if (line.len() - line.trim_end_matches('\\').len()) % 2 == 1 {
        Some(HardBreakKind::Backslash)
    } else {
        None
    }
}
pub(crate) fn is_bidi_control(ch: char) -> bool {
    matches!(ch as u32,0x202a..=0x202e|0x2066..=0x2069|0x200e|0x200f|0x61c)
}
pub(crate) fn is_zero_width_mark(ch: char) -> bool {
    matches!(ch as u32, 0x200b..=0x200d | 0x2060 | 0xfeff)
}
pub(crate) fn c0_caret_label(ch: char) -> Option<[char; 2]> {
    (ch < ' ').then(|| ['^', char::from(ch as u8 + 64)])
}
pub(crate) fn describe_char_for_status(ch: char, lang: UiLang) -> String {
    let name = match Mark::of(ch) {
        Some(Mark::Nbsp) => lang.tr("non-breaking space", "неразрывный пробел"),
        Some(Mark::Tab) => lang.tr("tab", "табуляция"),
        Some(Mark::Space) => lang.tr("space", "пробел"),
        Some(Mark::SoftHyphen) => lang.tr("soft hyphen", "мягкий перенос"),
        Some(Mark::ZeroWidth) => lang.tr("zero width", "нулевая ширина"),
        Some(Mark::Bidi) => lang.tr("bidi control", "смена направления"),
        Some(Mark::Control(_)) => lang.tr("control", "управляющий знак"),
        _ => "",
    };
    format!("U+{:04X} {name}", ch as u32).trim_end().to_owned()
}
#[test]
fn exact_breaks() {
    use HardBreakKind::*;
    let check = is_exact_markdown_hard_break;
    for line in ["x ", "x   ", "x    ", "x\\\\", "  "] {
        assert_eq!(check(line, true), None);
    }
    assert_eq!(check("x  ", false), None);
    assert_eq!(check("x  ", true), Some(TwoSpaces));
    assert_eq!(check("x\\", true), Some(Backslash));
}
#[test]
fn mono() {
    use crate::commands::tree::tui::{settings::page_prefs::IconSet, theme::Tier};
    use Mark::*;
    let g = ChromeGlyphs::for_config(Tier::T0, IconSet::Full, false);
    for m in [Space, Tab, Nbsp, SoftHyphen, ZeroWidth] {
        assert_eq!(m.glyph(g), None);
    }
    for (m, t) in [
        (ParagraphEnd, "$"),
        (LineEnd, "$"),
        (TrailingSpace, "_"),
        (HardBreak(HardBreakKind::TwoSpaces), "$"),
        (Continuation, "\\"),
        (Bidi, "!"),
        (Control('\r'), "^M"),
        (Control('\x1b'), "^["),
    ] {
        let v = m.glyph(g).unwrap();
        assert!(v.reversed);
        assert_eq!(v.text, t);
    }
    assert_eq!(
        describe_char_for_status('\u{a0}', UiLang::Ru),
        "U+00A0 неразрывный пробел"
    );
    assert_eq!(Mark::of('\u{61c}'), Some(Bidi));
    assert!(TrailingSpace.visible(SpecialChars::Off, false));
}
