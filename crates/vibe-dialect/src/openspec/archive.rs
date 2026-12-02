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
use progress_core::model::{Stage, State};
use std::collections::{BTreeMap, BTreeSet};
use vibe_core::manifest::change::OperationClass;
use vibe_specdoc::{
    doc::{Section, SpecDoc, StatusEl},
    names::{decode_title, encode_title},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate {
    RenamedTo(String),
    Removed(Option<String>),
}

/// Replay archived renames before removals within each change, updating all earlier aliases.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#TOMBSTONES-FROM-ARCHIVE"
)]
pub fn fates(capability: &str, changes: &[LoweredChange]) -> BTreeMap<String, Fate> {
    let mut closed: Vec<_> = changes
        .iter()
        .filter(|c| c.space == Space::Closed)
        .collect();
    closed.sort_by(|a, b| a.name.cmp(&b.name));
    let mut result = BTreeMap::new();
    for change in closed {
        for class in [OperationClass::Rename, OperationClass::Remove] {
            for op in change
                .operations
                .iter()
                .filter(|op| op.document == capability && op.class == class)
            {
                let Ok(old) = decode_title(&op.target) else {
                    continue;
                };
                let fate = if class == OperationClass::Remove {
                    Fate::Removed(op.reason.clone())
                } else if let Some(new) = &op.to_key {
                    Fate::RenamedTo(new.clone())
                } else {
                    continue;
                };
                for prior in result.values_mut() {
                    if matches!(prior,Fate::RenamedTo(name) if name == &old) {
                        *prior = fate.clone();
                    }
                }
                result.insert(old, fate);
            }
        }
    }
    result
}

/// The only child of a tombstone: stage `spec`, state `void` (PROP-079 TOMBSTONE-FORM).
fn tombstone_status(comment: Option<String>, heir: Option<String>) -> StatusEl {
    StatusEl {
        stage: Stage::Spec,
        state: State::Void,
        action: None,
        actionstage: None,
        audience: Vec::new(),
        comment,
        r#ref: heir,
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#TOMBSTONE-SECTIONS")]
pub fn add_tombstones(doc: &mut SpecDoc, fates: &BTreeMap<String, Fate>) {
    if fates.is_empty() {
        return;
    }
    let mut ids = BTreeSet::new();
    let mut sections: Vec<_> = doc.sections.iter().collect();
    while let Some(section) = sections.pop() {
        if let Some(id) = &section.id {
            ids.insert(id.as_str());
        }
        sections.extend(&section.sections);
    }
    let mut tombstones = Vec::new();
    for (name, fate) in fates {
        let Ok(id) = encode_title(name) else {
            continue;
        };
        if ids.contains(id.as_str()) {
            continue;
        }
        let status = match fate {
            Fate::RenamedTo(new) => {
                tombstone_status(None, encode_title(new).ok().map(|id| format!("#{id}")))
            }
            Fate::Removed(reason) => {
                tombstone_status(reason.as_ref().map(|s| s.replace('"', "'")), None)
            }
        };
        tombstones.push(Section {
            id: Some(id),
            key: Some(name.clone()),
            title: name.clone(),
            status: Some(status),
            ..Default::default()
        });
    }
    tombstones.sort_by(|a, b| a.id.cmp(&b.id));
    if let Some(parent) = doc
        .sections
        .iter_mut()
        .find(|s| s.id.as_deref() == Some("Requirements"))
    {
        parent.sections.extend(tombstones);
    } else {
        doc.sections.extend(tombstones);
    }
}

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
