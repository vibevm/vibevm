#![deny(unsafe_code)]
//! The [`Card`] component (PROP-037 §2.9 `#card`, §8 `#detail-card`): a
//! [`Window`] laid out as a labelled vertical form. `Enter` on a package opens
//! it over the tree — a filled "paper" panel with **bold** field headers,
//! blank-line spacing between fields, long values wrapped at word boundaries
//! (never truncated), and a top-right `✕` close affordance read from the theme
//! glyph set (`Esc`/`✕` close it at the controller layer).
//!
//! This is the "invent" leg of the PROP-037 §2.1 component strategy: the form
//! layout is not a `ratatui_core`/`rat_widget` primitive, so it is built here
//! over the shared [`Window`] frame and the [`super::super::theme`] style +
//! glyph surface. A restyle touches only [`super::super::theme`]; a field-set
//! change touches only the call site that builds the card (`modal`).
//!
//! [`Window`]: super::window::Window

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#card");

use std::fmt::Display;

use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::text::Line;

use specmark::spec;

use super::super::render::{button, dialog, hint};
use super::super::theme::Theme;
use super::system::modal::{Modal, ModalBlock, ModalKind};
use crate::commands::tg_i18n::UiLang;

/// One labelled field of a [`Card`] — a bold header and a (possibly long,
/// wrapping) value (PROP-037 §8). The value may contain newlines; each line is
/// word-wrapped independently against the card's content width.
#[derive(Debug, Clone)]
pub struct CardRow {
    /// The field label, rendered bold (e.g. `"group"`, `"version"`).
    pub header: String,
    /// The field body — wrapped, never truncated.
    pub value: String,
}

/// A `Window` laid out as a labelled vertical form (PROP-037 §2.9 `#card`,
/// §8 `#detail-card`).
///
/// Composes [`Window`] for the frame + filled panel, stamps the theme close
/// glyph top-right, and stacks each [`CardRow`] as a bold header line above its
/// wrapped value, with a blank-line gap between fields. The whole look flows
/// through [`theme`]; this struct owns no colour or glyph literal.
pub struct Card {
    title: Line<'static>,
    rows: Vec<CardRow>,
}

impl Card {
    /// Build an empty card whose border title is `title` (callers pass an
    /// already-styled line, e.g. `Line::styled(" pkg ", theme.title())`).
    #[must_use]
    pub fn new(title: impl Into<Line<'static>>) -> Self {
        Self {
            title: title.into(),
            rows: Vec::new(),
        }
    }

    /// Push a labelled field: a bold `header` and a `value` that will wrap.
    pub fn push(&mut self, header: &str, value: impl Display) {
        self.rows.push(CardRow {
            header: header.to_string(),
            value: value.to_string(),
        });
    }

    /// The field rows for component tests.
    #[cfg(test)]
    #[must_use]
    pub fn rows(&self) -> &[CardRow] {
        &self.rows
    }

    /// Serialize the card's rows as Markdown (PROP-037 §10.1/§10.3
    /// `#copy-markdown`) — each field as a `**header:** value` block separated
    /// by a blank line. The copy provider's card serializer: the same [`Card`]
    /// the detail modal builds is serialized here, so the copy is byte-faithful
    /// to what is on screen ("what I see is what I copy", §10.1).
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        for row in &self.rows {
            out.push_str(&format!("**{}:** {}\n\n", row.header, row.value));
        }
        out
    }

    /// Render the card centred over `area`, sized to its wrapped content and
    /// clamped to the screen (PROP-037 §8 `#detail-card`).
    ///
    /// Draws the [`Window`] frame + filled panel (the "paper" ground — distinct
    /// from the unfilled tree beneath), the theme `✕` close affordance on the
    /// top-right border, then each row: a bold header line, the wrapped value
    /// lines beneath, and a blank gap before the next field. Long values wrap
    /// at word boundaries to the content width; they are never truncated.
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#detail-card")]
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.render_local(area, buf, theme, UiLang::En, 0);
    }
    pub(crate) fn render_local(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        l: UiLang,
        scroll: usize,
    ) {
        if self.rows.is_empty() || area.width < 20 || area.height < 5 {
            return;
        }
        let title = self.title.to_string();
        let blocks = self
            .rows
            .iter()
            .flat_map(|r| {
                [
                    ModalBlock::Heading(&r.header),
                    ModalBlock::Paragraph(&r.value),
                ]
            })
            .collect();
        let close = l.tr("Close", "Закрыть");
        let mut spec = dialog(
            ModalKind::Message,
            title.trim(),
            blocks,
            vec![
                hint("Esc", close, 0),
                hint("F6", l.tr("Copy", "Копировать"), 1),
                hint("Up/Down", l.tr("Scroll", "Прокрутка"), 2),
            ],
        );
        spec.buttons.push(button(close));
        spec.focused_button = 0;
        spec.max_width = 74;
        let layout = Modal::paint_scrolled(area, &spec, scroll, theme, buf);
        if !layout.outer.is_empty() {
            buf.set_string(
                layout.outer.right() - 2,
                layout.outer.y,
                theme.glyphs().close,
                theme.key_label(),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::system::wrap::wrap_text as wrap_lines;
    use super::*;
    use ratatui_core::layout::Position;
    use ratatui_core::style::Modifier;

    /// `wrap_lines` wraps a long single-line value across more than one row at
    /// the given width, and leaves a short value on exactly one row.
    #[test]
    fn wrap_lines_breaks_long_values_and_keeps_short_ones() {
        let short = wrap_lines("alpha beta", 40);
        assert_eq!(short, vec!["alpha beta".to_string()]);

        let long = wrap_lines("alpha beta gamma delta epsilon zeta", 10);
        assert!(long.len() > 1, "a long value wraps across multiple lines");
        // Nothing is dropped: every word survives in the output.
        let joined = long.join(" ");
        for word in ["alpha", "beta", "gamma", "delta", "epsilon", "zeta"] {
            assert!(joined.contains(word), "word {word} survives wrapping");
        }
    }

    /// `wrap_lines` honours embedded newlines (each starts a fresh line) and
    /// never returns an empty vector.
    #[test]
    fn wrap_lines_honours_newlines() {
        let lines = wrap_lines("one\ntwo three", 40);
        assert_eq!(lines, vec!["one".to_string(), "two three".to_string()]);
        assert!(!lines.is_empty());
    }

    /// A card renders a long value wrapped across multiple rows, and the field
    /// header is bold (PROP-037 §8 — bold headers + wrapped values).
    #[test]
    fn card_wraps_long_values_and_bold_headers() {
        let theme = Theme::default();
        let mut card = Card::new(Line::styled(" demo ", theme.title()));
        card.push(
            "description",
            "alpha beta gamma delta epsilon zeta eta theta iota",
        );

        let area = Rect::new(0, 0, 26, 24);
        let mut buf = Buffer::empty(area);
        card.render(area, &mut buf, &theme);

        // The first value word ("alpha") and the last ("iota") land on
        // different rows → the value wrapped.
        let row_text = |y: u16| -> String {
            (0..area.width)
                .map(|x| buf[Position::new(x, y)].symbol())
                .collect::<String>()
        };
        let first_word_row = (0..area.height).find(|&y| row_text(y).contains("alpha"));
        let last_word_row = (0..area.height).find(|&y| row_text(y).contains("iota"));
        assert!(first_word_row.is_some(), "first value word rendered");
        assert!(last_word_row.is_some(), "last value word rendered");
        assert_ne!(
            first_word_row, last_word_row,
            "long value wraps across multiple rows"
        );

        // The header "description" is stamped bold somewhere in the panel.
        let has_bold_header = (0..area.width)
            .flat_map(|x| (0..area.height).map(move |y| Position::new(x, y)))
            .any(|p| buf[p].symbol() == "d" && buf[p].modifier.contains(Modifier::BOLD));
        assert!(has_bold_header, "the field header is bold-styled");
    }

    /// A rendered card stamps the theme close glyph (`✕`) on the top border.
    #[test]
    fn card_paints_the_close_glyph_on_the_top_border() {
        let theme = Theme::default();
        let mut card = Card::new(Line::styled(" demo ", theme.title()));
        card.push("k", "v");

        let area = Rect::new(0, 0, 40, 12);
        let mut buf = Buffer::empty(area);
        card.render(area, &mut buf, &theme);

        let glyph = theme.glyphs().close;
        let on_border = (0..area.width)
            .flat_map(|x| (0..area.height).map(move |y| Position::new(x, y)))
            .any(|p| buf[p].symbol() == glyph);
        assert!(on_border, "the close glyph {glyph:?} is drawn");
    }

    /// A card with no rows (or a tiny area) renders nothing.
    #[test]
    fn empty_or_undersized_card_is_a_noop() {
        let theme = Theme::default();
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 5));
        Card::new(Line::styled(" demo ", theme.title())).render(
            Rect::new(0, 0, 20, 5),
            &mut buf,
            &theme,
        );
        // Empty card → nothing painted (every cell stays the default space).
        for x in 0..20 {
            for y in 0..5 {
                assert_eq!(buf[Position::new(x, y)].symbol(), " ");
            }
        }
    }
}
