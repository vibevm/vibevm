//! Deterministic, pure-Rust Markdown composition engine built atop [`crate::commonmark`].
//!
//! Preserves YAML frontmatter, dominant line endings (`LF` vs `CRLF`), and PROP-074
//! managed boot prefixes (`<vibevm>...</vibevm>` and `vibe:lane-begin` / `vibe:lane-end`).
//!
//! ```
//! use vibe_specdoc::compose::{compose, ComposeLayer, ComposeStrategy};
//!
//! let base = "# Guide\n\n## Overview\nOld overview.\n\n## Details\nKeep me.\n";
//! let layer = ComposeLayer::new(
//!     ComposeStrategy::ReplaceSection { selector: "overview".into() },
//!     "## Overview\nNew overview.\n",
//! );
//! let out = compose(base, &[layer]).expect("composes");
//! assert!(out.contains("New overview."));
//! assert!(out.contains("## Details\nKeep me.\n"));
//! ```

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-045#ORDINARY-COMMONMARK-PARSER");

use std::fmt;
use std::ops::Range;

use crate::commonmark::{CommonMarkDoc, NodeKind};

/// Dominant line ending of a Markdown document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}
impl LineEnding {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::Crlf => "\r\n",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lf => "lf",
            Self::Crlf => "crlf",
        }
    }
}

/// Strategy applied by a single [`ComposeLayer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposeStrategy {
    /// Replaces document body; nearest `Replace` truncates earlier layers in the stack.
    Replace,
    /// Prepends content before the body (after YAML frontmatter and managed boot prefix).
    Prepend,
    /// Appends content after the body with clean newline separation.
    Append,
    /// Wraps current body by substituting exact `placeholder` (must appear exactly once).
    Wrap { placeholder: String },
    /// Replaces a single ATX heading section matched by normalized heading text or slug.
    ReplaceSection { selector: String },
}

/// One overlay layer in a composition sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposeLayer {
    pub label: Option<String>,
    pub strategy: ComposeStrategy,
    pub content: String,
}
impl ComposeLayer {
    pub fn new(strategy: ComposeStrategy, content: impl Into<String>) -> Self {
        Self {
            label: None,
            strategy,
            content: content.into(),
        }
    }
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// Matched ATX section coordinates within the document at application time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionMatch {
    pub heading: String,
    pub level: u8,
    pub byte_start: usize,
    pub byte_end: usize,
    pub line_start: usize,
    pub line_end: usize,
}

/// Placeholder check metadata recorded for [`ComposeStrategy::Wrap`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderMatch {
    pub placeholder: String,
    pub byte_offset: usize,
    pub occurrences: usize,
}

/// Whether a layer was applied or truncated by a subsequent [`ComposeStrategy::Replace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerDisposition {
    Applied,
    TruncatedByReplace { replaced_by_index: usize },
}

/// Execution summary for one layer in [`ComposePlan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerPlan {
    pub index: usize,
    pub label: Option<String>,
    pub strategy: ComposeStrategy,
    pub disposition: LayerDisposition,
    pub section_match: Option<SectionMatch>,
    pub placeholder_match: Option<PlaceholderMatch>,
}

/// Complete deterministic composition plan and resulting Markdown output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposePlan {
    pub line_ending: LineEnding,
    pub preserved_frontmatter: bool,
    pub preserved_managed_prefix: bool,
    pub effective_start_index: usize,
    pub layers: Vec<LayerPlan>,
    pub output: String,
}

/// Fail-closed error returned by [`compose_plan`] and [`compose`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposeError {
    EmptyPlaceholder,
    PlaceholderNotFound { placeholder: String },
    PlaceholderAmbiguous { placeholder: String, count: usize },
    EmptySelector,
    SectionNotFound { selector: String },
    SectionAmbiguous { selector: String, count: usize },
    ManagedPrefixViolation { reason: String },
}
impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPlaceholder => f.write_str("wrap placeholder must not be empty"),
            Self::PlaceholderNotFound { placeholder: p } => {
                write!(f, "wrap placeholder `{p}` not found in layer")
            }
            Self::PlaceholderAmbiguous {
                placeholder: p,
                count: n,
            } => write!(
                f,
                "wrap placeholder `{p}` is ambiguous ({n} occurrences; expected 1)"
            ),
            Self::EmptySelector => f.write_str("section selector must not be empty"),
            Self::SectionNotFound { selector: s } => write!(f, "ATX section `{s}` not found"),
            Self::SectionAmbiguous {
                selector: s,
                count: n,
            } => write!(
                f,
                "ATX section `{s}` is ambiguous ({n} matches; expected 1)"
            ),
            Self::ManagedPrefixViolation { reason } => {
                write!(f, "managed boot prefix violation: {reason}")
            }
        }
    }
}
impl std::error::Error for ComposeError {}

/// Compute the full composition plan and resulting Markdown document.
pub fn compose_plan(base: &str, layers: &[ComposeLayer]) -> Result<ComposePlan, ComposeError> {
    let line_ending = detect_line_ending(base);
    let (fm, managed, sep, body_slice) = split_protected_prefix(base)?;
    let prefix = format!("{fm}{managed}{sep}");
    let protected = extract_protected_headings(managed);
    let mut body = body_slice.to_owned();
    let last_replace = layers
        .iter()
        .rposition(|l| matches!(l.strategy, ComposeStrategy::Replace));
    let mut plan_layers = Vec::with_capacity(layers.len());

    for (index, layer) in layers.iter().enumerate() {
        let mut entry = LayerPlan {
            index,
            label: layer.label.clone(),
            strategy: layer.strategy.clone(),
            disposition: LayerDisposition::Applied,
            section_match: None,
            placeholder_match: None,
        };
        if let Some(replaced_by_index) = last_replace
            && index < replaced_by_index
        {
            entry.disposition = LayerDisposition::TruncatedByReplace { replaced_by_index };
            plan_layers.push(entry);
            continue;
        }
        let content = normalize_line_endings(&layer.content, line_ending);
        if !find_managed_spans(&content)?.is_empty() {
            return Err(managed_err("layer must not inject managed boot markers"));
        }
        match &layer.strategy {
            ComposeStrategy::Replace => {
                if !find_managed_spans(&body)?.is_empty() {
                    return Err(managed_err(
                        "replace would strip an embedded managed boot block",
                    ));
                }
                body = content;
            }
            ComposeStrategy::Prepend => body = apply_edge(&body, &content, line_ending, true),
            ComposeStrategy::Append => body = apply_edge(&body, &content, line_ending, false),
            ComposeStrategy::Wrap { placeholder } => {
                let (next, m) = apply_wrap(&body, &content, placeholder)?;
                body = next;
                entry.placeholder_match = Some(m);
            }
            ComposeStrategy::ReplaceSection { selector } => {
                let ctx = (prefix.as_str(), protected.as_slice(), line_ending);
                let (next, m) = apply_replace_section(ctx, &body, &content, selector)?;
                body = next;
                entry.section_match = Some(m);
            }
        }
        plan_layers.push(entry);
    }

    let mut output = format!("{fm}{managed}");
    if !body.is_empty() {
        if !sep.is_empty() {
            output.push_str(sep);
        } else if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(line_ending.as_str());
        }
        output.push_str(&body);
    }
    Ok(ComposePlan {
        line_ending,
        preserved_frontmatter: !fm.is_empty(),
        preserved_managed_prefix: !managed.is_empty(),
        effective_start_index: last_replace.unwrap_or(0),
        layers: plan_layers,
        output,
    })
}

/// Compose `base` with `layers` and return the resulting Markdown string.
pub fn compose(base: &str, layers: &[ComposeLayer]) -> Result<String, ComposeError> {
    compose_plan(base, layers).map(|plan| plan.output)
}

fn managed_err(reason: impl Into<String>) -> ComposeError {
    ComposeError::ManagedPrefixViolation {
        reason: reason.into(),
    }
}
fn count_nl(s: &str) -> usize {
    s.bytes().filter(|&b| b == b'\n').count()
}
fn detect_line_ending(text: &str) -> LineEnding {
    let crlf = text.matches("\r\n").count();
    let lf = count_nl(text).saturating_sub(crlf);
    [LineEnding::Lf, LineEnding::Crlf][usize::from(crlf > 0 && crlf >= lf)]
}
fn normalize_line_endings(text: &str, ending: LineEnding) -> String {
    let lf = text.replace("\r\n", "\n");
    match ending {
        LineEnding::Lf => lf,
        LineEnding::Crlf => lf.replace('\n', "\r\n"),
    }
}
fn line_slices(input: &str) -> Vec<(usize, usize, &str)> {
    let mut start = 0;
    input
        .split_inclusive('\n')
        .map(|c| {
            let end = start + c.len();
            let row = (start, end, c.trim_end_matches(['\r', '\n']));
            start = end;
            row
        })
        .collect()
}
fn split_yaml_frontmatter(input: &str) -> usize {
    let lines = line_slices(input);
    if !lines
        .first()
        .is_some_and(|(_, _, t)| t.trim_end_matches([' ', '\t']) == "---")
    {
        return 0;
    }
    lines[1..]
        .iter()
        .find(|(_, _, t)| matches!(t.trim_end_matches([' ', '\t']), "---" | "..."))
        .map_or(0, |(_, e, _)| *e)
}
fn is_lane(line: &str, kind: &str) -> bool {
    let t = line.trim_start();
    t == kind || (t.starts_with(kind) && t.as_bytes().get(kind.len()) == Some(&b' '))
}
fn is_managed_marker(raw: &str) -> bool {
    matches!(raw.trim(), "<vibevm>" | "</vibevm>")
        || is_lane(raw, "vibe:lane-begin")
        || is_lane(raw, "vibe:lane-end")
}
fn fence_ranges(text: &str) -> Vec<Range<usize>> {
    CommonMarkDoc::parse(text)
        .nodes()
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Fence { .. }))
        .map(|n| n.span.clone())
        .collect()
}
fn in_ranges(offset: usize, ranges: &[Range<usize>]) -> bool {
    ranges.iter().any(|r| r.start <= offset && offset < r.end)
}

fn find_managed_spans(text: &str) -> Result<Vec<Range<usize>>, ComposeError> {
    let (fences, lines) = (fence_ranges(text), line_slices(text));
    let (mut spans, mut i) = (Vec::new(), 0);
    while i < lines.len() {
        let (start, _, raw) = lines[i];
        let t = raw.trim();
        let closer: Option<fn(&str) -> bool> = if in_ranges(start, &fences) {
            None
        } else if t == "<vibevm>" {
            Some(|l: &str| l.trim() == "</vibevm>")
        } else if is_lane(raw, "vibe:lane-begin") {
            Some(|l: &str| is_lane(l, "vibe:lane-end"))
        } else if t == "</vibevm>" || is_lane(raw, "vibe:lane-end") {
            return Err(managed_err(format!("unmatched closing marker `{t}`")));
        } else {
            None
        };
        if let Some(is_close) = closer {
            let Some((end_idx, (_, end_byte, _))) = lines
                .iter()
                .enumerate()
                .skip(i + 1)
                .find(|(_, (s, _, l))| !in_ranges(*s, &fences) && is_close(l))
            else {
                return Err(managed_err(format!("unclosed managed block `{t}`")));
            };
            spans.push(start..*end_byte);
            i = end_idx + 1;
        } else {
            i += 1;
        }
    }
    Ok(spans)
}

fn split_protected_prefix(base: &str) -> Result<(&str, &str, &str, &str), ComposeError> {
    let fm_end = split_yaml_frontmatter(base);
    let after_fm = &base[fm_end..];
    let mut m_end = 0;
    for span in find_managed_spans(after_fm)? {
        if after_fm[m_end..span.start].trim().is_empty() {
            m_end = span.end;
        } else {
            break;
        }
    }
    let rest = &after_fm[m_end..];
    let sep_len = if fm_end > 0 || m_end > 0 {
        line_slices(rest)
            .into_iter()
            .take_while(|(_, _, t)| t.trim().is_empty())
            .last()
            .map_or(0, |(_, e, _)| e)
    } else {
        0
    };
    Ok((
        &base[..fm_end],
        &after_fm[..m_end],
        &rest[..sep_len],
        &rest[sep_len..],
    ))
}
fn apply_edge(body: &str, content: &str, ending: LineEnding, prepend: bool) -> String {
    if content.is_empty() {
        return body.to_owned();
    }
    if body.is_empty() {
        return content.to_owned();
    }
    let sep = ending.as_str();
    if prepend {
        let h = content.trim_end_matches(['\r', '\n']);
        let t = body.trim_start_matches(['\r', '\n']);
        return format!("{h}{sep}{sep}{t}");
    }
    let nl = ["", sep][usize::from(body.ends_with('\n') || content.ends_with('\n'))];
    let h = body.trim_end_matches(['\r', '\n']);
    let t = content.trim_matches(['\r', '\n']);
    format!("{h}{sep}{sep}{t}{nl}")
}
fn apply_wrap(
    body: &str,
    template: &str,
    placeholder: &str,
) -> Result<(String, PlaceholderMatch), ComposeError> {
    if placeholder.is_empty() {
        return Err(ComposeError::EmptyPlaceholder);
    }
    let matches: Vec<_> = template.match_indices(placeholder).collect();
    let p = placeholder.to_owned();
    match matches.as_slice() {
        [] => Err(ComposeError::PlaceholderNotFound { placeholder: p }),
        [(offset, _)] if !template[*offset + 1..].contains(placeholder) => {
            let out = format!(
                "{}{body}{}",
                &template[..*offset],
                &template[*offset + p.len()..]
            );
            let m = PlaceholderMatch {
                placeholder: p,
                byte_offset: *offset,
                occurrences: 1,
            };
            Ok((out, m))
        }
        many => Err(ComposeError::PlaceholderAmbiguous {
            placeholder: p,
            count: many.len().max(2),
        }),
    }
}

struct AtxSection {
    title: String,
    level: u8,
    span: Range<usize>,
}
fn is_atx_heading(raw: &str) -> bool {
    let first = raw.split('\n').next().unwrap_or("").trim_end_matches('\r');
    let trimmed = first.trim_start_matches(' ');
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    first.len() - trimmed.len() <= 3
        && (1..=6).contains(&hashes)
        && matches!(trimmed.as_bytes().get(hashes), None | Some(b' ' | b'\t'))
}
fn atx_sections(body: &str) -> Vec<AtxSection> {
    let doc = CommonMarkDoc::parse(body);
    doc.nodes()
        .iter()
        .filter_map(|node| match &node.kind {
            NodeKind::Section {
                level,
                title,
                heading_span,
            } if !std::iter::successors(node.parent, |&id| doc.node(id)?.parent).any(|id| {
                doc.node(id)
                    .is_some_and(|n| matches!(n.kind, NodeKind::Container(_)))
            }) && body.get(heading_span.clone()).is_some_and(is_atx_heading) =>
            {
                Some(AtxSection {
                    title: title.clone(),
                    level: *level,
                    span: node.span.clone(),
                })
            }
            _ => None,
        })
        .collect()
}
fn extract_protected_headings(managed: &str) -> Vec<AtxSection> {
    if managed.is_empty() {
        return Vec::new();
    }
    let inner: String = line_slices(managed)
        .into_iter()
        .filter(|(_, _, l)| !is_managed_marker(l))
        .map(|(_, _, l)| format!("{l}\n"))
        .collect();
    atx_sections(&inner)
}
fn normalize_text(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn split_anchor(title: &str) -> (&str, Option<&str>) {
    if let Some(rest) = title.strip_suffix('}')
        && let Some((head, anchor)) = rest.rsplit_once("{#")
        && !anchor.is_empty()
        && !anchor.chars().any(char::is_whitespace)
    {
        return (head.trim_end(), Some(anchor));
    }
    (title, None)
}
fn slugify(s: &str) -> String {
    let (mut slug, mut dash) = (String::new(), false);
    for ch in s.trim().trim_start_matches('#').chars() {
        if ch.is_alphanumeric() {
            slug.extend(ch.to_lowercase());
            dash = false;
        } else if !slug.is_empty() && !dash {
            slug.push('-');
            dash = true;
        }
    }
    slug.trim_end_matches('-').to_owned()
}
fn match_sections<'a>(sections: &'a [AtxSection], selector: &str) -> Vec<&'a AtxSection> {
    let norm = normalize_text(selector);
    let exact: Vec<_> = sections
        .iter()
        .filter(|s| {
            normalize_text(&s.title) == norm || normalize_text(split_anchor(&s.title).0) == norm
        })
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let sel_slug = slugify(selector);
    if sel_slug.is_empty() {
        return Vec::new();
    }
    sections
        .iter()
        .filter(|s| {
            let (base, anchor) = split_anchor(&s.title);
            anchor.is_some_and(|a| slugify(a) == sel_slug) || slugify(base) == sel_slug
        })
        .collect()
}

fn apply_replace_section(
    (prefix, protected, ending): (&str, &[AtxSection], LineEnding),
    body: &str,
    replacement: &str,
    selector: &str,
) -> Result<(String, SectionMatch), ComposeError> {
    if selector.trim().is_empty() {
        return Err(ComposeError::EmptySelector);
    }
    if !match_sections(protected, selector).is_empty() {
        return Err(managed_err(format!(
            "selector `{selector}` targets managed boot prefix"
        )));
    }
    let (sections, sel) = (atx_sections(body), selector.to_owned());
    let target = match match_sections(&sections, selector).as_slice() {
        [] => return Err(ComposeError::SectionNotFound { selector: sel }),
        [one] => *one,
        many => {
            return Err(ComposeError::SectionAmbiguous {
                selector: sel,
                count: many.len(),
            });
        }
    };
    let overlaps = |m: &Range<usize>| m.start < target.span.end && target.span.start < m.end;
    if find_managed_spans(body)?.iter().any(overlaps) {
        return Err(managed_err(format!(
            "section `{selector}` overlaps a managed boot block"
        )));
    }
    let (old, sep) = (&body[target.span.clone()], ending.as_str());
    let extra = ["", sep][usize::from(old.ends_with("\n\n") || old.ends_with("\r\n\r\n"))];
    let formatted = if replacement.is_empty() {
        String::new()
    } else if target.span.end < body.len() {
        format!("{}{sep}{extra}", replacement.trim_end_matches(['\r', '\n']))
    } else if old.ends_with('\n') && !replacement.ends_with('\n') {
        format!("{replacement}{sep}")
    } else {
        replacement.to_owned()
    };
    let line_start = 1 + count_nl(prefix) + count_nl(&body[..target.span.start]);
    let line_end = line_start + count_nl(old).saturating_sub(usize::from(old.ends_with('\n')));
    let next = format!(
        "{}{formatted}{}",
        &body[..target.span.start],
        &body[target.span.end..]
    );
    let m = SectionMatch {
        heading: target.title.clone(),
        level: target.level,
        byte_start: prefix.len() + target.span.start,
        byte_end: prefix.len() + target.span.end,
        line_start,
        line_end,
    };
    Ok((next, m))
}
