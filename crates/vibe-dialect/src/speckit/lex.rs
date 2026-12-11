//! The lexer of the edition `speckit/1.4` (PROP-083 section 3).
//!
//! It turns the text of one file into numbered, normalised lines, masks the
//! lines that can never be structure (a fence, an HTML comment, a front
//! matter), finds the separator lines, the title line and the heading lines,
//! and links every heading to its parent and to the end of its section.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#LEXING-NORMALISATION");

use std::ops::Range;

use regex::{Captures, Regex};
use specmark::spec;

use super::rules;
use crate::diagnostic::Diagnostic;

/// Which heading lines open sections (PROP-083 #OUTLINE-HEADINGS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    /// `spec.md` and the constitution: `##` and `###`.
    Spec,
    /// Every other lowered file: `##` to `######`.
    Plain,
}

/// One line of a file after #LEXING-NORMALISATION.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The number of the line in the file, counted from 1.
    pub number: u32,
    /// The text without its line ending and without trailing spaces and tabs.
    pub text: String,
    /// The line lies in a fence, an HTML comment or the front matter.
    pub masked: bool,
    /// Inclusive end on a fence opener only (comments never own fences).
    pub(crate) fence_end: Option<usize>,
    /// The line is a separator line (#SEPARATOR-LINE).
    pub separator: bool,
}

impl Line {
    /// The line is empty after normalisation.
    pub fn is_blank(&self) -> bool {
        self.text.is_empty()
    }
}

/// One heading line and the section it opens (#OUTLINE-HEADINGS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// Index of the heading line in `Lexed::lines`.
    pub line: usize,
    /// The number of `#` characters.
    pub level: usize,
    /// The heading text: the line after the `#` run and one space.
    pub text: String,
    /// Index in `Lexed::lines` of the first line after the section.
    pub end: usize,
    /// Index in `Lexed::headings` of the nearest enclosing heading.
    pub parent: Option<usize>,
    /// SpecDoc suffix, parsed once independently of edition recognition.
    pub brace: vibe_specdoc::dialect_fragment::HeadingBraceOutcome,
}

impl Heading {
    pub(super) fn edition_title(&self) -> &str {
        use vibe_specdoc::dialect_fragment::HeadingBraceOutcome::*;
        match &self.brace {
            Plain => &self.text,
            Parsed { clean_title, .. } => clean_title,
            Invalid(_) => self
                .text
                .rsplit_once('{')
                .map_or(&*self.text, |(title, _)| title.trim_end()),
        }
    }

    /// Original heading prefix and edition title, without the SpecDoc suffix.
    pub(super) fn edition_line<'a>(&self, lexed: &'a Lexed) -> &'a str {
        lexed
            .lines
            .get(self.line)
            .and_then(|line| line.text.get(..self.level + 1 + self.edition_title().len()))
            .unwrap_or_default()
    }
}

/// The front matter of a file (#FRONT-MATTER).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontMatter {
    /// Index in `Lexed::lines` of the closing `---` line.
    pub end: usize,
    /// The lines between the two `---` lines, joined by LF.
    pub yaml: String,
}

/// Everything the lexer finds in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lexed {
    pub lines: Vec<Line>,
    pub front_matter: Option<FrontMatter>,
    /// Index in `lines` of the title line.
    pub title: Option<usize>,
    /// The heading lines in source order.
    pub headings: Vec<Heading>,
    /// What #RULE-UNCLOSED-REGION reports.
    pub diagnostics: Vec<Diagnostic>,
}

impl Lexed {
    /// The lines of the body of the preamble (`None`) or of heading `heading`:
    /// after its heading line, up to its first child heading line or the end
    /// of its section (#BODY-TEXT).
    pub fn body(&self, heading: Option<usize>) -> Range<usize> {
        let Some(index) = heading else {
            return 0..self
                .headings
                .first()
                .map_or(self.lines.len(), |first| first.line);
        };
        let Some(own) = self.headings.get(index) else {
            return 0..0;
        };
        let stop = self
            .headings
            .get(index + 1)
            .filter(|next| next.line < own.end)
            .map_or(own.end, |next| next.line);
        own.line + 1..stop
    }
}

/// Lex the text of `file` for the outline `outline` (PROP-083 section 3).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#LEXING-NORMALISATION")]
pub fn lex(file: &str, text: &str, outline: Outline) -> Lexed {
    let mut lines = normalise(text);
    let front_matter = front_matter(&mut lines);
    let start = front_matter.as_ref().map_or(0, |front| front.end + 1);
    let mut diagnostics = Vec::new();
    mask_regions(file, &mut lines, start, &mut diagnostics);
    let title = lines.iter().position(|line| {
        !line.masked
            && line
                .text
                .strip_prefix("# ")
                .is_some_and(|rest| !rest.is_empty())
    });
    let mut headings = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.masked {
            continue;
        }
        if let Some((level, text)) = heading_parts(&line.text, outline) {
            headings.push(Heading {
                line: index,
                level,
                text: text.to_string(),
                end: lines.len(),
                parent: None,
                brace: vibe_specdoc::dialect_fragment::parse_heading_brace_attrs(text),
            });
        }
    }
    link_outline(&mut headings);
    mark_separators(&mut lines, title, &headings);
    Lexed {
        lines,
        front_matter,
        title,
        headings,
        diagnostics,
    }
}

/// #LEXING-NORMALISATION: drop a byte order mark, turn CR LF into LF,
/// split at LF and strip trailing spaces and tabs from every line.
fn normalise(text: &str) -> Vec<Line> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.is_empty() {
        return Vec::new();
    }
    let text = text.replace("\r\n", "\n");
    let body = text.strip_suffix('\n').unwrap_or(&text);
    body.split('\n')
        .enumerate()
        .map(|(index, raw)| Line {
            number: u32::try_from(index + 1).unwrap_or(u32::MAX),
            text: raw.trim_end_matches([' ', '\t']).to_string(),
            masked: false,
            fence_end: None,
            separator: false,
        })
        .collect()
}

/// #FRONT-MATTER: line 1 is `---` and a later line is `---`.
fn front_matter(lines: &mut [Line]) -> Option<FrontMatter> {
    if lines.first()?.text != "---" {
        return None;
    }
    let end = lines.iter().skip(1).position(|line| line.text == "---")? + 1;
    let yaml = lines
        .get(1..end)
        .unwrap_or_default()
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for line in lines.iter_mut().take(end + 1) {
        line.masked = true;
    }
    Some(FrontMatter { end, yaml })
}

/// What opens a masked region at a line (#FENCE-MASKING, #HTML-COMMENT-MASKING).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opening {
    /// A fence of `run` times `mark`.
    Fence { mark: char, run: usize },
    /// An HTML comment.
    Comment,
}

/// The region that opens at `text`, if any.
fn opening(text: &str) -> Option<Opening> {
    let rest = text.trim_start_matches([' ', '\t']);
    if rest.starts_with("<!--") {
        return Some(Opening::Comment);
    }
    let mark = rest
        .chars()
        .next()
        .filter(|first| *first == '`' || *first == '~')?;
    let run = rest.chars().take_while(|c| *c == mark).count();
    if run < 3 || (mark == '`' && rest.chars().skip(run).any(|c| c == '`')) {
        return None;
    }
    Some(Opening::Fence { mark, run })
}

/// Whether `text` closes a fence of `run` times `mark`.
fn closes_fence(text: &str, mark: char, run: usize) -> bool {
    let rest = text.trim_start_matches([' ', '\t']);
    rest.chars().count() >= run && rest.chars().all(|c| c == mark)
}

/// Mask every fence and HTML comment from line index `start` on, in one
/// pass: inside a fence no comment opens, inside a comment no fence opens.
fn mask_regions(file: &str, lines: &mut [Line], start: usize, diagnostics: &mut Vec<Diagnostic>) {
    let mut index = start;
    while let Some(line) = lines.get(index) {
        let Some(open) = opening(&line.text) else {
            index += 1;
            continue;
        };
        let close = match open {
            Opening::Fence { mark, run } => (index + 1..lines.len()).find(|&later| {
                lines
                    .get(later)
                    .is_some_and(|candidate| closes_fence(&candidate.text, mark, run))
            }),
            Opening::Comment => {
                let after = line
                    .text
                    .trim_start_matches([' ', '\t'])
                    .get(4..)
                    .unwrap_or_default();
                if after.contains("-->") {
                    Some(index)
                } else {
                    (index + 1..lines.len()).find(|&later| {
                        lines
                            .get(later)
                            .is_some_and(|candidate| candidate.text.contains("-->"))
                    })
                }
            }
        };
        let last = close.unwrap_or(lines.len().saturating_sub(1));
        if close.is_none() {
            let opened = line.number;
            let end = lines
                .get(last)
                .map_or(opened, |final_line| final_line.number);
            diagnostics.push(match open {
                Opening::Fence { .. } => rules::unclosed_fence(file, opened, end),
                Opening::Comment => rules::unclosed_comment(file, opened, end),
            });
        }
        if matches!(open, Opening::Fence { .. }) {
            lines[index].fence_end = Some(last);
        }
        for masked in lines.iter_mut().take(last + 1).skip(index) {
            masked.masked = true;
        }
        index = last + 1;
    }
}

/// The level and the text of a heading line of `outline` (#OUTLINE-HEADINGS).
fn heading_parts(text: &str, outline: Outline) -> Option<(usize, &str)> {
    let level = text.chars().take_while(|c| *c == '#').count();
    let levels = match outline {
        Outline::Spec => 2..=3,
        Outline::Plain => 2..=6,
    };
    if !levels.contains(&level) {
        return None;
    }
    let rest = text.get(level..)?.strip_prefix(' ')?;
    (!rest.is_empty()).then_some((level, rest))
}

/// Give every heading the end of its section and its parent: a section
/// ends before the next heading of the same or a lower level.
fn link_outline(headings: &mut [Heading]) {
    let mut open: Vec<usize> = Vec::new();
    for index in 0..headings.len() {
        let Some(heading) = headings.get(index) else {
            break;
        };
        let (level, line) = (heading.level, heading.line);
        while let Some(&top) = open.last() {
            let Some(enclosing) = headings.get_mut(top) else {
                break;
            };
            if enclosing.level < level {
                break;
            }
            enclosing.end = line;
            open.pop();
        }
        if let Some(heading) = headings.get_mut(index) {
            heading.parent = open.last().copied();
        }
        open.push(index);
    }
}

/// #SEPARATOR-LINE: `---` outside a masked region whose previous line is
/// blank, the title line or a heading line, or does not exist.
fn mark_separators(lines: &mut [Line], title: Option<usize>, headings: &[Heading]) {
    for index in 0..lines.len() {
        let after_structure = match index.checked_sub(1) {
            None => true,
            Some(previous) => {
                lines.get(previous).is_some_and(Line::is_blank)
                    || title == Some(previous)
                    || headings.iter().any(|heading| heading.line == previous)
            }
        };
        if let Some(line) = lines.get_mut(index) {
            line.separator = !line.masked && line.text == "---" && after_structure;
        }
    }
}

/// A pattern of this edition (PROP-083 #REGEX-NOTATION). Every source is a
/// literal of this edition; one that did not compile would match no line,
/// and the tests of the edition would fail.
pub fn pattern(source: &str) -> Option<Regex> {
    Regex::new(source).ok()
}

/// Whether `pattern` matches `text`.
pub fn is_match(pattern: &Option<Regex>, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|compiled| compiled.is_match(text))
}

/// The captures of `pattern` in `text`.
pub fn captures<'t>(pattern: &Option<Regex>, text: &'t str) -> Option<Captures<'t>> {
    pattern.as_ref()?.captures(text)
}

/// Group `index` of `found`, or `""` when the group took no part in the match.
pub fn group<'t>(found: &Captures<'t>, index: usize) -> &'t str {
    found.get(index).map_or("", |matched| matched.as_str())
}
