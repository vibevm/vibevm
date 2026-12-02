//! Delta specs of the edition openspec/2.2 and their operations (PROP-082 section 5).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-SECTIONS");

use crate::openspec::{
    baseline::{
        DELTA_TITLES,
        requirement::{last_text_line, read_requirement},
        section_title,
    },
    diagnostic,
    lex::{Lexed, is_blank, line_number},
    rules::requirement_rules,
};
use crate::{
    Diagnostic, LoweredOperation, Severity,
    diagnostic::{DUPLICATE_KEY, INVALID_KEY},
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, ops::Range};
use vibe_core::manifest::change::OperationClass;
use vibe_specdoc::names::encode_title;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeltaKind {
    Added,
    Modified,
    Removed,
    Renamed,
    Purpose,
    Other,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaSection {
    pub kind: DeltaKind,
    pub title: String,
    pub heading: usize,
    pub end: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaLayout {
    pub frontmatter: Option<Range<usize>>,
    pub title_line: Option<usize>,
    pub title: String,
    pub first_boundary: usize,
    pub sections: Vec<DeltaSection>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Added,
    Modified,
    Removed,
    RenamedFrom,
    RenamedTo,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaEntry {
    pub kind: EntryKind,
    pub key: String,
    pub start_line: u32,
    pub end_line: u32,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaSpec {
    pub capability: String,
    pub source: String,
    pub lexed: Lexed,
    pub layout: DeltaLayout,
    pub operations: Vec<LoweredOperation>,
    pub entries: Vec<DeltaEntry>,
}

fn is_key_line(line: &str) -> bool {
    let tail = match line.chars().next() {
        Some(quote @ ('\'' | '"')) => {
            let Some((key, tail)) = line[1..].split_once(quote) else {
                return false;
            };
            if key.is_empty() {
                return false;
            }
            tail
        }
        _ => {
            let tail = line.trim_start_matches(|c: char| {
                c.is_alphabetic() || c.is_numeric() || matches!(c, '_' | '.' | '-')
            });
            if tail.len() == line.len() {
                return false;
            }
            tail
        }
    };
    tail.trim_start()
        .strip_prefix(':')
        .is_some_and(|s| s.is_empty() || s.starts_with(char::is_whitespace))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-FRONTMATTER")]
pub fn frontmatter(lexed: &Lexed) -> Option<Range<usize>> {
    let (first, rest) = lexed.lines.split_first()?;
    if first != "---" {
        return None;
    }
    let close = rest.iter().position(|s| s == "---")?;
    let key = rest[..close].iter().find(|line| !is_blank(line))?;
    is_key_line(key).then_some(0..close + 2)
}

pub fn delta_layout(lexed: &Lexed, capability: &str) -> DeltaLayout {
    let frontmatter = frontmatter(lexed);
    let start = frontmatter.as_ref().map_or(0, |r| r.end);
    let mut boundaries = (start..lexed.len())
        .filter(|&i| lexed.is_boundary(i))
        .peekable();
    let first_boundary = boundaries.peek().copied().unwrap_or(lexed.len());
    let heading = (start..first_boundary).find_map(|i| {
        lexed
            .heading(i)
            .filter(|h| h.level == 1)
            .map(|h| (i, h.title))
    });
    let title_line = heading.as_ref().map(|(i, _)| *i);
    let title = heading
        .map(|(_, title)| title)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            capability
                .rsplit('/')
                .next()
                .unwrap_or(capability)
                .to_owned()
        });
    let mut sections = Vec::new();
    let mut saw_purpose = false;
    while let Some(heading) = boundaries.next() {
        let title = section_title(&lexed.lines[heading]);
        let kind = if !saw_purpose && title.eq_ignore_ascii_case("Purpose") {
            saw_purpose = true;
            DeltaKind::Purpose
        } else {
            DELTA_TITLES
                .iter()
                .zip([
                    DeltaKind::Added,
                    DeltaKind::Modified,
                    DeltaKind::Removed,
                    DeltaKind::Renamed,
                ])
                .find_map(|(name, kind)| title.eq_ignore_ascii_case(name).then_some(kind))
                .unwrap_or(DeltaKind::Other)
        };
        sections.push(DeltaSection {
            kind,
            title,
            heading,
            end: boundaries.peek().copied().unwrap_or(lexed.len()),
        });
    }
    DeltaLayout {
        frontmatter,
        title_line,
        title,
        first_boundary,
        sections,
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-OPERATION-IDS")]
pub fn operation_id(class: OperationClass, capability: &str, key: &str) -> String {
    let hash = Sha256::new()
        .chain_update(capability.as_bytes())
        .chain_update([0])
        .chain_update(key.as_bytes())
        .finalize();
    let hex = format!("{hash:x}");
    format!("op-{}-{}", class.as_str(), &hex[..12])
}

fn target_id(
    key: &str,
    title: &str,
    seen: &mut BTreeSet<String>,
) -> Result<String, (&'static str, String)> {
    if matches!(key, "Purpose" | "Requirements") {
        return Err((
            INVALID_KEY,
            format!(
                "requirement name `{key}` is the id of a section of a capability spec, so this entry gives no operation"
            ),
        ));
    }
    let id = encode_title(key).map_err(|_| (INVALID_KEY,format!("requirement name `{key}` gives no id under the title policy, so this entry gives no operation")))?;
    if !seen.insert(key.into()) {
        return Err((
            DUPLICATE_KEY,
            format!("requirement `{key}` is named twice in `{title}`"),
        ));
    }
    Ok(id)
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REQUIREMENT-BLOCK"
)]
pub fn read_delta_spec(
    capability: &str,
    source: &str,
    lexed: Lexed,
    diagnostics: &mut Vec<Diagnostic>,
) -> DeltaSpec {
    let layout = delta_layout(&lexed, capability);
    let mut operations = Vec::new();
    let mut entries = Vec::new();
    let mut added = BTreeSet::new();
    let mut modified = BTreeSet::new();
    for section in &layout.sections {
        let (class, kind, seen) = match section.kind {
            DeltaKind::Added => (OperationClass::Add, EntryKind::Added, &mut added),
            DeltaKind::Modified => (OperationClass::Replace, EntryKind::Modified, &mut modified),
            _ => continue,
        };
        let mut headers = (section.heading + 1..section.end)
            .filter_map(|i| lexed.requirement_header(i).map(|k| (i, k)))
            .peekable();
        while let Some((i, key)) = headers.next() {
            let block = i..headers.peek().map_or(section.end, |(j, _)| *j);
            let target = match target_id(&key, &section.title, seen) {
                Ok(id) => id,
                Err((code, message)) => {
                    let last = last_text_line(&lexed, block).unwrap_or(i);
                    diagnostics.push(diagnostic(
                        Severity::Error,
                        code,
                        message,
                        source,
                        Some((line_number(i), line_number(last))),
                    ));
                    continue;
                }
            };
            let (unit, notes) = read_requirement(&lexed, source, block, &key, &target);
            diagnostics.extend(notes);
            diagnostics.extend(requirement_rules(source, &unit.facts));
            let start_line = unit.facts.start_line;
            let end_line = unit.facts.end_line;
            operations.push(LoweredOperation {
                id: operation_id(class, capability, &key),
                class,
                document: capability.into(),
                target,
                parent: (class == OperationClass::Add).then(|| "Requirements".into()),
                base: None,
                to_key: None,
                reason: None,
                heir: None,
                payload: Some(unit.section),
                source: source.into(),
                start_line,
                end_line,
            });
            entries.push(DeltaEntry {
                kind,
                key,
                start_line,
                end_line,
            });
        }
    }
    DeltaSpec {
        capability: capability.into(),
        source: source.into(),
        lexed,
        layout,
        operations,
        entries,
    }
}
