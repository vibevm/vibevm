//! The current documents a change names, each read once before any check (PROP-080 step 1).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT");

use super::{ChangeModel, ModelError};
use std::collections::{BTreeMap, BTreeSet};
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
    let address = address.strip_prefix("spec://")?;
    let (path, id) = address
        .split_once('#')
        .map_or((address, None), |(path, id)| (path, Some(id.to_owned())));
    let (_, rest) = path.split_once('/')?;
    let (_, document) = rest.split_once('/')?;
    Some((document.to_owned(), id))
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

fn read_mounts(project: &vibe_safefs::Project) -> Result<Vec<(String, String)>, ModelError> {
    let unreadable = || ModelError::Document {
        path: "vibe.toml".into(),
        reason: "the selected node manifest cannot be read",
    };
    let bytes = project
        .read_source_bytes("vibe.toml")
        .map_err(|_| unreadable())?
        .ok_or_else(unreadable)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| unreadable())?;
    let manifest = vibe_core::manifest::Manifest::parse_str(text).map_err(|_| unreadable())?;
    let rows = match &manifest.project {
        Some(project) => project.sources.as_deref(),
        None => manifest.package.as_ref().and_then(|p| p.sources.as_deref()),
    };
    Ok(rows
        .unwrap_or_default()
        .iter()
        .filter_map(|row| {
            Some((
                row.dialect()?.mount.clone(),
                row.selector().path().to_owned(),
            ))
        })
        .collect())
}

/// Observe each target or parent document in the selected node, without following links.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS")]
pub fn read_documents(
    selected: &SelectedWorkspace,
    model: &ChangeModel,
) -> Result<DocumentSet, ModelError> {
    let project = vibe_safefs::Project::open(&selected.selected_root)
        .map_err(|_| ModelError::Unavailable("selected node".into()))?;
    let mounts = read_mounts(&project)?;
    let paths: BTreeSet<_> = model
        .operations
        .iter()
        .flat_map(|op| std::iter::once(&op.target).chain(op.parent.iter()))
        .filter_map(|addr| split_address(addr).map(|(doc, _)| doc))
        .collect();
    let specs = vibe_core::layout::current_specs_root();
    let read = |path: &str| {
        project
            .read_source_bytes(path)
            .map_err(|_| ModelError::Document {
                path: path.into(),
                reason: "document is unreadable",
            })
    };
    let mut documents = BTreeMap::new();
    for document in paths {
        let xml = vibe_core::machine_json_path(&specs.join(format!("{document}.xml")));
        let md = vibe_core::machine_json_path(&specs.join(format!("{document}.md")));
        let (path, form, bytes) = match (read(&xml)?, read(&md)?) {
            (None, None) => continue,
            (Some(_), Some(_)) => {
                return Err(ModelError::Document {
                    path: xml,
                    reason: "one document has both an XML and a Markdown file",
                });
            }
            (Some(bytes), None) => (xml, DocumentForm::Xml, bytes),
            (None, Some(bytes)) => (md, DocumentForm::Markdown, bytes),
        };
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
            document.clone(),
            CurrentDocument {
                document,
                path,
                form,
                bytes,
                doc,
            },
        );
    }
    Ok(DocumentSet { documents, mounts })
}
