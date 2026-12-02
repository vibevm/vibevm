//! Select a native baseline from the manifests and blobs of one commit.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS");

use super::{GitTree, ReplayError};
use crate::change::{
    ChangeModel, CurrentDocument, DocumentForm, DocumentSet, ModelError, model::split_address,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use vibe_core::{
    layout,
    manifest::{
        self, Manifest, SelectedSource, SourceDescriptor, SourceInterpretation, SourceSelector,
    },
};

/// The referenced target documents and the repository paths that could supply each one.
#[derive(Debug, Default)]
pub struct FrozenBaseline {
    /// Documents retain their selected-node-relative path, native form, bytes and parsed tree.
    pub docs: DocumentSet,
    /// Sorted repository-relative paths, indexed by logical document, including misses.
    pub candidates: BTreeMap<String, Vec<String>>,
}

fn join(base: &str, path: &str) -> String {
    match (base, path) {
        ("", part) | (part, "") => part.to_owned(),
        _ => format!("{base}/{path}"),
    }
}
fn invalid(path: &str) -> ReplayError {
    ReplayError::InvalidTree(path.into())
}
fn refuse(path: &str, reason: &'static str) -> ReplayError {
    ModelError::Document {
        path: path.into(),
        reason,
    }
    .into()
}

// A workspace glob matches characters within one component; only a whole **
// may consume a separator. Keep the reachable offsets instead of backtracking.
fn component_matches(pattern: &str, name: &str) -> Result<bool, ReplayError> {
    let mut chars = pattern.chars().peekable();
    let name: Vec<_> = name.chars().collect();
    let mut offsets = BTreeSet::from([0]);
    while let Some(c) = chars.next() {
        if c == '*' {
            if let Some(&start) = offsets.first() {
                offsets.extend(start..=name.len());
            }
            continue;
        }
        let mut class = Vec::new();
        let negated = c == '[' && chars.next_if_eq(&'!').is_some();
        if c == '[' {
            let first = chars.next().ok_or_else(|| invalid(pattern))?;
            class.push(first);
            loop {
                match chars.next() {
                    Some(']') => break,
                    Some(ch) => class.push(ch),
                    None => return Err(invalid(pattern)),
                }
            }
        }
        offsets = offsets
            .into_iter()
            .filter_map(|i| {
                let ch = *name.get(i)?;
                let matches = if c == '[' {
                    let mut range = class.as_slice();
                    let mut hit = false;
                    while !range.is_empty() {
                        if let [lo, '-', hi, rest @ ..] = range {
                            hit |= (*lo..=*hi).contains(&ch);
                            range = rest;
                        } else {
                            hit |= range[0] == ch;
                            range = &range[1..];
                        }
                    }
                    hit != negated
                } else {
                    c == '?' || c == ch
                };
                matches.then_some(i + 1)
            })
            .collect();
    }
    Ok(offsets.contains(&name.len()))
}

fn member_dirs(tree: &GitTree, dir: &str, pattern: &str) -> Result<Vec<String>, ReplayError> {
    let parts: Vec<_> = pattern.split('/').collect();
    for &part in &parts {
        let literal = part.replace(['*', '?'], "x");
        manifest::declarant_path_component(&literal).map_err(|_| invalid(pattern))?;
        if part.contains("**") && part != "**" {
            return Err(invalid(pattern));
        }
        component_matches(part, "")?;
    }
    let first = parts.iter().position(|p| p.contains(['*', '?', '[']));
    let Some(first) = first else {
        return Ok(vec![join(dir, pattern)]);
    };
    let base = if first == 0 {
        dir.into()
    } else {
        join(dir, &parts[..first].join("/"))
    };
    let start = base.len() + usize::from(!base.is_empty());
    let mut dirs = BTreeSet::new();
    for (path, _) in tree.entries_under(&base)? {
        let rest = &path[start..];
        dirs.extend(rest.match_indices('/').map(|(i, _)| &rest[..i]));
    }
    let mut matches = Vec::new();
    for subdir in dirs {
        let names: Vec<_> = subdir.split('/').collect();
        let mut offsets = BTreeSet::from([0]);
        for &part in &parts[first..] {
            if part == "**" {
                if let Some(&start) = offsets.first() {
                    offsets.extend(start..=names.len());
                }
            } else {
                let mut next = BTreeSet::new();
                for i in offsets {
                    if let Some(name) = names.get(i)
                        && component_matches(part, name)?
                    {
                        next.insert(i + 1);
                    }
                }
                offsets = next;
            }
        }
        if offsets.contains(&names.len()) {
            let child = join(&base, subdir);
            if tree.entry(&join(&child, Manifest::FILENAME))?.is_some() {
                matches.push(child);
            }
        }
    }
    Ok(matches)
}

fn selected_manifest(tree: &GitTree, root: &str, selected: &str) -> Result<Manifest, ReplayError> {
    let mut stack = vec![root.to_owned()];
    let mut visited = BTreeSet::new();
    let mut found = None;
    while let Some(dir) = stack.pop() {
        if !visited.insert(dir.clone()) {
            return Err(invalid(&dir));
        }
        let path = join(&dir, Manifest::FILENAME);
        let bytes = tree.bytes(&path)?.ok_or_else(|| invalid(&path))?;
        let manifest =
            Manifest::parse_str(std::str::from_utf8(&bytes).map_err(|_| invalid(&path))?)
                .map_err(|_| invalid(&path))?;
        if let Some(ws) = &manifest.workspace {
            for pattern in ws.members.iter().rev() {
                stack.extend(member_dirs(tree, &dir, pattern)?.into_iter().rev());
            }
        }
        if dir == selected {
            found = Some(manifest);
        }
    }
    found.ok_or_else(|| invalid(selected))
}

struct NativeSources<'a> {
    tree: &'a GitTree,
    node: &'a str,
    coordinate: &'a str,
    rows: &'a [SourceDescriptor],
    explicit: bool,
}
impl NativeSources<'_> {
    fn form(&self, path: &str) -> Result<Option<DocumentForm>, ReplayError> {
        if layout::is_reserved_boot_source(Path::new(path))
            || manifest::in_mount_directory(self.rows, path)
        {
            return Ok(None);
        }
        if self.explicit {
            Ok(
                match manifest::select_source_rows(self.coordinate, self.rows, path)
                    .map_err(|_| invalid(path))?
                {
                    SelectedSource::Descriptor { descriptor, .. }
                        if descriptor.interpretation() == SourceInterpretation::VibeSpec =>
                    {
                        Some(if descriptor.media() == "application/xml" {
                            DocumentForm::Xml
                        } else {
                            DocumentForm::Markdown
                        })
                    }
                    SelectedSource::NeedsInput { .. } => {
                        return Err(refuse(path, "ambiguous source declaration"));
                    }
                    _ => None,
                },
            )
        } else {
            Ok(match path.rsplit_once('.').map(|(_, ext)| ext) {
                Some("xml") => Some(DocumentForm::Xml),
                Some("md") => Some(DocumentForm::Markdown),
                _ => None,
            })
        }
    }
    fn paths(&self, document: &str) -> Result<BTreeSet<String>, ReplayError> {
        let mut paths = BTreeSet::new();
        if document.starts_with("changes/") {
            return Ok(paths);
        }
        let specs = vibe_core::machine_json_path(&layout::current_specs_root());
        for row in self.rows {
            if let SourceSelector::File(path) = row.selector()
                && vibe_spec::canonical_doc_path(path) == document
            {
                paths.insert(path.clone());
            }
        }
        let parent = document.rsplit_once('/').map_or("", |(p, _)| p);
        for base in ["", layout::LEGACY_SPECS_DIR, &specs] {
            let stem = join(base, document);
            let dir = join(base, parent);
            let active = if self.explicit {
                self.rows.iter().any(|r| r.interpretation()==SourceInterpretation::VibeSpec && matches!(r.selector(), SourceSelector::Directory(d) if Path::new(&dir).starts_with(d)))
            } else {
                base == specs
            };
            if !active {
                continue;
            }
            if vibe_spec::canonical_doc_path(&format!("{stem}.md")) == document {
                paths.extend([format!("{stem}.md"), format!("{stem}.xml")]);
            }
            let full_dir = join(self.node, &dir);
            for (file, _) in self.tree.entries_under(&full_dir)? {
                let rel = if self.node.is_empty() {
                    file
                } else {
                    &file[self.node.len() + 1..]
                };
                if rel.rsplit_once('/').map_or("", |(p, _)| p) == dir
                    && vibe_spec::canonical_doc_path(rel) == document
                {
                    paths.insert(rel.into());
                }
            }
        }
        Ok(paths)
    }
    fn read(&self, document: &str, out: &mut FrozenBaseline) -> Result<(), ReplayError> {
        let candidates = out.candidates.entry(document.into()).or_default();
        let mut present = None;
        for path in self.paths(document)? {
            let Some(form) = self.form(&path)? else {
                continue;
            };
            let full = join(self.node, &path);
            if self.tree.entry(&full)?.is_some()
                && present.replace((path, form, full.clone())).is_some()
            {
                return Err(refuse(
                    document,
                    "multiple native files map to one document",
                ));
            }
            candidates.push(full);
        }
        if let Some((path, form, full)) = present {
            let bytes = self.tree.bytes(&full)?.ok_or_else(|| invalid(&full))?;
            let text =
                std::str::from_utf8(&bytes).map_err(|_| refuse(&path, "document is not UTF-8"))?;
            let doc = match form {
                DocumentForm::Xml => vibe_specdoc::from_xml(text),
                DocumentForm::Markdown => vibe_specdoc::from_markdown(text),
            }
            .map_err(|_| refuse(&path, "document does not parse"))?;
            out.docs.documents.insert(
                document.into(),
                CurrentDocument {
                    document: document.into(),
                    path,
                    form,
                    bytes,
                    doc,
                },
            );
        }
        Ok(())
    }
}

/// Resolve the node in the frozen workspace and read only documents named by the held change.
/// `workspace_prefix` is repository-relative (empty at the top); `node` is workspace-relative
/// (`.` selects the root). No missing manifest or source is replaced with checkout metadata.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
pub fn baseline(
    tree: &GitTree,
    workspace_prefix: &str,
    node: &str,
    model: &ChangeModel,
) -> Result<FrozenBaseline, ReplayError> {
    let selected = if node == "." {
        workspace_prefix.into()
    } else {
        manifest::declarant_path(Path::new(node)).map_err(|_| invalid(node))?;
        join(workspace_prefix, node)
    };
    let manifest = selected_manifest(tree, workspace_prefix, &selected)?;
    let coordinate = model.manifest.coordinate();
    if !manifest
        .consumer_node()
        .is_some_and(|n| n.group.is_some() && n.coordinate() == coordinate)
    {
        return Err(invalid(&join(&selected, Manifest::FILENAME)));
    }
    let rows = manifest
        .package
        .as_ref()
        .and_then(|p| p.sources.as_deref())
        .or_else(|| manifest.project.as_ref()?.sources.as_deref());
    let sources = NativeSources {
        tree,
        node: &selected,
        coordinate,
        explicit: rows.is_some_and(manifest::sources_opt_in),
        rows: rows.unwrap_or_default(),
    };
    let mut result = FrozenBaseline::default();
    result.docs.mounts = sources
        .rows
        .iter()
        .filter_map(|r| Some((r.dialect()?.mount.clone(), r.selector().path().into())))
        .collect();
    let mut documents = BTreeSet::new();
    for op in &model.operations {
        for address in std::iter::once(&op.target).chain(&op.parent) {
            let (document, _) = split_address(address).ok_or_else(|| invalid(address))?;
            manifest::declarant_path(Path::new(&document)).map_err(|_| invalid(address))?;
            documents.insert(document);
        }
    }
    for doc in documents {
        sources.read(&doc, &mut result)?;
    }
    Ok(result)
}
