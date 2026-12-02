//! Source offsets collected at the same scalar extraction sites as the pivot.

use std::cell::RefCell;

#[derive(Debug, Clone)]
pub(crate) struct TextSource {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) value: String,
    /// Original source offset for each emitted UTF-8 byte, then the final gap.
    pub(crate) bytes: Vec<usize>,
}

#[derive(Debug, Clone)]
pub(crate) struct HeadingSource {
    pub(crate) start: usize,
    pub(crate) end: usize,
}

#[derive(Default)]
pub(super) struct Capture {
    pub(super) texts: RefCell<Vec<TextSource>>,
    pub(super) headings: RefCell<Vec<HeadingSource>>,
}

pub(crate) struct SourceMap {
    pub(crate) texts: Vec<TextSource>,
    pub(crate) headings: Vec<HeadingSource>,
}

impl Capture {
    pub(super) fn finish(self) -> SourceMap {
        SourceMap {
            texts: self.texts.into_inner(),
            headings: self.headings.into_inner(),
        }
    }
}

impl super::Adapter<'_> {
    pub(super) fn line_offset(&self, one_based: usize) -> usize {
        self.physical[one_based - 1]
    }

    /// Map an offset in progress-core's LF-joined document to a source byte.
    fn original(&self, pos: usize) -> usize {
        let line = self.normalized.partition_point(|&start| start <= pos) - 1;
        let col = pos - self.normalized[line];
        let cr = self.lines.get(line).is_some_and(|s| col == s.len())
            && self
                .physical
                .get(line + 1)
                .is_some_and(|&next| next == self.physical[line] + col + 2);
        self.physical[line] + col + usize::from(cr)
    }

    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-090#STATUS-RELATES-PLACEMENT"
    )]
    pub(super) fn source_bytes(&self, start: usize, len: usize) -> Vec<usize> {
        (start..=start + len)
            .map(|pos| self.original(pos))
            .collect()
    }

    pub(super) fn record_plain(
        &self,
        block: &progress_core::doc::Block,
        start: usize,
        end: usize,
        trimmed: &str,
    ) {
        if let Some(capture) = &self.capture {
            let base = self.normalized[block.line_start - 1];
            let offset = trimmed.as_ptr() as usize - block.source_text.as_ptr() as usize;
            capture.texts.borrow_mut().push(TextSource {
                start: self.original(base + start),
                end: self.original(base + end),
                bytes: self.source_bytes(base + offset, trimmed.len()),
                value: trimmed.to_owned(),
            });
        }
    }

    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-090#STATUS-RELATES-PLACEMENT"
    )]
    pub(super) fn fact_text(
        &self,
        b: &progress_core::doc::Block,
        f: &progress_core::doc::Fact,
        effective: &str,
        trimmed: &str,
    ) -> String {
        use progress_core::doc::FactKind;
        use progress_core::parse::blockquote_prefix_len;
        let body = &b.source_text[f.span.0..f.span.1];
        let start = self.normalized[b.line_start - 1] + f.span.0;
        let end = self.normalized[b.line_start - 1] + f.span.1;
        let offset = trimmed.as_ptr() as usize - effective.as_ptr() as usize;
        let base = start + offset;
        let mut value = String::new();
        let mut skipped = Vec::new();
        let mut cursor = 0;
        for &number in self.literals.range(f.line..=b.line_end) {
            let pos = self.normalized[number - 1];
            if pos >= end || pos >= base + trimmed.len() {
                break;
            }
            if pos < base {
                continue;
            }
            let at = pos - base;
            let line = self.lines[number - 1];
            let past = line.len() - line.trim_start_matches('\\').len() + 1;
            value.push_str(&trimmed[cursor..at]);
            value.push_str(&line[1..past]);
            cursor = at + past;
            skipped.push(at);
        }
        value.push_str(&trimmed[cursor..]);
        if let Some(capture) = &self.capture {
            let quoted = (f.kind == FactKind::Para || f.kind == FactKind::Lead)
                && body.lines().all(|line| line.trim_start().starts_with('>'));
            let mut origins = Vec::new();
            if quoted {
                let mut offset = start;
                for (index, line) in body.lines().enumerate() {
                    if index > 0 {
                        origins.push(offset.saturating_sub(1));
                    }
                    let indent = line.len() - line.trim_start().len();
                    let prefix = indent + blockquote_prefix_len(&line[indent..]);
                    origins.extend(offset + prefix..offset + line.len());
                    offset += line.len() + 1;
                }
                origins.push(end);
            } else {
                origins.extend(start..=end);
            }
            let mut skip = skipped.into_iter().peekable();
            let bytes = origins[offset..=offset + trimmed.len()]
                .iter()
                .enumerate()
                .filter(|(i, _)| skip.next_if_eq(i).is_none())
                .map(|(_, &pos)| self.original(pos))
                .collect();
            capture.texts.borrow_mut().push(TextSource {
                start: self.original(start),
                end: self.original(end),
                value: value.clone(),
                bytes,
            });
        }
        value
    }
}
