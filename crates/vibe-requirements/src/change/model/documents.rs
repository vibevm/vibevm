//! The current documents a change names, each read once before any check (PROP-080 step 1).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT");

use super::{ChangeModel, ModelError, Operation};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use vibe_safefs::{Pinned, Project};
use vibe_spec::source_policy::{
    PackagePolicyObservation, PackageSourceMode, SourcePolicyErrorKind, observe_package_policy,
};
use vibe_specdoc::doc::{Block, BlockNode, Section, SpecDoc, Unit};
use vibe_workspace::SelectedWorkspace;

/// The physical form of an observed document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentForm {
    Xml,
    Markdown,
}

/// A document retained with its exact source bytes and node-relative path.
#[derive(Debug, Clone, PartialEq)]
pub struct CurrentDocument {
    pub document: String,
    pub path: String,
    pub form: DocumentForm,
    pub bytes: Vec<u8>,
    pub doc: SpecDoc,
}

/// Current documents indexed by the document path of their addresses.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocumentSet {
    pub documents: BTreeMap<String, CurrentDocument>,
    /// Dialect mounts and their declared source directories in manifest order.
    pub mounts: Vec<(String, String)>,
}

pub(crate) fn split_address(address: &str) -> Option<(String, Option<String>)> {
    let (_, document, id) = address_parts(address)?;
    Some((document.to_owned(), id.map(str::to_owned)))
}

fn address_parts(address: &str) -> Option<(&str, &str, Option<&str>)> {
    let address = address.strip_prefix("spec://")?;
    let (path, id) = address
        .split_once('#')
        .map_or((address, None), |(p, id)| (p, Some(id)));
    let (end, _) = path.match_indices('/').nth(1)?;
    Some((&path[..end], &path[end + 1..], id))
}

pub(crate) fn is_tombstone(section: &Section) -> bool {
    section
        .status
        .as_ref()
        .is_some_and(|s| s.state == progress_core::model::State::Void)
}

fn find_with_parent<'a>(
    sections: &'a [Section],
    id: &str,
    parent: Option<&'a str>,
) -> Option<(&'a Section, Option<&'a str>)> {
    for section in sections {
        if section.id.as_deref() == Some(id) {
            return Some((section, parent));
        }
        if let Some(found) = find_with_parent(&section.sections, id, section.id.as_deref()) {
            return Some(found);
        }
    }
    None
}

pub(crate) fn find_section<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
    find_with_parent(sections, id, None).map(|(section, _)| section)
}

impl DocumentSet {
    /// Return the immediate parent ID of a section; root and unnamed parents have no ID.
    pub fn parent_of(&self, address: &str) -> Option<Option<String>> {
        let (document, id) = split_address(address)?;
        let (_, parent) = find_with_parent(&self.get(&document)?.doc.sections, &id?, None)?;
        Some(parent.map(str::to_owned))
    }
}

pub(crate) fn taken_ids(doc: &SpecDoc) -> BTreeSet<String> {
    fn facts(blocks: &[BlockNode], ids: &mut BTreeSet<String>) {
        let mut collect = |unit: &Unit| {
            if let Some(id) = unit.fact.as_ref().and_then(|f| f.id.as_ref()) {
                ids.insert(id.clone());
            }
        };
        for node in blocks {
            match &node.block {
                Block::Paragraph(unit)
                | Block::Quote(unit)
                | Block::Note { body: unit, .. }
                | Block::Figure { caption: unit, .. } => collect(unit),
                Block::List { items, .. } => items.iter().for_each(&mut collect),
                Block::Table { rows } => rows.iter().flatten().for_each(&mut collect),
                _ => {}
            }
        }
    }
    fn visit(sections: &[Section], ids: &mut BTreeSet<String>) {
        for section in sections {
            ids.extend(section.id.iter().cloned());
            facts(&section.blocks, ids);
            visit(&section.sections, ids);
        }
    }
    let mut ids = BTreeSet::new();
    if let Some(title) = &doc.title {
        ids.extend(title.id.iter().cloned());
    }
    facts(&doc.preamble, &mut ids);
    visit(&doc.sections, &mut ids);
    ids
}

struct NativeSource {
    path: String,
    form: DocumentForm,
    bytes: Vec<u8>,
}

fn refusal(path: &str, reason: &'static str) -> ModelError {
    ModelError::Document {
        path: path.into(),
        reason,
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPLACE")]
fn declared_source(
    policy: &PackagePolicyObservation,
    coordinate: &str,
    document: &str,
) -> Result<Option<NativeSource>, ModelError> {
    let capture = || policy.capture_cited_native(coordinate, document);
    let missing = |e: &vibe_spec::source_policy::SourcePolicyError| {
        e.kind == SourcePolicyErrorKind::MissingNativeAddress
    };
    let source = match capture() {
        Ok(source) => source,
        Err(e) if missing(&e) && capture().is_err_and(|e| missing(&e)) => return Ok(None),
        Err(_) => {
            return Err(refusal(
                document,
                "declared native source is ambiguous, changed or unavailable",
            ));
        }
    };
    let form = match source.media.as_str() {
        "application/xml" => DocumentForm::Xml,
        "text/markdown" => DocumentForm::Markdown,
        _ => return Err(refusal(&source.relative, "unsupported native media")),
    };
    policy.recheck_cited_native(&source).map_err(|_| {
        refusal(
            document,
            "declared native source changed during observation",
        )
    })?;
    Ok(Some(NativeSource {
        path: source.relative,
        form,
        bytes: source.observation.into_bytes(),
    }))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
fn legacy_source(project: &Project, document: &str) -> Result<Option<NativeSource>, ModelError> {
    let specs = vibe_core::machine_json_path(&vibe_core::layout::current_specs_root());
    let parent = document
        .rsplit_once('/')
        .map_or(specs.clone(), |(dir, _)| format!("{specs}/{dir}"));
    let components: Vec<_> = parent.split('/').collect();
    let changed = || {
        refusal(
            document,
            "native document membership changed during observation",
        )
    };
    let open = || {
        project
            .dir_if_present(&components)
            .map_err(|_| refusal(&parent, "unreadable document directory"))
    };
    let candidates = |dir: &Pinned| -> Result<Vec<(String, DocumentForm)>, ModelError> {
        let mut matches = Vec::new();
        for name in project
            .child_names(dir)
            .map_err(|_| refusal(&parent, "cannot enumerate document directory"))?
        {
            let form = if name.ends_with(".xml") {
                DocumentForm::Xml
            } else if name.ends_with(".md") {
                DocumentForm::Markdown
            } else {
                continue;
            };
            if vibe_spec::canonical_doc_path(&format!("{parent}/{name}")) == document {
                matches.push((name, form));
            }
        }
        Ok(matches)
    };
    let Some(dir) = open()? else {
        return if open()?.is_some() {
            Err(changed())
        } else {
            Ok(None)
        };
    };
    let matches = candidates(&dir)?;
    let source = match matches.as_slice() {
        [] => None,
        [(name, form)] => {
            let path = format!("{parent}/{name}");
            vibe_safefs::ensure_safe_component(name)
                .map_err(|_| refusal(&path, "invalid document filename"))?;
            let bytes = project
                .read_source_bytes_in(&dir, name)
                .map_err(|_| refusal(&path, "document is unreadable"))?
                .ok_or_else(changed)?;
            Some(NativeSource {
                path,
                form: *form,
                bytes,
            })
        }
        [(.., a), (.., b)] if a != b => {
            return Err(refusal(
                document,
                "one document has both an XML and a Markdown file",
            ));
        }
        _ => {
            return Err(refusal(
                document,
                "multiple native files share this document address",
            ));
        }
    };
    let current = open()?.ok_or_else(changed)?;
    if current.identity().map_err(|_| changed())? != dir.identity().map_err(|_| changed())?
        || candidates(&current)? != matches
    {
        return Err(changed());
    }
    Ok(source)
}

/// Observe each target or parent document in the selected node, without following links.
///
/// ```
/// use vibe_requirements::change::{ChangeModel, ModelError, read_documents};
/// use vibe_workspace::SelectedWorkspace;
///
/// fn source(selected: &SelectedWorkspace, model: &ChangeModel) -> Result<Option<String>, ModelError> {
///     let docs = read_documents(selected, model)?;
///     Ok(docs.get("common/PROP-021").map(|doc| doc.path.clone()))
/// }
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS")]
pub fn read_documents(
    selected: &SelectedWorkspace,
    model: &ChangeModel,
) -> Result<DocumentSet, ModelError> {
    let project = Project::open(&selected.selected_root)
        .map_err(|_| ModelError::Unavailable("selected node".into()))?;
    read_operation_documents(&project, &model.operations, true)
}

/// Read the distinct target documents, also admitting parent documents for a fold.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
pub(crate) fn read_operation_documents(
    project: &Project,
    ops: &[Operation],
    include_parents: bool,
) -> Result<DocumentSet, ModelError> {
    let root = project
        .root_dir()
        .map_err(|_| ModelError::Unavailable("selected node".into()))?;
    let policy = observe_package_policy(project.root_path())
        .map_err(|_| refusal("vibe.toml", "the selected node manifest cannot be read"))?;
    let check_root = || {
        policy
            .recheck_in(project, &root)
            .map_err(|_| refusal("vibe.toml", "selected node or manifest changed"))?;
        if project
            .root_path()
            .ancestors()
            .any(|p| p.ends_with(vibe_core::layout::VIBEDEPS_DIR))
            || policy
                .materialized_record_present()
                .map_err(|_| refusal("vibe.toml", "cannot verify original source"))?
        {
            return Err(refusal(
                "vibe.toml",
                "materialized sources are not editable",
            ));
        }
        Ok(())
    };
    check_root()?;
    let mode = policy.mode();
    if mode == PackageSourceMode::MissingManifest {
        return Err(refusal("vibe.toml", "missing selected node manifest"));
    }
    let mounts = policy
        .source_rows()
        .unwrap_or_default()
        .iter()
        .filter_map(|row| {
            Some((
                row.dialect()?.mount.clone(),
                row.selector().path().to_owned(),
            ))
        })
        .collect();
    let paths: BTreeSet<_> = ops
        .iter()
        .flat_map(|op| {
            std::iter::once(&op.target).chain(op.parent.iter().filter(|_| include_parents))
        })
        .filter_map(|addr| address_parts(addr).map(|(owner, doc, _)| (owner, doc)))
        .collect();
    let mut documents = BTreeMap::new();
    for (coordinate, document) in paths {
        let source = match mode {
            PackageSourceMode::Legacy => legacy_source(project, document)?,
            PackageSourceMode::Explicit => declared_source(&policy, coordinate, document)?,
            PackageSourceMode::ExplicitEmpty | PackageSourceMode::MissingManifest => {
                return Err(refusal(document, "no native sources declared"));
            }
        };
        if source.is_none()
            && ops.iter().any(|op| {
                op.class == crate::change::OperationClass::AddDoc
                    && address_parts(&op.target).is_some_and(|(_, d, _)| d == document)
            })
        {
            let path = creation_path(document)?;
            if mode == PackageSourceMode::Explicit
                && !matches!(vibe_core::manifest::select_source_rows(coordinate,policy.source_rows().unwrap_or_default(),&path), Ok(vibe_core::manifest::SelectedSource::Descriptor{descriptor,..}) if descriptor.interpretation()==vibe_core::manifest::SourceInterpretation::VibeSpec && descriptor.media()=="application/xml")
            {
                return Err(refusal(
                    &path,
                    "destination is not a declared native XML source",
                ));
            }
            if project
                .read_source_bytes(&path)
                .map_err(|_| refusal(&path, "unsafe document destination"))?
                .is_some()
            {
                return Err(refusal(&path, "document path occupied"));
            }
        }
        let Some(NativeSource { path, form, bytes }) = source else {
            continue;
        };
        let protected = vibe_safefs::path_identity_key(document);
        if protected.starts_with("changes/")
            || protected.starts_with("derived/")
            || protected
                .split('/')
                .any(|p| matches!(p, ".git" | "vibedeps"))
            || (vibe_core::layout::is_reserved_boot_source(Path::new(&path))
                && !vibe_core::layout::is_reserved_boot_authored_input(Path::new(&path)))
        {
            return Err(refusal(&path, "not an editable native source"));
        }
        let refuse = |reason| ModelError::Document {
            path: path.clone(),
            reason,
        };
        let text = std::str::from_utf8(&bytes).map_err(|_| refuse("document is not UTF-8"))?;
        let doc = match form {
            DocumentForm::Xml => vibe_specdoc::from_xml(text),
            DocumentForm::Markdown => vibe_specdoc::from_markdown(text),
        }
        .map_err(|_| refuse("document does not parse"))?;
        documents.insert(
            document.to_owned(),
            CurrentDocument {
                document: document.to_owned(),
                path,
                form,
                bytes,
                doc,
            },
        );
    }
    check_root()?;
    Ok(DocumentSet { documents, mounts })
}

pub(crate) fn creation_path(doc: &str) -> Result<String, ModelError> {
    let path = format!(
        "{}/{doc}.xml",
        vibe_core::machine_json_path(&vibe_core::layout::current_specs_root())
    );
    if doc.split('/').any(|p| {
        vibe_safefs::ensure_safe_component(p).is_err()
            || p.starts_with('.')
            || ["boot", "changes", "derived", "vibedeps"]
                .iter()
                .any(|r| p.eq_ignore_ascii_case(r))
    }) || vibe_spec::canonical_doc_path(&path) != doc
    {
        return Err(refusal(doc, "not a canonical editable document address"));
    }
    Ok(path)
}
