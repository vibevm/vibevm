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
    pub origins: std::collections::BTreeMap<String, PayloadOrigins>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadOrigins {
    pub units: Vec<crate::UnitOrigin>,
    pub facts: Vec<crate::DialectFactOrigin>,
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

pub fn captured_name(rest: &str) -> Option<String> {
    if rest.is_empty() {
        return None;
    }
    let name = rest.trim();
    let name = name
        .strip_suffix('`')
        .filter(|s| !s.is_empty())
        .unwrap_or(name);
    Some(crate::openspec::lex::heading_title(name))
}

fn named_requirement(text: &str) -> Option<String> {
    let text = text.trim_start();
    let tail = text
        .strip_prefix('`')
        .unwrap_or(text)
        .strip_prefix("###")?
        .trim_start()
        .strip_prefix("Requirement:")?;
    captured_name(tail)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REMOVED")]
pub fn removed_bullet_key(line: &str) -> Option<String> {
    named_requirement(line.trim_start().strip_prefix(['-', '*', '+'])?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameLine {
    From(String),
    To(String),
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-RENAMED")]
pub fn renamed_line(line: &str) -> Option<RenameLine> {
    let line = line.trim_start();
    let text = line
        .strip_prefix(['-', '*', '+'])
        .unwrap_or(line)
        .trim_start();
    if let Some(tail) = text.strip_prefix("FROM:") {
        named_requirement(tail).map(RenameLine::From)
    } else {
        named_requirement(text.strip_prefix("TO:")?).map(RenameLine::To)
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REMOVED")]
pub fn reason_of(line: &str) -> Option<String> {
    let reason = line
        .strip_prefix("**Reason**:")?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!reason.is_empty()).then_some(reason)
}

fn validated_id(key: &str) -> Result<String, (&'static str, String)> {
    if matches!(key, "Purpose" | "Requirements") {
        return Err((
            INVALID_KEY,
            format!(
                "requirement name `{key}` is the id of a section of a capability spec, so this entry gives no operation"
            ),
        ));
    }
    encode_title(key).map_err(|_| (INVALID_KEY,format!("requirement name `{key}` gives no id under the title policy, so this entry gives no operation")))
}

fn target_id(
    key: &str,
    title: &str,
    seen: &mut BTreeSet<String>,
) -> Result<String, (&'static str, String)> {
    let id = validated_id(key)?;
    if !seen.insert(key.into()) {
        return Err((
            DUPLICATE_KEY,
            format!("requirement `{key}` is named twice in `{title}`"),
        ));
    }
    Ok(id)
}

fn bare_operation(
    class: OperationClass,
    capability: &str,
    key: &str,
    target: String,
    source: &str,
    (start_line, end_line): (u32, u32),
) -> LoweredOperation {
    LoweredOperation {
        id: operation_id(class, capability, key),
        class,
        document: capability.into(),
        target,
        parent: None,
        base: None,
        to_key: None,
        reason: None,
        heir: None,
        payload: None,
        source: source.into(),
        start_line,
        end_line,
    }
}

#[derive(Default)]
struct RenameNames {
    from: BTreeSet<String>,
    to: BTreeSet<String>,
}

fn unpaired(source: &str, n: u32) -> Diagnostic {
    diagnostic(
        Severity::Error,
        crate::diagnostic::UNSUPPORTED_CONSTRUCT,
        "this RENAMED line has no partner; a `FROM:` line must be followed by a `TO:` line".into(),
        source,
        Some((n, n)),
    )
}

impl RenameNames {
    fn read_section(
        &mut self,
        spec: &mut DeltaSpec,
        section_index: usize,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let section = &spec.layout.sections[section_index];
        let mut pending = None;
        for i in section.heading + 1..section.end {
            if spec.lexed.masked.get(i) != Some(&false) {
                continue;
            }
            let end_line = line_number(i);
            let to = match renamed_line(&spec.lexed.lines[i]) {
                Some(RenameLine::From(key)) => {
                    if let Some((n, _)) = pending.replace((end_line, key)) {
                        diagnostics.push(unpaired(&spec.source, n));
                    }
                    continue;
                }
                Some(RenameLine::To(key)) => key,
                None => continue,
            };
            let Some((start_line, from)) = pending.take() else {
                diagnostics.push(unpaired(&spec.source, end_line));
                continue;
            };
            let span = (start_line, end_line);
            let target = match validated_id(&from).and_then(|id| validated_id(&to).map(|_| id)) {
                Ok(id) => id,
                Err((code, message)) => {
                    diagnostics.push(diagnostic(
                        Severity::Error,
                        code,
                        message,
                        &spec.source,
                        Some(span),
                    ));
                    continue;
                }
            };
            let mut duplicate = false;
            for (key, names, side) in [(&from, &self.from, "FROM"), (&to, &self.to, "TO")] {
                if names.contains(key) {
                    duplicate = true;
                    diagnostics.push(diagnostic(
                        Severity::Error,
                        DUPLICATE_KEY,
                        format!(
                            "requirement `{key}` is named twice in `{} {side}`",
                            section.title
                        ),
                        &spec.source,
                        Some(span),
                    ));
                }
            }
            if duplicate {
                continue;
            }
            let mut op = bare_operation(
                OperationClass::Rename,
                &spec.capability,
                &from,
                target,
                &spec.source,
                span,
            );
            op.to_key = Some(to.clone());
            spec.operations.push(op);
            self.from.insert(from.clone());
            self.to.insert(to.clone());
            for (kind, key) in [(EntryKind::RenamedFrom, from), (EntryKind::RenamedTo, to)] {
                spec.entries.push(DeltaEntry {
                    kind,
                    key,
                    start_line,
                    end_line,
                });
            }
        }
        if let Some((n, _)) = pending {
            diagnostics.push(unpaired(&spec.source, n));
        }
    }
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
    let mut spec = DeltaSpec {
        capability: capability.into(),
        source: source.into(),
        lexed,
        layout,
        operations: Vec::new(),
        entries: Vec::new(),
        origins: Default::default(),
    };
    let mut added = BTreeSet::new();
    let mut modified = BTreeSet::new();
    let mut removed = BTreeSet::new();
    let mut rename = RenameNames::default();
    for index in 0..spec.layout.sections.len() {
        let section = &spec.layout.sections[index];
        let (class, kind, seen) = match section.kind {
            DeltaKind::Added => (OperationClass::Add, EntryKind::Added, &mut added),
            DeltaKind::Modified => (OperationClass::Replace, EntryKind::Modified, &mut modified),
            DeltaKind::Removed => (OperationClass::Remove, EntryKind::Removed, &mut removed),
            DeltaKind::Renamed => {
                rename.read_section(&mut spec, index, diagnostics);
                continue;
            }
            _ => continue,
        };
        let lexed = &spec.lexed;
        let mut headers = (section.heading + 1..section.end)
            .filter_map(|i| {
                let key = lexed.requirement_header(i).or_else(|| {
                    if kind == EntryKind::Removed && lexed.masked.get(i) == Some(&false) {
                        removed_bullet_key(&lexed.lines[i])
                    } else {
                        None
                    }
                })?;
                Some((i, key))
            })
            .peekable();
        while let Some((i, key)) = headers.next() {
            let block = i..headers.peek().map_or(section.end, |(j, _)| *j);
            let start_line = line_number(i);
            let end_line = line_number(last_text_line(lexed, block.clone()).unwrap_or(i));
            let span = (start_line, end_line);
            let target = match target_id(&key, &section.title, seen) {
                Ok(id) => id,
                Err((code, message)) => {
                    diagnostics.push(diagnostic(
                        Severity::Error,
                        code,
                        message,
                        source,
                        Some(span),
                    ));
                    continue;
                }
            };
            let mut op = bare_operation(class, capability, &key, target, source, span);
            if kind == EntryKind::Removed {
                op.reason = (i + 1..block.end)
                    .filter(|&j| lexed.masked.get(j) == Some(&false))
                    .find_map(|j| reason_of(&lexed.lines[j]));
            } else {
                let (unit, notes) = read_requirement(lexed, source, block, &key, &op.target);
                diagnostics.extend(notes);
                diagnostics.extend(requirement_rules(source, &unit.facts));
                op.parent = (class == OperationClass::Add).then(|| "Requirements".into());
                spec.origins.insert(
                    op.id.clone(),
                    PayloadOrigins {
                        units: unit.origins,
                        facts: unit.fact_origins,
                    },
                );
                op.payload = Some(unit.section);
            }
            spec.operations.push(op);
            spec.entries.push(DeltaEntry {
                kind,
                key,
                start_line,
                end_line,
            });
        }
    }
    spec
}
