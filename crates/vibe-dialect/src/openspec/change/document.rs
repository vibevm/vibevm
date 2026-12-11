//! The documents and the unapplied text of delta specs (PROP-082 DELTA-DOCUMENT, UNAPPLIED-CONTENT).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DOCUMENT");

use super::delta::{DeltaKind, DeltaSpec, removed_bullet_key, renamed_line};
use crate::openspec::{
    baseline::{capability_path, requirement::last_text_line},
    diagnostic,
    lex::{has_text, is_boundary_line, lex, line_number, starts_with_ignore_ascii_case},
};
use crate::{
    Diagnostic, LoweredDocument, Severity, SourceFile, Space, diagnostic::UNSUPPORTED_CONSTRUCT,
};
use std::collections::BTreeSet;
use vibe_core::manifest::change::OperationClass;
use vibe_specdoc::doc::{Section, SpecDoc, Title};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DOCUMENT")]
pub fn delta_document(
    spec: &mut DeltaSpec,
    change: &str,
    space: Space,
    prefix: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> LoweredDocument {
    let mut doc = SpecDoc {
        title: Some(Title {
            text: spec.layout.title.clone(),
            id: None,
        }),
        ..Default::default()
    };
    let mut units = Vec::new();
    let mut fact_origins = Vec::new();
    let mut placed_ops = Vec::new();
    let mut placed = BTreeSet::new();
    for (class, title) in [
        (OperationClass::Add, "ADDED Requirements"),
        (OperationClass::Replace, "MODIFIED Requirements"),
    ] {
        let mut section = Section {
            title: title.into(),
            ..Default::default()
        };
        for (i, op) in spec
            .operations
            .iter()
            .enumerate()
            .filter(|(_, op)| op.class == class)
        {
            let Some(payload) = &op.payload else {
                continue;
            };
            if let Some(id) = &payload.id
                && !placed.insert(id)
            {
                continue;
            }
            section.sections.push(payload.clone());
            placed_ops.push(i);
            if let Some(group) = spec.origins.get(&op.id) {
                units.extend(group.units.iter().cloned());
                fact_origins.extend(group.facts.iter().cloned());
            }
        }
        if !section.sections.is_empty() {
            doc.sections.push(section);
        }
    }
    crate::openspec::enrichment::validate_namespace(
        &mut doc,
        &spec.source,
        spec.layout.title_line,
        &mut units,
        &mut fact_origins,
        diagnostics,
    );
    // Operations and the document expose the same (possibly demoted) payload.
    for (i, section) in placed_ops
        .into_iter()
        .zip(doc.sections.iter().flat_map(|group| &group.sections))
    {
        spec.operations[i].payload = Some(section.clone());
    }
    LoweredDocument {
        fact_origins,
        path: format!("{prefix}/{}", spec.capability),
        space,
        change: Some(change.into()),
        source: spec.source.clone(),
        doc,
        units,
    }
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-PURPOSE-FOR-NEW-CAPABILITY"
)]
pub fn new_capability_purpose(spec: &DeltaSpec) -> Option<String> {
    let section = spec
        .layout
        .sections
        .iter()
        .find(|s| s.kind == DeltaKind::Purpose)?;
    let body = section.heading + 1..section.end;
    if body
        .clone()
        .any(|i| spec.lexed.heading(i).is_some() || spec.lexed.requirement_header(i).is_some())
    {
        return None;
    }
    let text = spec.lexed.lines[body].join("\n");
    let text = text.trim();
    (!text.is_empty() && !text.contains("<!--")).then(|| text.into())
}

pub fn is_loose_delta_heading(line: &str) -> bool {
    if !is_boundary_line(line) {
        return false;
    }
    let Some((kind, rest)) = line[2..].trim_start().split_once(char::is_whitespace) else {
        return false;
    };
    let rest = rest.trim_start();
    if !["ADDED", "MODIFIED", "REMOVED", "RENAMED"]
        .iter()
        .any(|k| kind.eq_ignore_ascii_case(k))
        || !starts_with_ignore_ascii_case(rest, "Requirements")
    {
        return false;
    }
    let tail = &rest["Requirements".len()..];
    let hashes = tail.trim_start_matches([' ', '\t']);
    tail.trim().is_empty()
        || (hashes.len() < tail.len()
            && hashes.starts_with('#')
            && hashes.trim_start_matches('#').trim().is_empty())
}

fn requirements_suffix(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    lower
        .strip_suffix("requirements")
        .or_else(|| lower.strip_suffix("requirement"))
        .is_some_and(|s| {
            s.bytes()
                .last()
                .is_none_or(|b| !b.is_ascii_alphanumeric() && b != b'_')
        })
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#UNAPPLIED-CONTENT")]
pub fn delta_text_rules(
    spec: &DeltaSpec,
    capability_exists: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let lexed = &spec.lexed;
    let mut marked = vec![false; lexed.len()];
    let start = spec.layout.frontmatter.as_ref().map_or(0, |r| r.end);
    marked[start..spec.layout.first_boundary].fill(true);
    if let Some(i) = spec.layout.title_line {
        marked[i] = false;
    }
    for section in &spec.layout.sections {
        let range = section.heading..section.end;
        let body = section.heading + 1..section.end;
        let issue = match section.kind {
            DeltaKind::Other if requirements_suffix(&section.title) && body.clone().any(|i| lexed.requirement_header(i).is_some()) => Some((Severity::Error,format!("requirements under `## {}` are not applied; only the ADDED, MODIFIED, REMOVED and RENAMED Requirements sections are",section.title))),
            DeltaKind::Purpose if !capability_exists && new_capability_purpose(spec).is_none() => Some((Severity::Warning,"the Purpose of this delta spec cannot become the Purpose of the new capability spec, so a placeholder takes its place".into())),
            _ => None,
        };
        if let Some((severity, message)) = issue {
            let last = last_text_line(lexed, range).unwrap_or(section.heading);
            diagnostics.push(diagnostic(
                severity,
                UNSUPPORTED_CONSTRUCT,
                message,
                &spec.source,
                Some((line_number(section.heading), line_number(last))),
            ));
            continue;
        }
        match section.kind {
            DeltaKind::Purpose if !capability_exists => {}
            DeltaKind::Other | DeltaKind::Purpose => marked[range].fill(true),
            DeltaKind::Renamed => {
                for i in body {
                    marked[i] = lexed.masked[i] || renamed_line(&lexed.lines[i]).is_none();
                }
            }
            DeltaKind::Added | DeltaKind::Modified | DeltaKind::Removed => {
                let end = body
                    .clone()
                    .find(|&i| {
                        lexed.requirement_header(i).is_some()
                            || (section.kind == DeltaKind::Removed
                                && !lexed.masked[i]
                                && removed_bullet_key(&lexed.lines[i]).is_some())
                    })
                    .unwrap_or(section.end);
                marked[body.start..end].fill(true);
            }
        }
    }
    let boundary = spec.layout.first_boundary;
    for (range, message) in [
        (
            start..boundary,
            "this introduction is not applied to any requirement; move the rationale to proposal.md or design.md",
        ),
        (
            boundary..marked.len(),
            "this text of the delta spec belongs to no ADDED, MODIFIED, REMOVED or RENAMED entry, so it is not applied",
        ),
    ] {
        let mut span = None;
        for i in range.clone().chain([range.end]) {
            if i < range.end && marked[i] {
                if has_text(&lexed.lines[i]) {
                    let n = line_number(i);
                    span.get_or_insert((n, n)).1 = n;
                }
            } else if let Some(lines) = span.take() {
                diagnostics.push(diagnostic(
                    Severity::Warning,
                    UNSUPPORTED_CONSTRUCT,
                    message.into(),
                    &spec.source,
                    Some(lines),
                ));
            }
        }
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-MISPLACED-DELTA")]
pub fn misplaced_deltas(files: &[&SourceFile], specs_dir: &str, diagnostics: &mut Vec<Diagnostic>) {
    let prefix = format!("{specs_dir}/");
    for file in files {
        let Some(relative) = file.path.strip_prefix(&prefix) else {
            continue;
        };
        if !relative.ends_with(".md") || capability_path(&file.path, specs_dir).is_some() {
            continue;
        }
        if relative == "spec.md"
            || lex(&file.bytes).is_some_and(|l| {
                l.lines
                    .iter()
                    .zip(l.masked)
                    .any(|(line, masked)| !masked && is_loose_delta_heading(line))
            })
        {
            diagnostics.push(diagnostic(
                Severity::Error,
                UNSUPPORTED_CONSTRUCT,
                format!(
                    "`{}` is not read as a delta spec; move it to specs/<capability>/spec.md",
                    file.path
                ),
                &file.path,
                None,
            ));
        }
    }
}
