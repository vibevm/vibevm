#![deny(unsafe_code)]
//! Review ink lives entirely outside the editable Markdown document.
use super::super::{
    diff::{WhitespaceMode, intraline},
    editor::LineMap,
    editor_chrome::marks,
};
use super::{
    MarkdownEditor, PreviewMode,
    body::tokens,
    page_lines::{Logical, Unit},
};
use crate::commands::tree::tui::theme::{Theme, Tier};
use ratatui_core::style::{Modifier, Style};
use std::{collections::BTreeMap, ops::Range, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug)]
pub(crate) enum MdInlineReviewSpan {
    Added(Range<usize>),
    Deleted {
        at: usize,
        old: Arc<str>,
        chars: Range<usize>,
    },
}
#[derive(Default, Debug)]
pub(crate) struct MarkdownReviewOverlay {
    pub active: bool,
    pub inline_inserts: BTreeMap<usize, Vec<MdInlineReviewSpan>>,
    pub deleted_blocks: BTreeMap<Option<usize>, Vec<String>>,
    pub revision: u64,
}
impl MarkdownEditor {
    pub(crate) fn set_review_overlay(&mut self, overlay: MarkdownReviewOverlay) {
        self.page.review = Arc::new(overlay);
        self.page.anchors = [None, None];
        self.desired_visual_x = None;
    }
}
impl MarkdownReviewOverlay {
    pub(crate) fn from_line_map(map: &LineMap, old_text: &str, new_text: &str) -> Self {
        let mut result = Self {
            active: true,
            revision: map.key.doc_version,
            ..Default::default()
        };
        let old: Vec<_> = old_text.lines().collect();
        let new: Vec<_> = new_text.lines().collect();
        for h in map.hunks.iter().filter(|h| !h.stale) {
            let mut anchor = h.new_lines.start.checked_sub(1);
            for i in h.old_lines.clone() {
                let Some(&before) = old.get(i) else { continue };
                if let Some(j) = map.old_to_new(i).filter(|n| h.new_lines.contains(n))
                    && let Some(&after) = new.get(j)
                {
                    anchor = Some(j);
                    let spans = changes(before, after);
                    if !spans.is_empty() {
                        result.inline_inserts.insert(j, spans);
                    }
                } else if !before.trim().is_empty() {
                    result
                        .deleted_blocks
                        .entry(anchor)
                        .or_default()
                        .push(before.to_owned());
                }
            }
            for j in h.new_lines.clone() {
                if map.new_to_old(j).is_none()
                    && let Some(text) = new.get(j)
                {
                    result
                        .inline_inserts
                        .insert(j, vec![MdInlineReviewSpan::Added(0..text.chars().count())]);
                }
            }
        }
        result
    }
    pub(super) fn separates(&self, n: usize) -> bool {
        self.active && self.deleted_blocks.contains_key(&n.checked_sub(1))
    }
    pub(super) fn blocks(&self, range: Range<usize>, mode: PreviewMode, t: &Theme) -> Vec<Logical> {
        let mut rows = Vec::new();
        if !self.active || self.deleted_blocks.is_empty() || range.is_empty() {
            return rows;
        }
        let start = if range.start == 0 {
            None
        } else {
            Some(range.start)
        };
        for (&anchor, lines) in self.deleted_blocks.range(start..Some(range.end)) {
            for text in lines {
                let source = anchor.unwrap_or(0);
                let mut line = Logical {
                    source,
                    last: source,
                    virtual_gap: true,
                    review_before: anchor.is_none(),
                    ..Default::default()
                };
                let display = visible_old(
                    text,
                    0..text.chars().count(),
                    mode == PreviewMode::Source,
                    t,
                );
                deleted(
                    &mut line,
                    if display.is_empty() { " " } else { &display },
                    0,
                    t,
                );
                rows.push(line);
            }
        }
        rows
    }
    // Called once per host, before Reading joins the next source line.
    pub(super) fn decorate(
        &self,
        line: &mut Logical,
        number: usize,
        start: usize,
        raw: bool,
        t: &Theme,
    ) {
        if !self.active {
            return;
        }
        let Some(spans) = self.inline_inserts.get(&number) else {
            return;
        };
        let units = line.units.split_off(start);
        let offset = line.units.last().map_or(0, |u| u.end);
        let breaks = line.breaks.split_off(offset);
        let mut last = offset;
        let mut events = spans.iter().peekable();
        let mut end = None;
        let ascii = t.tier() == Tier::T0;
        let added = if ascii {
            Style::default()
        } else {
            t.diff_word_added()
        };
        for mut unit in units {
            let col = unit.col;
            if end.is_some_and(|e| e <= col) {
                if ascii {
                    insert(line, "+}", col, added);
                }
                end = None;
            }
            while let Some(event) = events.peek().filter(|e| e.at() <= col) {
                match event {
                    MdInlineReviewSpan::Deleted { old, chars, .. } => {
                        deleted(line, &visible_old(old, chars.clone(), raw, t), col, t)
                    }
                    MdInlineReviewSpan::Added(r) if r.contains(&col) => {
                        if ascii {
                            insert(line, "{+", col, added);
                        }
                        end = Some(r.end);
                    }
                    _ => (),
                }
                events.next();
            }
            if end.is_some() {
                if ascii {
                    unit.style.add_modifier = Modifier::empty();
                } else {
                    unit.style = unit.style.patch(added);
                }
            }
            line.breaks
                .push_str(&breaks[last - offset..unit.end - offset]);
            last = unit.end;
            unit.end = line.breaks.len();
            line.units.push(unit);
        }
        if ascii && end.is_some() {
            insert(line, "+}", line.end, added);
        }
        for event in events {
            if let MdInlineReviewSpan::Deleted { old, chars, .. } = event {
                deleted(line, &visible_old(old, chars.clone(), raw, t), line.end, t);
            }
        }
    }
}
impl MdInlineReviewSpan {
    fn at(&self) -> usize {
        match self {
            Self::Added(r) => r.start,
            Self::Deleted { at, .. } => *at,
        }
    }
}
// Match the unchanged byte runs between independent old/new token ranges.
fn changes(old: &str, new: &str) -> Vec<MdInlineReviewSpan> {
    let mut result = Vec::new();
    let old: Arc<str> = old.into();
    for pair in intraline::paired_changed(&old, new, WhitespaceMode::None, None, None) {
        let at = new[..pair.new_bytes.start].chars().count();
        let r = pair.old_bytes;
        if !r.is_empty() {
            result.push(MdInlineReviewSpan::Deleted {
                at,
                old: old.clone(),
                chars: old[..r.start].chars().count()..old[..r.end].chars().count(),
            });
        }
        if !pair.new_bytes.is_empty() {
            result.push(MdInlineReviewSpan::Added(
                at..new[..pair.new_bytes.end].chars().count(),
            ));
        }
    }
    result
}
fn visible_old(old: &str, chars: Range<usize>, raw: bool, t: &Theme) -> String {
    let safe = |c: char| {
        if marks::is_bidi_control(c) || c.is_control() && c != '\t' {
            '�'
        } else {
            c
        }
    };
    if raw {
        return old
            .chars()
            .skip(chars.start)
            .take(chars.len())
            .map(safe)
            .collect();
    }
    // Project the whole old host without a cursor, never a partial link or spoiler.
    let projection = tokens::project(old, None, false, t);
    let mut text = String::new();
    for (span, (base, literal)) in projection.spans.into_iter().zip(projection.origins) {
        for (i, c) in span.content.chars().enumerate() {
            if chars.contains(&(base + if literal { i } else { 0 })) {
                text.push(safe(c));
            }
        }
    }
    text
}
fn deleted(line: &mut Logical, text: &str, col: usize, t: &Theme) {
    if text.is_empty() {
        return;
    }
    let style = t.diff_word_removed();
    if t.tier() == Tier::T0 {
        let style = Style::default();
        insert(line, "[-", col, style);
        insert(line, text, col, style);
        insert(line, "-]", col, style);
    } else {
        insert(line, text, col, style.add_modifier(Modifier::CROSSED_OUT));
    }
}
fn insert(line: &mut Logical, text: &str, col: usize, style: Style) {
    for g in text.graphemes(true) {
        line.breaks.push_str(g);
        line.units.push(Unit {
            text: g.into(),
            style,
            col,
            end: line.breaks.len(),
            virtual_ink: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::{
            settings::page_prefs::PagePrefs,
            theme::PaletteName,
            ui::editor::{CompareBase, LineMapKey},
        },
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    fn overlay(old: &str, new: &str) -> MarkdownReviewOverlay {
        let base = CompareBase::default();
        let key = LineMapKey::new(1, 2, &base, 3);
        let map = LineMap::compute(base, key, old, new, false);
        MarkdownReviewOverlay::from_line_map(&map, old, new)
    }
    fn editor(text: &str) -> MarkdownEditor {
        let mut e = MarkdownEditor::new(text, "doc", UiLang::En);
        e.set_page(&PagePrefs::default(), None, None);
        e.set_mode(PreviewMode::Source);
        e
    }
    fn render(e: &mut MarkdownEditor, tier: Tier) -> Buffer {
        let area = Rect::new(0, 0, 120, 36);
        let mut b = Buffer::empty(area);
        e.render(area, &mut b, &Theme::new(PaletteName::Midnight, tier));
        b
    }
    fn row(b: &Buffer, y: u16) -> String {
        (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
    }
    fn find(b: &Buffer, text: &str) -> u16 {
        (0..b.area.height)
            .find(|&y| row(b, y).contains(text))
            .unwrap_or_else(|| panic!("missing {text}"))
    }
    #[test]
    fn deleted_paragraph_omits_blank_separators() {
        let new = "alpha\nbeta\n";
        let old = "alpha\n\nRemoved paragraph\n  \t\n\nbeta\n";
        for tier in [Tier::T3, Tier::T0] {
            let mut e = editor(new);
            let review = overlay(old, new);
            assert_eq!(review.deleted_blocks[&Some(0)], ["Removed paragraph"]);
            e.set_review_overlay(review);
            let b = render(&mut e, tier);
            let y = find(&b, "alpha");
            assert_eq!(find(&b, "Removed paragraph"), y + 1);
            assert_eq!(find(&b, "beta"), y + 2);
            assert!(!row(&b, y + 1).contains("[- -]"));
            assert!(!row(&b, y + 1).contains("—"));
        }
    }
    #[test]
    fn deleted_rows_have_no_gutter_targets_or_caret_and_keep_sheet_geometry() {
        let new = "alpha\nbeta\n";
        let old = "before\nalpha\nbetween\nbeta\nafter\n";
        let mut e = editor(new);
        let final_buf = render(&mut e, Tier::T3);
        let geometry = |e: &MarkdownEditor| {
            let x = e.mouse_cells.iter().map(|(r, _, _)| r.x).min().unwrap();
            (x, e.viewport_width.cells)
        };
        let expected = geometry(&e);
        let review = overlay(old, new);
        assert_eq!(review.deleted_blocks.len(), 3);
        e.set_review_overlay(review);
        let b = render(&mut e, Tier::T3);
        assert_eq!(expected, geometry(&e));
        let y = find(&b, "alpha");
        assert_eq!(
            row(&b, y).find("alpha"),
            row(&final_buf, find(&final_buf, "alpha")).find("alpha")
        );
        for (text, n) in [("before", y - 1), ("between", y + 1), ("after", y + 3)] {
            assert_eq!(find(&b, text), n);
            assert!(!e.mouse_cells.iter().any(|(r, _, _)| r.y == n));
        }
        e.cursor_row = 0;
        e.cursor_col = 2;
        e.vertical(true, 1);
        assert_eq!((e.cursor_row, e.cursor_col), (1, 2));
        e.vertical(false, 1);
        assert_eq!(e.cursor_row, 0);
        assert_eq!(e.value(), new);
    }
    #[test]
    fn inline_ink_and_ascii_fallback_do_not_edit_source() {
        let new = "hello new world";
        let mut e = editor(new);
        e.set_review_overlay(overlay("hello old world", new));
        let b = render(&mut e, Tier::T0);
        find(&b, "hello [-old-]{+new+} world");
        let b = render(&mut e, Tier::T3);
        let y = find(&b, "hello oldnew world");
        let x = (0..120)
            .find(|&x| {
                b[(x, y)].symbol() == "o" && b[(x, y)].modifier.contains(Modifier::CROSSED_OUT)
            })
            .unwrap();
        assert_ne!(b[(x, y)].bg, b[(x + 3, y)].bg);
        assert_eq!(e.value(), new);
    }
    #[test]
    fn reading_joins_hosts_but_never_reveals_old_link_destinations() {
        let new = "intro\nsee [label](hidden-new) here";
        let mut e = editor(new);
        e.set_review_overlay(overlay("intro\nsee [label](hidden-old) here", new));
        let t = Theme::new(PaletteName::Midnight, Tier::T3);
        let lines = e.page_lines(PreviewMode::Reading, 80, &t, 0..2);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].breaks.contains("intro see label"));
        assert!(!lines[0].breaks.contains("hidden"));
        assert!(!lines[0].breaks.contains("old"));
    }
    #[test]
    fn all_deleted_wraps_before_empty_host() {
        let mut e = editor("");
        e.set_review_overlay(overlay("gone\n", ""));
        let b = render(&mut e, Tier::T0);
        let y = find(&b, "[-gone-]");
        assert!(e.mouse_cells.iter().all(|(r, _, _)| r.y != y));
        assert_eq!(e.value(), "");
    }
}
