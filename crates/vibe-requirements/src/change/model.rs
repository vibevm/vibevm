#![deny(unsafe_code)]
//! One change model over the native storage form (PROP-080); reading writes nothing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL");

mod held;
pub use held::{HeldChange, HeldChangeRead};
mod dialect;
#[cfg(test)]
pub(super) use dialect::NATIVE_ENUMERATIONS;
pub(super) use dialect::capture_dialect_changes;
pub use dialect::{Named, resolve};
mod documents;
pub use dialect::{
    DialectChange, DialectChanges, DialectSourceRead, dialect_operation_states,
    read_dialect_changes,
};
pub(crate) use documents::creation_path;
pub use documents::{CurrentDocument, DocumentForm, DocumentSet, read_documents};
pub(crate) use documents::{
    find_section, is_tombstone, read_operation_documents, split_address, taken_ids,
};

use std::path::PathBuf;

impl DocumentSet {
    /// A retained document by its logical path, without the format extension.
    pub fn get(&self, document: &str) -> Option<&CurrentDocument> {
        self.documents.get(document)
    }

    /// The addressed section, including a tombstone if one exists.
    pub fn section(&self, address: &str) -> Option<&Section> {
        let (document, id) = split_address(address)?;
        find_section(&self.get(&document)?.doc.sections, &id?)
    }

    /// The addressed section only if it is live.
    pub fn live_unit(&self, address: &str) -> Option<&Section> {
        self.section(address).filter(|s| !is_tombstone(s))
    }

    /// Whether a title, section or fact already occupies the addressed ID.
    pub fn is_taken(&self, address: &str) -> bool {
        let Some((document, Some(id))) = split_address(address) else {
            return false;
        };
        self.get(&document)
            .is_some_and(|d| taken_ids(&d.doc).contains(&id))
    }
}

use super::{Operation, OperationClass, SavedChangeError, read_saved_change};
use vibe_core::manifest::change::{
    ChangeDelta, ChangeManifest, DELTA_FILE, DeltaError, DeltaErrorKind, DeltaPayload,
};
use vibe_dialect::Diagnostic;
use vibe_safefs::Project;
use vibe_specdoc::doc::Section;
use vibe_workspace::SelectedWorkspace;

/// The unit brought by an operation and the exact bytes used for its identity.
#[derive(Debug, Clone, PartialEq)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD")]
pub struct PayloadUnit {
    pub operation: String,
    pub path: String,
    pub bytes: Vec<u8>,
    pub section: Section,
}

/// A native change with its operations in authored order and its retained payloads.
#[derive(Debug, Clone)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL")]
pub struct ChangeModel {
    pub id: String,
    pub operations: Vec<Operation>,
    pub payload: Vec<PayloadUnit>,
    pub diagnostics: Vec<Diagnostic>,
    pub manifest: ChangeManifest,
    pub directory: PathBuf,
    pub delta_text: Option<String>,
    pub delta_identity: String,
    pub normative_items: std::collections::BTreeSet<String>,
}

impl ChangeModel {
    /// Return the retained payload for an operation that supplied one.
    pub fn payload_of(&self, operation: &str) -> Option<&PayloadUnit> {
        self.payload.iter().find(|p| p.operation == operation)
    }
}

/// A saved-change, delta, or file-read refusal.
#[derive(Debug, thiserror::Error)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS")]
pub enum ModelError {
    #[error(transparent)]
    Saved(#[from] SavedChangeError),
    #[error(transparent)]
    Delta(#[from] DeltaError),
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS: {0} is unreadable ; fix: make it a readable file below the selected node"
    )]
    Unavailable(String),
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS: document {path} cannot be read: {reason} ; fix: keep exactly one readable form of the document"
    )]
    Document { path: String, reason: &'static str },
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES: unsupported-edition: the source row for `{directory}` names the dialect edition `{dialect}/{edition}`, which this vibe does not read; `vibe dialect list` shows the editions it reads ; fix: declare a dialect edition that `vibe dialect list` shows"
    )]
    UnsupportedEdition {
        directory: String,
        dialect: String,
        edition: String,
    },
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL: no change `{id}` in this project ; fix: name a change that `vibe change list` shows"
    )]
    NoChange { id: String },
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL: change `{id}` is ambiguous: {candidates}; write `native:{id}` or `<mount>:{id}` ; fix: qualify the change id with `native:` or with the mount of its dialect source"
    )]
    AmbiguousChange { id: String, candidates: String },
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE: the files of dialect source `{directory}` changed while they were observed ; fix: run the command again once the files no longer change"
    )]
    SourceChanged { directory: String },
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS: concurrent-manifest-edit: delta.toml changed during the operation; fix: retry the operation"
    )]
    ConcurrentManifestEdit,
}

/// Read the optional delta and its payload files without reading the targeted documents.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD")]
pub fn read_change_model(
    selected: &SelectedWorkspace,
    id: &str,
) -> Result<ChangeModel, ModelError> {
    let saved = read_saved_change(
        &selected.selected_root,
        selected.selected.as_str(),
        None,
        id,
    )?;
    read_declared_model(selected, saved.manifest, &saved.input_observations)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD")]
pub(super) fn read_declared_model(
    selected: &SelectedWorkspace,
    manifest: ChangeManifest,
    inputs: &[(PathBuf, Vec<u8>)],
) -> Result<ChangeModel, ModelError> {
    let project = Project::open(&selected.selected_root)
        .map_err(|_| ModelError::Unavailable("selected node".into()))?;
    let directory = manifest.directory().to_path_buf();
    let delta_path = vibe_core::machine_json_path(&directory.join(DELTA_FILE));
    let bytes = project
        .read_source_bytes(&delta_path)
        .map_err(|_| ModelError::Unavailable(delta_path))?;
    parse_model(manifest, inputs, bytes, |path| {
        project
            .read_source_bytes(&vibe_core::machine_json_path(&directory.join(path)))
            .ok()
            .flatten()
    })
}

fn parse_model(
    manifest: ChangeManifest,
    inputs: &[(PathBuf, Vec<u8>)],
    bytes: Option<Vec<u8>>,
    read_payload: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<ChangeModel, ModelError> {
    let directory = manifest.directory().to_path_buf();
    let (delta, delta_text) = match bytes {
        Some(bytes) => {
            let text = String::from_utf8(bytes).map_err(|_| DeltaError {
                kind: DeltaErrorKind::Syntax,
                operation: "document".into(),
                key: "document".into(),
                reason: "delta.toml is not UTF-8",
            })?;
            (ChangeDelta::parse_str(&text, &manifest)?, Some(text))
        }
        None => (ChangeDelta::default(), None),
    };
    let mut payload = Vec::new();
    for op in delta.operations() {
        if let Some(path) = &op.payload {
            payload.push(parse_payload(op, path, read_payload(path))?);
        }
    }
    let observations: Vec<_> = payload
        .iter()
        .map(|p| DeltaPayload {
            path: &p.path,
            bytes: &p.bytes,
        })
        .collect();
    let delta_identity = delta
        .identity(&manifest, &observations)?
        .digest()
        .to_owned();
    Ok(ChangeModel {
        id: manifest.id().as_str().into(),
        normative_items: super::landing::declarations(&manifest, inputs),
        operations: delta.operations().to_vec(),
        payload,
        diagnostics: Vec::new(),
        manifest,
        directory,
        delta_text,
        delta_identity,
    })
}

fn parse_payload(
    op: &Operation,
    path: &str,
    bytes: Option<Vec<u8>>,
) -> Result<PayloadUnit, DeltaError> {
    let bytes = bytes.ok_or_else(|| DeltaError {
        kind: DeltaErrorKind::Payload,
        operation: op.id.clone(),
        key: "payload".into(),
        reason: "payload file is missing or unreadable",
    })?;
    let section = validate_payload(op, &bytes)?;
    Ok(PayloadUnit {
        operation: op.id.clone(),
        path: path.into(),
        bytes,
        section,
    })
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD")]
pub(super) fn validate_payload(op: &Operation, bytes: &[u8]) -> Result<Section, DeltaError> {
    let refuse = |reason| DeltaError {
        kind: DeltaErrorKind::Payload,
        operation: op.id.clone(),
        key: "payload".into(),
        reason,
    };
    let text = std::str::from_utf8(bytes).map_err(|_| refuse("payload file is not UTF-8"))?;
    let mut doc = vibe_specdoc::from_xml(text)
        .map_err(|_| refuse("payload file is not a native XML spec document"))?;
    if op.class == OperationClass::AddDoc {
        let title = doc
            .title
            .filter(|t| {
                t.id.is_none() && !t.text.trim().is_empty() && !t.text.contains(char::is_control)
            })
            .ok_or_else(|| refuse("document payload requires a plain title"))?;
        if !doc.sections.is_empty() || !doc.preamble.is_empty() || doc.status.is_some() {
            return Err(refuse(
                "document creation payload must contain only the title",
            ));
        }
        return Ok(Section {
            title: title.text,
            ..Default::default()
        });
    }
    let shape = || {
        refuse("payload file must hold exactly one top-level section and nothing else but a title")
    };
    if doc.sections.len() != 1 || !doc.preamble.is_empty() || doc.status.is_some() {
        return Err(shape());
    }
    let section = doc.sections.pop().ok_or_else(shape)?;
    if !op
        .target
        .split_once('#')
        .is_some_and(|(_, id)| section.id.as_deref() == Some(id))
    {
        return Err(refuse("payload section id differs from the target id"));
    }
    if op.class == OperationClass::Retext && !section.sections.is_empty() {
        return Err(refuse("a retext payload has no child section"));
    }
    Ok(section)
}
