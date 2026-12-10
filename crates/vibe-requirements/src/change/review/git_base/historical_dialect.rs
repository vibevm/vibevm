specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE");

use super::{GitBases, GitTree, is_digest};
use crate::change::DialectSourceRead;
use std::path::Path;
use vibe_core::manifest::{self, Manifest, SourceDescriptor};
use vibe_dialect::{AreaPath, Lowered, LoweredDocument, Severity, SourceFile, SourceTree, Space};
use vibe_specdoc::{section_xml, unit_digest};

fn join(root: &str, path: &str) -> String {
    if root.is_empty() {
        path.into()
    } else {
        format!("{root}/{path}")
    }
}

fn directory(root: &str, path: &str) -> String {
    if path == "." {
        root.into()
    } else {
        join(root, path)
    }
}

fn baseline<'a>(lowered: &'a Lowered, path: &str) -> Option<&'a LoweredDocument> {
    let mut docs = lowered
        .documents
        .iter()
        .filter(|d| d.space == Space::Baseline && d.path == path);
    let doc = docs.next()?;
    docs.next().is_none().then_some(doc)
}

fn capture(
    tree: &GitTree,
    node: &str,
    dir: &str,
    area: &[AreaPath],
    rows: &[SourceDescriptor],
    candidate: (&str, &[u8]),
) -> Option<SourceTree> {
    let root = directory(node, dir);
    let mut files = Vec::new();
    let mut admit = |full: &str| -> Option<()> {
        let relative = if root.is_empty() {
            full
        } else {
            full.strip_prefix(&root)?.strip_prefix('/')?
        };
        let node_path = if dir == "." {
            relative.to_owned()
        } else {
            join(dir, relative)
        };
        if vibe_dialect::in_area(area, relative)
            && !manifest::in_mount_directory(rows, &node_path)
            && !vibe_core::layout::is_generated_boot_output(Path::new(&node_path))
        {
            let bytes = if full == candidate.0 {
                candidate.1.to_vec()
            } else {
                tree.bytes(full).ok()??
            };
            files.push(SourceFile {
                path: relative.into(),
                bytes,
            });
        }
        Some(())
    };
    for part in area {
        let prefix = match part {
            AreaPath::All => root.clone(),
            AreaPath::Under(dir) => join(&root, dir),
            AreaPath::File(file) => {
                let full = join(&root, file);
                if tree.entry(&full).ok()?.is_some() {
                    admit(&full)?;
                }
                continue;
            }
        };
        for (full, _) in tree.entries_under(&prefix).ok()? {
            admit(full)?;
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|a, b| a.path == b.path);
    Some(SourceTree { files })
}

impl GitBases {
    /// Look up the digest-pinned section of a mounted logical document (`mount/path`).
    /// The held source identifies the authored file, never the bytes to verify. Each
    /// candidate is lowered using its own selected-node manifest and regular blobs.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE")]
    pub fn dialect(
        &self,
        source: &DialectSourceRead,
        workspace_prefix: &str,
        node: &str,
        document: &str,
        id: &str,
        pin: &str,
    ) -> Option<String> {
        // The external host manifest is not evidence about a target Git revision.
        if source.anchor == manifest::SourceAnchor::Target || !is_digest(pin) {
            return None;
        }
        let path = document.strip_prefix(&source.mount)?.strip_prefix('/')?;
        let authored = &baseline(&source.lowered, path)?.source;
        let node = directory(workspace_prefix, node);
        let full = join(&directory(&node, &source.directory), authored);
        self.find_blob(&[full], |tree, full, bytes| {
            let manifest = tree.bytes(&join(&node, Manifest::FILENAME)).ok()??;
            let manifest = Manifest::parse_str(std::str::from_utf8(&manifest).ok()?).ok()?;
            if manifest.consumer_node()?.coordinate() != source.coordinate {
                return None;
            }
            let rows = match &manifest.package {
                Some(p) => p.sources.as_deref(),
                None => manifest.project.as_ref()?.sources.as_deref(),
            }?;
            let mut matching = rows
                .iter()
                .filter(|row| row.anchor() == source.anchor)
                .filter_map(|row| Some((row.selector().path(), row.dialect()?)))
                .filter(|(_, s)| s.mount == source.mount);
            let (dir, row) = matching.next()?;
            if matching.next().is_some()
                || dir != source.directory
                || row.dialect != source.dialect
                || row.edition != source.edition
            {
                return None;
            }
            let area = vibe_dialect::area(&row.dialect, &row.edition)?;
            let recipe = vibe_dialect::recipe(&row.dialect, &row.edition)?;
            let inputs = capture(tree, &node, dir, area, rows, (full, bytes))?;
            let lowered = recipe.lower(&inputs);
            let doc = baseline(&lowered, path)?;
            if &doc.source != authored
                || lowered.diagnostics.iter().any(|d| {
                    d.severity == Severity::Error && d.file.as_ref().is_none_or(|f| f == authored)
                })
            {
                return None;
            }
            let mut sections: Vec<_> = doc.doc.sections.iter().collect();
            let mut found = None;
            while let Some(section) = sections.pop() {
                if section.id.as_deref() == Some(id) && found.replace(section).is_some() {
                    return None;
                }
                sections.extend(&section.sections);
            }
            let section = found?;
            (unit_digest(section) == pin).then(|| section_xml(section))
        })
    }
}
