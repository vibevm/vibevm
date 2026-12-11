//! The lexer of the edition openspec/2.2 (PROP-082 section 2): normalised lines, masked fences, headings with line numbers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#LEXING-NORMALISATION");

use crate::diagnostic::Diagnostic;
use crate::{DialectFactOrigin, blocks::lower_blocks_with_origins};
use std::ops::Range;
use vibe_specdoc::doc::{Block, BlockNode};

/// The normalised lines of one source file and the fence mask at the same indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lexed {
    pub lines: Vec<String>,
    pub masked: Vec<bool>,
}

impl Lexed {
    pub fn len(&self) -> usize {
        self.lines.len()
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    fn visible(&self, index: usize) -> Option<&str> {
        if *self.masked.get(index)? {
            return None;
        }
        self.lines.get(index).map(String::as_str)
    }

    pub fn heading(&self, index: usize) -> Option<Heading> {
        self.visible(index).and_then(heading)
    }
    pub fn is_boundary(&self, index: usize) -> bool {
        self.visible(index).is_some_and(is_boundary_line)
    }
    pub fn requirement_header(&self, index: usize) -> Option<String> {
        self.visible(index).and_then(requirement_header_key)
    }
    pub fn is_scenario_header(&self, index: usize) -> bool {
        self.visible(index).is_some_and(is_scenario_header_line)
    }
    pub fn ends_scenario_body(&self, index: usize) -> bool {
        self.visible(index).is_some_and(ends_scenario_body_line)
    }
}

/// Decode UTF-8 before interpreting any OpenSpec structure.
pub fn lex(bytes: &[u8]) -> Option<Lexed> {
    let lines = split_lines(&normalise(std::str::from_utf8(bytes).ok()?));
    let masked = mask_fences(&lines);
    Some(Lexed { lines, masked })
}

pub fn normalise(text: &str) -> String {
    text.strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n")
}
pub fn split_lines(text: &str) -> Vec<String> {
    text.split_terminator('\n').map(str::to_owned).collect()
}

/// Mask opening and closing delimiters as well as their contents.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#FENCE-MASKING")]
pub fn mask_fences(lines: &[String]) -> Vec<bool> {
    let mut fence = None;
    lines
        .iter()
        .map(|line| {
            let line = line.trim_start();
            let first = line.as_bytes().first().copied();
            let run = line.bytes().take_while(|&b| Some(b) == first).count();
            if let Some((delimiter, width)) = fence {
                if first == Some(delimiter) && run >= width && line[run..].trim().is_empty() {
                    fence = None;
                }
                return true;
            }
            if let Some(delimiter @ (b'`' | b'~')) = first
                && run >= 3
                && (delimiter != b'`' || !line[run..].contains('`'))
            {
                fence = Some((delimiter, run));
                return true;
            }
            false
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: usize,
    pub title: String,
}

fn hashes(line: &str) -> (usize, &str) {
    let rest = line.trim_start_matches('#');
    (line.len() - rest.len(), rest)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-LINE")]
pub fn heading(line: &str) -> Option<Heading> {
    let (level, rest) = hashes(line);
    let mut chars = rest.chars();
    if !(1..=6).contains(&level) || !chars.next()?.is_whitespace() || chars.as_str().is_empty() {
        return None;
    }
    Some(Heading {
        level,
        title: heading_title(rest.trim_start()),
    })
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-CLOSING-SEQUENCE"
)]
pub fn heading_title(captured: &str) -> String {
    let t = captured.trim_end_matches([' ', '\t']);
    let u = t.trim_end_matches('#');
    if u.len() < t.len() && u.ends_with([' ', '\t']) {
        u.trim().to_owned()
    } else {
        captured.trim().to_owned()
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-LINE")]
pub fn is_boundary_line(line: &str) -> bool {
    line.strip_prefix("##")
        .is_some_and(|s| s.starts_with(char::is_whitespace))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-LINE")]
pub fn requirement_header_key(line: &str) -> Option<String> {
    let rest = line.strip_prefix("###")?.trim_start();
    let rest = strip_prefix_ascii(rest, "Requirement:")?;
    (!rest.is_empty()).then(|| heading_title(rest.trim_start()))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-LINE")]
pub fn is_scenario_header_line(line: &str) -> bool {
    line.strip_prefix("####")
        .is_some_and(|s| s.starts_with(char::is_whitespace))
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-CLOSING-SEQUENCE"
)]
pub fn scenario_key(line: &str) -> String {
    let title = heading_title(line.strip_prefix("####").unwrap_or(line).trim_start());
    strip_prefix_ascii(&title, "Scenario:")
        .unwrap_or(&title)
        .trim()
        .to_owned()
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-LINE")]
pub fn ends_scenario_body_line(line: &str) -> bool {
    let (level, rest) = hashes(line);
    (1..=4).contains(&level) && rest.starts_with(char::is_whitespace)
}

pub fn is_blank(line: &str) -> bool {
    line.bytes().all(|b| matches!(b, b' ' | b'\t'))
}
pub fn has_text(line: &str) -> bool {
    !line.trim().is_empty()
}
pub fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
}
fn strip_prefix_ascii<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    starts_with_ignore_ascii_case(text, prefix).then(|| &text[prefix.len()..])
}
pub fn line_number(index: usize) -> u32 {
    u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineRole {
    Markdown,
    Text,
    Omit,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#LINES-TO-BLOCKS")]
pub fn lines_to_blocks(
    lexed: &Lexed,
    file: &str,
    range: Range<usize>,
    fact_origins: &mut Vec<DialectFactOrigin>,
    role: impl Fn(usize) -> LineRole,
) -> (Vec<BlockNode>, Vec<Diagnostic>) {
    let end = range.end.min(lexed.len());
    let mut start = range.start.min(end);
    let mut blocks = Vec::new();
    let mut diagnostics = Vec::new();
    let mut flush = |run: Range<usize>, blocks: &mut Vec<BlockNode>| {
        let lines = &lexed.lines[run.clone()];
        if lines.iter().any(|s| has_text(s)) {
            let lowered =
                lower_blocks_with_origins(&lines.join("\n"), file, line_number(run.start));
            blocks.extend(lowered.blocks);
            diagnostics.extend(lowered.diagnostics);
            fact_origins.extend(lowered.fact_origins);
        }
    };
    for (i, line) in lexed.lines.iter().enumerate().take(end).skip(start) {
        let current = role(i);
        if current == LineRole::Markdown {
            continue;
        }
        flush(start..i, &mut blocks);
        if current == LineRole::Text {
            blocks.push(BlockNode::plain(Block::Fence {
                lang: Some("text".into()),
                fact: None,
                text: line.clone(),
            }));
        }
        start = i + 1;
    }
    flush(start..end, &mut blocks);
    (blocks, diagnostics)
}
