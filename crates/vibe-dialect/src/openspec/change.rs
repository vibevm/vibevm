//! Change directories of the edition openspec/2.2 (PROP-082 section 4).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-DISCOVERY");

pub mod delta;
pub mod document;
pub mod pins;
pub mod tasks;

/// Discover delta files in capability order (which can differ from full source path order).
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DISCOVERY")]
pub fn delta_specs(
    change: &OpenChange<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<delta::DeltaSpec> {
    let root = format!("{}/specs", change.directory);
    let mut files: Vec<_> = change
        .files
        .iter()
        .filter_map(|&f| super::baseline::capability_path(&f.path, &root).map(|p| (p, f)))
        .collect();
    files.sort_by_key(|(p, _)| *p);
    let mut specs = Vec::new();
    for (capability, file) in files {
        if !super::is_document_path(capability) {
            diagnostics.push(diagnostic(Severity::Error,UNSUPPORTED_CONSTRUCT,format!("the capability path `{capability}` cannot be a document path, so this file is not lowered"),&file.path,None));
        } else if let Some(lexed) = lex(&file.bytes) {
            specs.push(delta::read_delta_spec(
                capability,
                &file.path,
                lexed,
                diagnostics,
            ));
        } else {
            diagnostics.push(diagnostic(
                Severity::Error,
                UNSUPPORTED_CONSTRUCT,
                "this file is not valid UTF-8, so it is not read".into(),
                &file.path,
                None,
            ));
        }
    }
    specs
}

use super::{
    diagnostic,
    lex::{lex, line_number},
};
use crate::diagnostic::UNSUPPORTED_CONSTRUCT;
use crate::{Diagnostic, LoweredChange, RoleFile, Severity, SourceFile, Space};
use std::collections::BTreeMap;
use vibe_core::manifest::change::ChangeDocumentRole;

pub const DEFAULT_SCHEMA: &str = "spec-driven";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenChange<'a> {
    pub name: String,
    pub directory: String,
    pub files: Vec<&'a SourceFile>,
}

pub fn is_change_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-NAME")]
pub fn open_changes<'a>(
    files: &[&'a SourceFile],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<OpenChange<'a>> {
    let mut groups: BTreeMap<&str, Vec<(&str, &SourceFile)>> = BTreeMap::new();
    for &file in files {
        let Some((name, rest)) = file
            .path
            .strip_prefix("changes/")
            .and_then(|p| p.split_once('/'))
        else {
            continue;
        };
        if rest.is_empty() || name == "archive" || name.starts_with('.') {
            continue;
        }
        groups.entry(name).or_default().push((rest, file));
    }
    let mut changes = Vec::new();
    for (name, mut group) in groups {
        let directory = format!("changes/{name}");
        let error = if !is_change_name(name) {
            Some(format!(
                "the change directory `{directory}` has a name that cannot be part of a document path, so it is not read"
            ))
        } else if !group
            .iter()
            .any(|(p, _)| !p.contains('/') || p.starts_with("specs/"))
            && group.iter().any(|(p, _)| {
                matches!(
                    p.rsplit('/').next(),
                    Some("proposal.md" | "design.md" | "tasks.md" | ".openspec.yaml")
                )
            })
        {
            Some(format!(
                "`{directory}` holds nested changes, which this edition does not read"
            ))
        } else {
            None
        };
        if let Some(message) = error {
            diagnostics.push(diagnostic(
                Severity::Error,
                UNSUPPORTED_CONSTRUCT,
                message,
                &directory,
                None,
            ));
            continue;
        }
        group.sort_by_key(|(rest, _)| *rest);
        changes.push(OpenChange {
            name: name.into(),
            directory,
            files: group.into_iter().map(|(_, file)| file).collect(),
        });
    }
    changes
}

pub fn schema_line(lines: &[String]) -> Option<(String, u32)> {
    lines.iter().enumerate().find_map(|(i, line)| {
        let value = line.strip_prefix("schema:")?.trim_matches(' ');
        let unquoted = ['\'', '"']
            .into_iter()
            .find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote))
            .unwrap_or(value);
        Some((unquoted.into(), line_number(i)))
    })
}

pub fn flag_line(lines: &[String], key: &str) -> Option<u32> {
    let flag = format!("{key}: true");
    lines
        .iter()
        .position(|line| line.trim_end_matches(' ') == flag)
        .map(line_number)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#UNSUPPORTED-STORES")]
pub fn read_config(
    files: &[&SourceFile],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(String, u32)> {
    let config = files.iter().find(|f| f.path == "config.yaml")?;
    let lexed = lex(&config.bytes)?;
    for (i, line) in lexed.lines.iter().enumerate() {
        if line.starts_with("store:") || line.starts_with("references:") {
            let n = line_number(i);
            diagnostics.push(diagnostic(Severity::Warning,UNSUPPORTED_CONSTRUCT,"`config.yaml` points to another OpenSpec store or to references; vibe reads only the declared directory".into(),&config.path,Some((n,n))));
        }
    }
    schema_line(&lexed.lines)
}

impl<'a> OpenChange<'a> {
    fn direct_file(&self, name: &str) -> Option<&'a SourceFile> {
        let path = format!("{}/{name}", self.directory);
        self.files.iter().copied().find(|f| f.path == path)
    }
}

fn check_metadata(
    change: &OpenChange<'_>,
    config_schema: Option<&(String, u32)>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut schema = None;
    if let Some(file) = change.direct_file(".openspec.yaml") {
        if let Some(lexed) = lex(&file.bytes) {
            schema = schema_line(&lexed.lines).map(|value| (value, file.path.as_str()));
            if let Some(n) = lexed
                .lines
                .iter()
                .zip(&lexed.masked)
                .position(|(line, masked)| {
                    !masked && line.trim_end_matches(' ') == "skip_specs: true"
                })
                .map(line_number)
            {
                let root = format!("{}/specs", change.directory);
                if change
                    .files
                    .iter()
                    .any(|f| super::baseline::capability_path(&f.path, &root).is_some())
                {
                    diagnostics.push(diagnostic(Severity::Error,UNSUPPORTED_CONSTRUCT,format!("change `{}` sets skip_specs but has delta specs; remove one of the two",change.name),&file.path,Some((n,n))));
                }
            }
            if let Some(n) = flag_line(&lexed.lines, "retire_capabilities") {
                diagnostics.push(diagnostic(Severity::Warning,UNSUPPORTED_CONSTRUCT,format!("change `{}` sets retire_capabilities; vibe never deletes a capability spec",change.name),&file.path,Some((n,n))));
            }
        } else {
            diagnostics.push(diagnostic(
                Severity::Error,
                UNSUPPORTED_CONSTRUCT,
                "this file is not valid UTF-8, so it is not read".into(),
                &file.path,
                None,
            ));
        }
    }
    // No declaration in either file selects DEFAULT_SCHEMA, which needs no diagnostic.
    let selected = schema
        .as_ref()
        .map(|(value, file)| (value, *file))
        .or_else(|| config_schema.map(|value| (value, "config.yaml")));
    if let Some(((name, n), file)) = selected
        && name != DEFAULT_SCHEMA
    {
        diagnostics.push(diagnostic(Severity::Warning,UNSUPPORTED_CONSTRUCT,format!("change `{}` uses the OpenSpec schema `{name}`; vibe reads its delta specs but knows no process for it",change.name),file,Some((*n,*n))));
    }
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-DOCUMENT-ROLES"
)]
pub fn lower_open_change(
    change: &OpenChange<'_>,
    files: &[&SourceFile],
    keys: &BTreeMap<String, Vec<String>>,
    config_schema: Option<&(String, u32)>,
    diagnostics: &mut Vec<Diagnostic>,
) -> (LoweredChange, Vec<crate::LoweredDocument>) {
    let roles = [
        ("proposal.md", ChangeDocumentRole::Intent),
        ("design.md", ChangeDocumentRole::Refinement),
        ("tasks.md", ChangeDocumentRole::Work),
    ]
    .into_iter()
    .filter_map(|(name, role)| {
        change.direct_file(name).map(|f| RoleFile {
            path: f.path.clone(),
            role,
        })
    })
    .collect();
    check_metadata(change, config_schema, diagnostics);
    let work_items = change
        .direct_file("tasks.md")
        .map(|f| tasks::work_items(&f.path, &f.bytes, diagnostics))
        .unwrap_or_default();
    let mut documents = Vec::new();
    let mut operations = Vec::new();
    for mut spec in delta_specs(change, diagnostics) {
        diagnostics.extend(super::rules::near_miss_rules(
            &spec.source,
            &spec.entries,
            keys.get(&spec.capability).map(Vec::as_slice).unwrap_or(&[]),
        ));
        diagnostics.extend(super::rules::conflict_rules(&spec.source, &spec.entries));
        let baseline = format!("specs/{}/spec.md", spec.capability);
        document::delta_text_rules(&spec, files.iter().any(|f| f.path == baseline), diagnostics);
        if spec.operations.is_empty() {
            diagnostics.push(diagnostic(Severity::Error, UNSUPPORTED_CONSTRUCT, "this delta spec holds no ADDED, MODIFIED, REMOVED or RENAMED entry, so nothing of it would be applied".into(), &spec.source, None));
        }
        documents.push(document::delta_document(
            &mut spec,
            &change.name,
            Space::Change,
            &change.directory,
            diagnostics,
        ));
        operations.extend(spec.operations);
    }
    pins::apply_pins(change, &mut operations, diagnostics);
    if operations.is_empty()
        && let Some(file) = change.direct_file("proposal.md")
        && let Some(lexed) = lex(&file.bytes)
        && let Some(i) = lexed
            .lines
            .iter()
            .zip(&lexed.masked)
            .position(|(line, masked)| !masked && legacy_bullet(line))
    {
        let n = line_number(i);
        diagnostics.push(diagnostic(Severity::Error,UNSUPPORTED_CONSTRUCT,"proposal.md lists changes as bullets; vibe does not derive operations from them; write delta specs below specs/".into(),&file.path,Some((n,n))));
    }
    document::misplaced_deltas(
        &change.files,
        &format!("{}/specs", change.directory),
        diagnostics,
    );
    (
        LoweredChange {
            name: change.name.clone(),
            space: Space::Change,
            directory: change.directory.clone(),
            operations,
            questions: Vec::new(),
            work_items,
            roles,
        },
        documents,
    )
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#UNSUPPORTED-LEGACY-DELTAS"
)]
fn legacy_bullet(line: &str) -> bool {
    let Some(text) = line
        .trim_start()
        .strip_prefix("-")
        .and_then(|s| s.trim_start().strip_prefix("**"))
    else {
        return false;
    };
    let Some(i) = text.find(['*', ':']) else {
        return false;
    };
    let tail = &text[i..];
    i != 0
        && tail
            .strip_prefix(":**")
            .or_else(|| tail.strip_prefix("**:"))
            .is_some_and(|s| !s.is_empty())
}
