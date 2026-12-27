#![deny(unsafe_code)]
use super::*;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn fold_label(lang: UiLang, n: usize) -> &'static str {
    match lang {
        UiLang::En if n == 1 => "unchanged line",
        UiLang::En => "unchanged lines",
        UiLang::Ru => crate::commands::tg_i18n::ru_plural(
            n,
            "строка без изменений",
            "строки без изменений",
            "строк без изменений",
        ),
    }
}
impl DiffViewState {
    pub fn draw(
        &mut self,
        inner: Rect,
        focused: bool,
        lang: UiLang,
        theme: &Theme,
        buf: &mut Buffer,
    ) {
        let mut area = inner.intersection(buf.area);
        let pointer_text = matches!(self.summary, Some(ComparisonSummary::Lfs(_)))
            && matches!(self.source, DiffLimitState::Ready(_));
        if pointer_text && area.height > 1 {
            buf.set_stringn(
                area.x,
                area.y,
                lang.tr("Git LFS · text pointer", "Git LFS · текстовый указатель"),
                area.width as usize,
                theme.text(),
            );
            area.y += 1;
            area.height -= 1;
        }
        self.set_viewport(area);
        self.update_blame_notice(lang);
        if area.is_empty() {
            return;
        }
        let pal = DiffPalette(theme);
        if !pointer_text && let Some(summary) = &self.summary {
            if let ComparisonSummary::Lfs(sides) = summary {
                let mut y = area.y;
                for (side, pointer) in [lang.tr("Old", "Было"), lang.tr("New", "Стало")]
                    .into_iter()
                    .zip(sides)
                {
                    let Some(pointer) = pointer else { continue };
                    let title = format!(
                        "{side} · Git LFS · {}: {} {}",
                        lang.tr("size", "размер"),
                        pointer.size,
                        lang.tr("bytes", "байт")
                    );
                    let hash = format!("oid sha256:{}", pointer.oid);
                    for line in [title, hash] {
                        if y >= area.bottom() {
                            return;
                        }
                        buf.set_stringn(area.x, y, line, area.width as usize, theme.text());
                        y += 1;
                    }
                }
                return;
            }
            return EmptyState::paint(area, &summary.message(lang), None, theme, buf);
        }
        let mut hint = None;
        let message = match &self.source {
            DiffLimitState::Ready(doc) if !doc.pairs.is_empty() => None,
            DiffLimitState::Ready(_) => Some(lang.tr("No differences", "Нет различий").to_owned()),
            DiffLimitState::TooLarge {
                bytes,
                lines,
                hard_capped,
            } => {
                if *hard_capped {
                    return EmptyState::paint(
                        area,
                        lang.tr(
                            "Diff too large: 10 MiB limit",
                            "Слишком большой файл: предел 10 МиБ",
                        ),
                        None,
                        theme,
                        buf,
                    );
                }
                if !hard_capped {
                    hint = Some(lang.tr("Enter: Show anyway", "Enter: Показать всё равно"));
                }
                Some(format!(
                    "{} ({bytes} B, {lines} {})",
                    lang.tr("Diff too large", "Слишком большой файл"),
                    lang.tr("lines", "строк")
                ))
            }
            DiffLimitState::Binary => Some(lang.tr("Binary file", "Двоичный файл").into()),
            DiffLimitState::Loading(s) | DiffLimitState::Empty(s) => Some(s.clone()),
        };
        if let Some(msg) = message {
            return EmptyState::paint(area, &msg, hint, theme, buf);
        }
        for (y, i) in (area.y..area.bottom()).zip(self.scroll..self.projection.rows.len()) {
            let row = self.projection.rows[i];
            let rect = Rect::new(area.x, y, area.width, 1);
            let cursor = if self.cursor != i {
                CursorState::None
            } else if focused {
                CursorState::Active
            } else {
                CursorState::Inactive
            };
            let check = self.checkbox(row).map_or(
                if matches!(row, DiffRow::HunkHeader(_))
                    || self
                        .overlay
                        .as_ref()
                        .is_some_and(|o| o.hunks.values().any(|h| h.expanded))
                {
                    "    "
                } else {
                    ""
                },
                |v| v.0,
            );
            let (label, style) = match row {
                DiffRow::HunkHeader(h) => {
                    let c = &self.document().unwrap().changes[h];
                    let stage = match self.selection_overlay().and_then(|o| o.stage.get(&h)) {
                        Some(CheckState::All) => lang.tr("staged ", "в индексе "),
                        Some(CheckState::None) => lang.tr("unstaged ", "вне индекса "),
                        Some(CheckState::Partial) => {
                            lang.tr("partially staged ", "частично в индексе ")
                        }
                        None => "",
                    };
                    (
                        format!(
                            "{check}{stage}@@ -{},{} +{},{} @@",
                            c.start_old, c.old_count, c.start_new, c.new_count
                        ),
                        pal.header(),
                    )
                }
                DiffRow::Fold { block, .. } => {
                    let n = block.line_count;
                    let text = fold_label(lang, n);
                    let label = if pal.mono() {
                        format!(
                            "--- [{} {n} {text}] ---",
                            if block.expanded { "-" } else { "+" }
                        )
                    } else {
                        format!(
                            "─── [{}{n} {text}] ───",
                            if block.expanded { "▾ −" } else { "▸ +" }
                        )
                    };
                    (label, pal.fold())
                }
                DiffRow::CodePair {
                    row_id,
                    old_idx,
                    new_idx,
                    kind,
                } => {
                    let painter = LinePainter::new(theme, cursor, buf, self.pan);
                    self.paint_pair(
                        painter,
                        rect,
                        check,
                        row_id,
                        Pair {
                            old_idx,
                            new_idx,
                            kind,
                        },
                    );
                    continue;
                }
            };
            let content = paint_row_bg(rect, cursor, theme, buf);
            let ink = if cursor == CursorState::None {
                // Leave unused cells on Base; a page turn should not erase a full-width tint.
                style
            } else {
                Style::new()
            };
            let slot = self.blame_slot(check.len() as u16);
            let label = if slot.width > 0 {
                let prefix = label.strip_prefix(check).unwrap_or(&label);
                format!(
                    "{check}{}{prefix}",
                    " ".repeat(usize::from(slot.right() - area.x + 1) - check.len())
                )
            } else {
                label
            };
            buf.set_stringn(content.x, y, label, content.width as usize, ink);
        }
    }
}

pub(crate) struct LinePainter<'a> {
    pub(super) pal: DiffPalette<'a>,
    cursor: CursorState,
    pub buf: &'a mut Buffer,
    pan: usize,
    pub(super) fragment: Option<Range<usize>>,
}
impl<'a> LinePainter<'a> {
    /// Paint one pane with the same gutter, syntax and byte spans as the diff viewer.
    pub(crate) fn new(
        theme: &'a Theme,
        cursor: CursorState,
        buf: &'a mut Buffer,
        pan: usize,
    ) -> Self {
        Self {
            pal: DiffPalette(theme),
            cursor,
            buf,
            pan,
            fragment: None,
        }
    }

    pub fn gutter(&mut self, area: Rect, text: &str, kind: DiffKind) {
        // A compact SBS gutter may have room for the sign alone.
        let slot = if area.width == 1 {
            area
        } else {
            paint_row_bg(area, self.cursor, self.pal.0, self.buf)
        };
        let style = if self.cursor == CursorState::None {
            self.pal.sign(kind)
        } else {
            Style::new()
        };
        let skip = text.len().saturating_sub(slot.width as usize);
        if !slot.is_empty() {
            self.buf
                .set_stringn(slot.x, slot.y, &text[skip..], slot.width as usize, style);
        }
    }
    pub fn body(
        &mut self,
        area: Rect,
        kind: DiffKind,
        old: bool,
        text: &str,
        syntax: &[(Range<usize>, SyntaxToken)],
        words: &[Range<usize>],
    ) {
        if area.is_empty() {
            return;
        }
        let base = self.pal.line(kind);
        // Style emitted code runs only. Tinting unused cells out to the viewport
        // edge dirties large blank rectangles on every page transition.
        let text = if words.last().is_some_and(|r| r.end == text.len()) {
            text
        } else {
            text.trim_end_matches(' ')
        };
        let mut clipped = false;
        let mut hidden_left = false;
        let mut hidden_right = false;
        let last_change = words.last().map(|r| r.end);

        let mut run = String::new();
        let mut style = base;
        let mut x = area.x;
        let mut skip = if self.fragment.is_some() { 0 } else { self.pan };
        let mut syntax = syntax.iter().peekable();
        let mut words = words.iter().peekable();
        let mut width = 0;
        let range = self.fragment.clone().unwrap_or(0..text.len());
        let fragment = &text[range.start.min(text.len())..range.end.min(text.len())];
        'body: for (i, g) in fragment.grapheme_indices(true) {
            let i = i + range.start;
            while syntax.peek().is_some_and(|s| s.0.end <= i) {
                syntax.next();
            }
            while words.peek().is_some_and(|r| r.end <= i) {
                words.next();
            }
            let mut ink = base;
            if let Some((_, tok)) = syntax.peek().filter(|s| s.0.contains(&i)) {
                ink = ink.patch(self.pal.syntax_style(*tok));
            }
            let word = words.peek().filter(|r| r.contains(&i));
            if word.is_some() {
                ink = ink.patch(self.pal.word(old, kind));
            }
            if g == " "
                && ink.bg == style.bg
                && ink.add_modifier == style.add_modifier
                && ink.sub_modifier == style.sub_modifier
            {
                ink.fg = style.fg;
            }
            if ink != style && !run.is_empty() {
                self.buf
                    .set_stringn(x, area.y, &run, (area.right() - x) as usize, style);
                x += width;
                run.clear();
                width = 0;
            }
            style = ink;
            let start =
                self.fragment.is_none() && self.pal.mono() && word.is_some_and(|r| r.start == i);
            let end = self.fragment.is_none()
                && self.pal.mono()
                && word.is_some_and(|r| r.end == i + g.len());
            let safe = if g == "\t" {
                "    "
            } else if g.chars().any(char::is_control) {
                " "
            } else {
                g
            };
            for piece in [
                if start {
                    if old { "[-" } else { "{+" }
                } else {
                    ""
                },
                safe,
                if end {
                    if old { "-]" } else { "+}" }
                } else {
                    ""
                },
            ] {
                if piece.is_empty() {
                    continue;
                }
                let size = piece.width();
                if skip > 0 {
                    hidden_left |= word.is_some();
                    skip = skip.saturating_sub(size);
                    continue;
                }
                if size > usize::from(area.right() - x - width) {
                    clipped = true;
                    hidden_right |= last_change.is_some_and(|end| end > i);
                    break 'body;
                }
                // The clip glyph itself can displace the final changed cell.
                hidden_right |= word.is_some() && size == usize::from(area.right() - x - width);
                run.push_str(piece);
                width += size as u16;
            }
        }
        if !run.is_empty() {
            self.buf
                .set_stringn(x, area.y, run, (area.right() - x) as usize, style);
        }
        let marker_style = base.patch(self.pal.sign(kind)).add_modifier(Modifier::BOLD);
        if hidden_left {
            self.buf[(area.x, area.y)]
                .set_symbol(if self.pal.mono() { "*" } else { "«" })
                .set_style(marker_style);
        }
        if clipped && !(area.width == 1 && hidden_left) {
            let last = area.right() - 1;
            let marker = match (self.pal.mono(), hidden_right) {
                (true, true) => "*",
                (true, false) => ">",
                (false, true) => "»",
                (false, false) => "…",
            };
            if last > area.x && self.buf[(last - 1, area.y)].symbol().width() > 1 {
                self.buf[(last - 1, area.y)].set_symbol(" ");
            }
            self.buf[(last, area.y)]
                .set_symbol(marker)
                .set_style(if hidden_right { marker_style } else { base });
        }
    }
}

#[test]
fn fold_labels_follow_count() {
    for (n, noun) in [
        (1, "строка"),
        (2, "строки"),
        (4, "строки"),
        (5, "строк"),
        (11, "строк"),
        (14, "строк"),
        (20, "строк"),
        (21, "строка"),
    ] {
        assert_eq!(fold_label(UiLang::Ru, n), format!("{noun} без изменений"));
        assert_eq!(
            fold_label(UiLang::En, n),
            if n == 1 {
                "unchanged line"
            } else {
                "unchanged lines"
            }
        );
    }
}
