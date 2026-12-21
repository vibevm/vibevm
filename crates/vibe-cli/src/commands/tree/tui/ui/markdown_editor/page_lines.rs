#![deny(unsafe_code)]
#[path = "page_grid.rs"]
mod grid;
use super::super::editor_chrome::{
    glyphs::ChromeGlyphs,
    marks::{self, HardBreakKind, Mark},
};
use super::{MarkdownEditor, PreviewMode, body::tokens, fence_index::next_fence};
use crate::commands::tree::tui::{settings::page_prefs::SpecialChars, theme::Theme};
use ratatui_core::style::{Modifier, Style};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Properties,
    Blank,
    Heading,
    Item,
    Quote(usize),
    Text,
    Code,
    Rule,
    Table,
    Cell,
}
fn kind(text: &str, code: bool) -> Kind {
    let s = text.trim_start_matches([' ', '\t']);
    if code {
        return Kind::Code;
    }
    if s.is_empty() {
        return Kind::Blank;
    }
    if s.starts_with('|') {
        return Kind::Table;
    }
    if s.starts_with('#') && s.trim_start_matches('#').starts_with(' ') {
        return Kind::Heading;
    }
    if s.starts_with('>') {
        return Kind::Quote(quote_prefix(s).0);
    }
    if ["- ", "+ ", "* "].iter().any(|a| s.starts_with(a)) || ordered(s) > 0 {
        return Kind::Item;
    }
    if s.len() >= 3 && ['-', '*', '_'].iter().any(|&c| s.chars().all(|x| x == c)) {
        return Kind::Rule;
    }
    Kind::Text
}
fn ordered(s: &str) -> usize {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    if n > 0 && (s[n..].starts_with(". ") || s[n..].starts_with(") ")) {
        n + 2
    } else {
        0
    }
}
fn quote_prefix(mut text: &str) -> (usize, usize) {
    let len = text.len();
    let mut depth = 0;
    while let Some(rest) = text.strip_prefix('>') {
        depth += 1;
        text = rest.trim_start_matches(' ');
    }
    (depth, len - text.len())
}
fn joins(a: Kind, b: Kind) -> bool {
    matches!((a, b), (Kind::Text | Kind::Item, Kind::Text)) || matches!(a, Kind::Quote(_)) && a == b
}
fn separate(a: Kind, b: Kind) -> bool {
    !joins(a, b)
        && !matches!(
            (a, b),
            (_, Kind::Properties)
                | (Kind::Item, Kind::Item)
                | (Kind::Code, Kind::Code)
                | (Kind::Table, Kind::Table)
                | (Kind::Blank, _)
                | (_, Kind::Blank)
        )
}

pub(super) struct Unit {
    pub virtual_ink: bool,
    pub text: String,
    pub style: Style,
    pub col: usize,
    pub end: usize,
}
#[derive(Default)]
pub(super) struct Logical {
    pub source: usize,
    pub last: usize,
    pub virtual_gap: bool,
    pub review_before: bool,
    pub code: bool,
    pub edge: Option<bool>,
    pub inset: usize,
    pub grid: bool,
    pub label: Option<String>,
    pub prefix: String,
    pub units: Vec<Unit>,
    pub breaks: String,
    pub end: usize,
}
impl Logical {
    fn push(&mut self, raw: &str, paint: &str, style: Style, col: usize) {
        self.breaks.push_str(raw);
        self.units.push(Unit {
            virtual_ink: false,
            text: paint.into(),
            style,
            col,
            end: self.breaks.len(),
        });
    }
}
// ZWJ and ZWNJ can be attached to a preceding grapheme. Expose them only when requested.
fn mark_graphemes(text: &str, show: bool) -> impl Iterator<Item = &str> {
    text.graphemes(true).flat_map(move |g| {
        let mut rest = g;
        std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            let n = if show {
                rest.char_indices()
                    .find(|(_, ch)| marks::is_zero_width_mark(*ch))
                    .map_or(rest.len(), |(i, ch)| if i == 0 { ch.len_utf8() } else { i })
            } else {
                rest.len()
            };
            let (part, tail) = rest.split_at(n);
            rest = tail;
            Some(part)
        })
    })
}
struct Projector<'a> {
    editor: &'a MarkdownEditor,
    t: &'a Theme,
    g: ChromeGlyphs,
    mode: PreviewMode,
    width: usize,
}
impl Projector<'_> {
    fn append(
        &self,
        line: &mut Logical,
        number: usize,
        text: &str,
        k: Kind,
        next: Kind,
        continuing: bool,
    ) {
        let start = line.units.len();
        let e = self.editor;
        let t = self.t;
        let source = self.mode == PreviewMode::Source;
        let reading = self.mode == PreviewMode::Reading;
        let cell = k == Kind::Cell;
        let focused = !reading && !cell && number == e.cursor_row;
        let level = if k == Kind::Blank && !source {
            SpecialChars::Off
        } else {
            e.page.prefs.special
        };
        let hard = if k == Kind::Code || k == Kind::Properties {
            None
        } else {
            marks::is_exact_markdown_hard_break(text, joins(k, next))
        };
        let trailing = text.trim_end_matches(' ').chars().count();
        line.end = text.chars().count();
        line.last = number;
        let mut skip = 0;
        let mut prefix = String::new();
        if !source {
            let s = text.trim_start_matches(' ');
            let indent = text.len() - s.len();
            match k {
                Kind::Quote(depth) => {
                    let bar = if self.g.mono { "> " } else { "▎ " };
                    prefix = bar.repeat(depth.min(self.width / 4));
                    if !focused || e.cursor_col >= indent + quote_prefix(s).1 {
                        skip = indent + quote_prefix(s).1;
                        if !continuing {
                            for i in 0..depth {
                                line.push(bar, bar, t.chrome_subtext_on(t.page()), indent + i * 2);
                            }
                        }
                    }
                }
                Kind::Item => {
                    prefix = " ".repeat((indent + ordered(s).max(2)).min(self.width / 2));
                }
                Kind::Text if continuing => skip = indent,
                _ => {}
            }
        }
        if !continuing {
            line.prefix = if k == Kind::Code {
                " ".repeat(super::injections::indent_cells(text).min(self.width.saturating_sub(4)))
            } else {
                prefix
            };
        }
        let input = &text[skip..];
        let cursor = focused.then(|| tokens::byte_at(input, e.cursor_col.saturating_sub(skip)));
        let code = k == Kind::Code;
        let projection = if code || k == Kind::Properties {
            let mut p = tokens::Projection::new(input);
            p.literal(
                input,
                0,
                input.len(),
                if code { t.code() } else { t.page_mark() },
            );
            p
        } else {
            // Concealing a destination or spoiler must never conceal a directional override.
            let reveal = input.chars().any(|ch| {
                marks::is_bidi_control(ch) || matches!(Mark::of(ch), Some(Mark::Control(_)))
            });
            tokens::project(input, cursor, source || reveal || line.grid, t)
        };
        let mut runs = e
            .fence_syntax
            .runs_for_line(number)
            .unwrap_or_default()
            .iter()
            .peekable();
        for (span, (base, literal)) in projection.spans.into_iter().zip(projection.origins) {
            let mut col = base + skip;
            for grapheme in
                mark_graphemes(&span.content, level != SpecialChars::Off && !self.g.mono)
            {
                let mut style = span.style;
                style.bg = None;
                if code {
                    while runs.peek().is_some_and(|r| r.local_chars.end <= col) {
                        runs.next();
                    }
                    if let Some(run) = runs.peek().filter(|r| r.local_chars.contains(&col)) {
                        style = t.page_syntax_style(run.token);
                    }
                } else if style.fg == t.text().fg {
                    style.fg = Some(t.editor_text_fg());
                }
                let ch = grapheme.chars().next().unwrap();
                let mark = if ch == ' ' && literal && col >= trailing && hard.is_none() {
                    (self.g.mono || !(reading || e.zen)).then_some(Mark::TrailingSpace)
                } else {
                    Mark::of(ch)
                };
                if hard.is_some()
                    && ch == ' '
                    && col >= trailing
                    && !self.g.mono
                    && level != SpecialChars::Off
                {
                    line.push(" ", self.g.space, t.page_mark(), col);
                } else if let Some(m) = mark
                    && m.visible(level, source || code)
                    && let Some(glyph) = m.glyph(self.g)
                {
                    let mut ink = match m {
                        Mark::Bidi => t.bidi_warning_style(),
                        Mark::TrailingSpace if !reading && !e.zen => t.trailing_space_style(),
                        _ => t.page_mark(),
                    };
                    if glyph.reversed {
                        ink = ink.add_modifier(Modifier::REVERSED);
                    }
                    let raw = match m {
                        Mark::Bidi | Mark::Control(_) => glyph.text.as_ref(),
                        Mark::ZeroWidth if ch == '\u{2060}' || ch == '\u{feff}' => "\u{a0}",
                        Mark::ZeroWidth => "¦",
                        _ => grapheme,
                    };
                    line.push(raw, &glyph.text, ink, col);
                } else if ch == '\u{ad}' {
                    line.push(grapheme, "", style, col);
                } else if grapheme.width() > 0 || ch == '\t' || marks::is_zero_width_mark(ch) {
                    line.push(
                        grapheme,
                        if marks::is_zero_width_mark(ch) {
                            ""
                        } else {
                            grapheme
                        },
                        style,
                        col,
                    );
                }
                if literal {
                    col += grapheme.chars().count();
                }
            }
        }
        if !cell && !line.grid {
            e.page
                .review
                .decorate(line, number, start, source || code, t);
        }
        let end = if let Some(h) = hard {
            Mark::HardBreak(h)
        } else if source || code || (k != Kind::Item && joins(k, next)) {
            Mark::LineEnd
        } else {
            Mark::ParagraphEnd
        };
        if !cell
            && !code
            && !text.trim().is_empty()
            && !(reading && hard.is_none() && joins(k, next))
            && end.visible(level, source)
            && let Some(glyph) = end.glyph(self.g)
        {
            let text = if matches!(
                end,
                Mark::HardBreak(HardBreakKind::TwoSpaces | HardBreakKind::Backslash)
            ) {
                self.g.line_end
            } else {
                glyph.text.as_ref()
            };
            let mut ink = t.page_mark();
            if glyph.reversed {
                ink = ink.add_modifier(Modifier::REVERSED);
            }
            line.push(text, text, ink, line.end);
        }
    }
}
impl MarkdownEditor {
    pub(super) fn plain_paragraph(&self, row: usize) -> bool {
        let line = self.line_text(row);
        self.front_matter_end_line().is_none_or(|end| row > end)
            && kind(&line, self.fences.block(row).is_some()) == Kind::Text
            && !line.starts_with('\t')
            && !line.starts_with("    ")
            && super::section_ops::heading(&line).is_none()
            && !self
                .document_outline()
                .tables
                .iter()
                .any(|t| t.contains(&row))
    }
    pub(super) fn page_lines(
        &self,
        mode: PreviewMode,
        width: usize,
        t: &Theme,
        range: std::ops::Range<usize>,
    ) -> Vec<Logical> {
        let g = self.page_glyphs(t);
        let projector = Projector {
            editor: self,
            t,
            g,
            mode,
            width,
        };
        let tables = if mode == PreviewMode::Source {
            &[][..]
        } else {
            self.document_outline().tables.as_slice()
        };
        let front = self.front_matter_end_line();
        let folded = front.filter(|end| {
            mode == PreviewMode::Reading || mode == PreviewMode::Live && self.cursor_row > *end
        });
        let mut table = tables.partition_point(|r| r.end <= range.start);
        let mut state = self.fences.fence_before(range.start);
        let mut lines = Vec::new();
        let mut n = range.start;
        let runs = if mode == PreviewMode::Live {
            self.document_outline().blanks.as_slice()
        } else {
            &[]
        };
        let mut run = runs.partition_point(|r| r.end <= n);
        while n < range.end {
            if let Some(last) = folded
                && n <= last
            {
                lines.push((self.properties_summary(g.mono), Kind::Properties, 0));
                n = last + 1;
                run = runs.partition_point(|r| r.end <= n);
                continue;
            }
            while runs.get(run).is_some_and(|r| r.end <= n) {
                run += 1;
            }
            let mut end = n + 1;
            if let Some(blank) = runs.get(run)
                && blank.start <= n
                && state.is_none()
                && front.is_none_or(|last| n > last)
            {
                end = blank.end.min(range.end);
                run += 1;
            }
            let source = if (n..end).contains(&self.cursor_row) {
                self.cursor_row
            } else {
                n
            };
            let s = self.line_text(source);
            let next = next_fence(state, &s);
            while tables.get(table).is_some_and(|r| r.end <= source) {
                table += 1;
            }
            let k = if front.is_some_and(|last| source <= last) {
                Kind::Properties
            } else if state.is_some() || next.is_some() {
                Kind::Code
            } else if tables.get(table).is_some_and(|r| r.contains(&source)) {
                Kind::Table
            } else {
                kind(&s, false)
            };
            state = next;
            lines.push((s, k, source));
            n = end;
        }
        let mut out = Vec::new();
        let spacing = self.page.prefs.spacing();
        let extra = |text: &str| {
            u16::from(
                self.viewport_height >= 24
                    && self.page.prefs.heading_rhythm
                        == crate::commands::tree::tui::settings::page_prefs::HeadingRhythm::ByLevel
                    && !self.page.prefs.compact
                    && (text.trim_start().starts_with("# ")
                        || text.trim_start().starts_with("## ")),
            )
        };
        let gap = |n| Logical {
            source: n,
            last: n,
            virtual_gap: true,
            ..Default::default()
        };
        let mut i = 0;
        let mut prev = Kind::Blank;
        let mut chain = Kind::Blank;
        while i < lines.len() {
            let (s, k, n) = &lines[i];
            let k = *k;
            let n = *n;
            let next = lines.get(i + 1).map_or(Kind::Blank, |l| l.1);
            if mode != PreviewMode::Source {
                if k == Kind::Properties
                    && let Some(last) = folded
                {
                    let mut line = Logical {
                        source: 0,
                        last,
                        ..Default::default()
                    };
                    let mut cells = 0;
                    for c in s.graphemes(true) {
                        cells += c.width();
                        if cells > width {
                            break;
                        }
                        line.push(c, c, t.dim(), 0);
                    }
                    out.push(line);
                    i += 1;
                    prev = k;
                    chain = k;
                    continue;
                }
                if k == Kind::Blank {
                    let mut end = i + 1;
                    while end < lines.len() && lines[end].1 == Kind::Blank {
                        end += 1;
                    }
                    let focused = mode == PreviewMode::Live && n == self.cursor_row;
                    let count = spacing
                        + lines
                            .get(end)
                            .map_or(0, |l| if l.1 == Kind::Heading { extra(&l.0) } else { 0 });
                    if count > 0
                        || focused
                        || (i == 0 && end == lines.len())
                        || lines[i..end].iter().any(|(s, _, _)| !s.is_empty())
                    {
                        let source = if focused { self.cursor_row } else { n };
                        let mut line = Logical {
                            source,
                            ..Default::default()
                        };
                        projector.append(&mut line, source, s, k, Kind::Blank, false);
                        out.push(line);
                        out.extend((1..count).map(|_| gap(n)));
                    }
                    i = end;
                    prev = Kind::Blank;
                    continue;
                }
                if separate(prev, k) && !(chain == Kind::Item && k == Kind::Item) {
                    out.extend((0..spacing + extra(s)).map(|_| gap(n)));
                }
            }
            if k == Kind::Table
                && let Some(table) = tables
                    .get(tables.partition_point(|r| r.end <= n))
                    .filter(|r| r.contains(&n))
            {
                let stop = i + (table.end - n).min(lines.len() - i);
                projector.grid(&mut out, table, &lines[i..stop]);
                i = stop;
                prev = k;
                chain = k;
                continue;
            }
            if k == Kind::Code
                && mode != PreviewMode::Source
                && (mode == PreviewMode::Reading || n != self.cursor_row)
            {
                let fence = self.fences.fence_before(n);
                if next_fence(fence, s) != fence
                    && !s.chars().any(|c| {
                        marks::is_bidi_control(c) || matches!(Mark::of(c), Some(Mark::Control(_)))
                    })
                {
                    let label = s
                        .trim_start()
                        .trim_start_matches(['`', '~'])
                        .split_whitespace()
                        .next()
                        .unwrap_or_default();
                    out.push(Logical {
                        source: n,
                        last: n,
                        code: true,
                        edge: Some(fence.is_none()),
                        label: fence.is_none().then(|| label.to_string()),
                        ..Default::default()
                    });
                    prev = k;
                    chain = k;
                    i += 1;
                    continue;
                }
            }
            let continuing = mode == PreviewMode::Reading
                && !self.page.review.separates(n)
                && joins(prev, k)
                && marks::is_exact_markdown_hard_break(&lines[i - 1].0, true).is_none();
            let indent = spacing == 0
                && prev == Kind::Blank
                && chain == Kind::Text
                && k == Kind::Text
                && mode != PreviewMode::Source;
            if !joins(prev, k) {
                chain = k;
            }
            if !continuing {
                out.push(Logical {
                    source: n,
                    code: k == Kind::Code,
                    inset: if indent { 2 } else { 0 },
                    ..Default::default()
                });
            }
            let line = out.last_mut().unwrap();
            if continuing {
                line.push(" ", " ", t.page(), line.end);
            }
            projector.append(line, n, s, k, next, continuing);
            prev = k;
            i += 1;
        }
        out
    }
}
