//! The archive of the edition openspec/2.2: closed changes and tombstones (PROP-082 section 6).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-DISCOVERY");

use super::{
    change::{
        OpenChange, delta_specs,
        document::{delta_document, delta_text_rules},
        is_change_name,
    },
    diagnostic,
    rules::conflict_rules,
};
use crate::{
    Diagnostic, LoweredChange, LoweredDocument, Severity, SourceFile, Space,
    diagnostic::UNSUPPORTED_CONSTRUCT,
};
use std::collections::BTreeMap;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-DISCOVERY")]
pub fn archived_changes<'a>(
    files: &[&'a SourceFile],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<OpenChange<'a>> {
    let mut groups: BTreeMap<&str, Vec<&SourceFile>> = BTreeMap::new();
    for &file in files {
        let Some((name, rest)) = file
            .path
            .strip_prefix("changes/archive/")
            .and_then(|path| path.split_once('/'))
        else {
            continue;
        };
        if !name.starts_with('.') && !rest.is_empty() {
            groups.entry(name).or_default().push(file);
        }
    }
    let mut archives = Vec::new();
    for (name, mut files) in groups {
        let directory = format!("changes/archive/{name}");
        if !is_change_name(name) {
            diagnostics.push(diagnostic(Severity::Info, UNSUPPORTED_CONSTRUCT,format!("the change directory `{directory}` has a name that cannot be part of a document path, so it is not read"), &directory,None));
            continue;
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        archives.push(OpenChange {
            name: name.into(),
            directory,
            files,
        });
    }
    archives
}

/// Lower historical deltas without comparing their names or pins to today's baseline.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#ARCHIVE-DOCUMENTS")]
pub fn lower_archived_change(
    change: &OpenChange<'_>,
    files: &[&SourceFile],
    diagnostics: &mut Vec<Diagnostic>,
) -> (LoweredChange, Vec<LoweredDocument>) {
    let mut local = Vec::new();
    let mut documents = Vec::new();
    let mut operations = Vec::new();
    for spec in delta_specs(change, &mut local) {
        local.extend(conflict_rules(&spec.source, &spec.entries));
        let baseline = format!("specs/{}/spec.md", spec.capability);
        delta_text_rules(&spec, files.iter().any(|f| f.path == baseline), &mut local);
        documents.push(delta_document(
            &spec,
            &change.name,
            Space::Closed,
            &change.directory,
        ));
        operations.extend(spec.operations);
    }
    for mut note in local {
        note.severity = Severity::Info;
        diagnostics.push(note);
    }
    (
        LoweredChange {
            name: change.name.clone(),
            space: Space::Closed,
            directory: change.directory.clone(),
            operations,
            questions: Vec::new(),
            work_items: Vec::new(),
            roles: Vec::new(),
        },
        documents,
    )
}
