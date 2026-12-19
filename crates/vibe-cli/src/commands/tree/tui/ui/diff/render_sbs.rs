#![deny(unsafe_code)]
use super::{render::LinePainter, *};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
fn number(n: Option<usize>) -> String {
    match n {
        Some(n) if n > 99999 => "#####".into(),
        Some(n) if n >= 10000 => n.to_string(),
        Some(n) => format!("{n:>4} "),
        None => "     ".into(),
    }
}
fn sign(k: DiffKind) -> char {
    match k {
        DiffKind::Removed => '-',
        DiffKind::Added => '+',
        DiffKind::Context => ' ',
        DiffKind::Modified => '~',
        DiffKind::Conflict => '!',
    }
}
impl DiffViewState {
    pub(super) fn paint_pair(
        &mut self,
        mut painter: LinePainter,
        rect: Rect,
        check: &str,
        id: usize,
        p: Pair,
    ) {
        let DiffLimitState::Ready(doc) = &self.source else {
            return;
        };
        let (a, b) = doc.coordinates(p);
        let code = self
            .layout
            .code_each(rect.width.saturating_sub(check.len() as u16));
        let spans = if self.prefs.word_diff && doc.pairs[id].kind == DiffKind::Modified {
            Some(self.words.get(doc, id))
        } else {
            None
        };
        // Both halves share the source prefix, even for pure intra-line insertions.
        let first = if let Pair {
            kind: DiffKind::Modified,
            old_idx: Some(a),
            new_idx: Some(b),
        } = doc.pairs[id]
        {
            let limit = painter.pan.saturating_add(code as usize);
            let mut col = 0;
            for (left, right) in doc.old[a]
                .text
                .graphemes(true)
                .zip(doc.new[b].text.graphemes(true))
            {
                if left != right || col >= limit {
                    break;
                }
                col += if left == "\t" { 4 } else { left.width() };
            }
            Some(col)
        } else {
            None
        };
        let mut x = rect.x;
        let split = self.layout.split();
        for old in [true, false] {
            if !split && old != p.new_idx.is_none() {
                continue;
            }
            let idx = if old { p.old_idx } else { p.new_idx };
            let kind = if idx.is_none() {
                DiffKind::Context
            } else {
                p.kind
            };
            let nums = match self.layout {
                DiffLayout::SideBySideCompact if old => String::new(),
                DiffLayout::SideBySideCompact | DiffLayout::SideBySideFull => {
                    number(if old { a } else { b })
                }
                DiffLayout::Unified => number(a) + &number(b),
                DiffLayout::UnifiedCompact => number(b.or(a)),
            };
            let check = if old || !split { check } else { "" };
            let gutter = format!("{check}{nums}{}", sign(kind));
            let width = (gutter.len() as u16).min(rect.right() - x);
            painter.gutter(Rect::new(x, rect.y, width, 1), &gutter, kind);
            if let Some(col) = first
                && width > 0
            {
                let glyph = match (
                    col < painter.pan,
                    col >= painter.pan.saturating_add(code as usize),
                    painter.pal.mono(),
                ) {
                    (true, _, true) => "<",
                    (true, _, false) => "«",
                    (_, true, true) => ">",
                    (_, true, false) => "»",
                    _ => "",
                };
                if !glyph.is_empty() {
                    painter.buf[(x + width - 1, rect.y)]
                        .set_symbol(glyph)
                        .set_style(painter.pal.sign(kind));
                }
            }
            x += width;
            if let Some(i) = idx
                && code > 0
            {
                let text = if old {
                    &doc.old[i].text
                } else {
                    &doc.new[i].text
                };
                let runs = self.syntax.runs(old, i, text);
                let words = spans.map_or(&[][..], |w| w[usize::from(!old)].as_slice());
                painter.body(Rect::new(x, rect.y, code, 1), kind, old, text, runs, words);
            }
            x += code;
            if split && old {
                painter.buf.set_string(
                    x,
                    rect.y,
                    if painter.pal.mono() { "|" } else { "│" },
                    painter.pal.fold(),
                );
                x += 1;
            }
        }
    }
}
