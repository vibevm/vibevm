#![deny(unsafe_code)]
use super::*;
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
        let slot = self.blame_slot(check.len() as u16);
        let reserve = if slot.width > 0 { slot.width + 1 } else { 0 };
        if slot.width > 0
            && let Some(row) = self.blame_at(self.scroll + usize::from(rect.y - self.area.y))
        {
            painter.buf.set_stringn(
                slot.x,
                rect.y,
                blame::format_blame_cell(row, slot.width, painter.pal.mono()),
                slot.width as usize,
                row.style(painter.pal.0),
            );
        }
        let code = self
            .layout
            .code_each(rect.width.saturating_sub(check.len() as u16 + reserve));
        let spans = if self.prefs.word_diff && doc.pairs[id].kind == DiffKind::Modified {
            Some(self.words.get(doc, id))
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
            let check = if reserve > 0 && (!split || old == self.blame_side_is_old) {
                if !check.is_empty() {
                    painter.gutter(Rect::new(x, rect.y, check.len() as u16, 1), check, kind);
                }
                x = slot.right() + 1;
                ""
            } else {
                check
            };
            let gutter = format!("{check}{nums}{}", sign(kind));
            let width = (gutter.len() as u16).min(rect.right() - x);
            painter.gutter(Rect::new(x, rect.y, width, 1), &gutter, kind);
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
                painter.fragment = self
                    .segments
                    .get(self.scroll + usize::from(rect.y - self.area.y))
                    .map(|pair| pair[usize::from(!old)].clone());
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
