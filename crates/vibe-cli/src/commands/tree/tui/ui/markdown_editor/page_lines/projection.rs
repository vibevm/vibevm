#![deny(unsafe_code)]
use super::*;
impl MarkdownEditor {
    pub(in super::super) fn plain_paragraph(&self, row: usize) -> bool {
        let line = self.line_text(row);
        self.front_matter_end_line().is_none_or(|end| row > end)
            && kind(&line, self.fences.block(row).is_some()) == Kind::Text
            && !line.starts_with('\t')
            && !line.starts_with("    ")
            && super::super::section_ops::heading(&line).is_none()
            && !self
                .document_outline()
                .tables
                .iter()
                .any(|t| t.contains(&row))
    }
    pub(in super::super) fn page_lines(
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
