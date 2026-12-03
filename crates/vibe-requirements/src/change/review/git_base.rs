specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE");

mod historical_dialect;
#[cfg(test)]
mod historical_dialect_cases;

use crate::change::{
    DocumentForm, evaluation::HeldEvaluation, model::find_section, replay::GitTree,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use vibe_specdoc::{from_markdown, from_xml, section_xml, unit_digest};

/// The immutable commit names used by all historical base lookups for one review.
#[derive(Debug)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE")]
pub struct GitBases {
    repo: PathBuf,
    head: Option<String>,
    merge_base: Option<String>,
}

fn is_digest(pin: &str) -> bool {
    pin.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

impl GitBases {
    /// Capture HEAD and, if supplied, its merge base with the held replay commit OID.
    /// An unavailable repository has no candidates; no lookup follows a moving ref.
    pub fn capture(repo: &Path, target_oid: Option<&str>) -> Self {
        let repo = repo.canonicalize().unwrap_or_else(|_| repo.to_owned());
        let head = GitTree::resolve_commit(&repo, "HEAD").ok();
        let merge_base = head
            .as_ref()
            .and_then(|h| GitTree::merge_base(&repo, h, target_oid?));
        Self {
            repo,
            head,
            merge_base,
        }
    }

    fn revisions(&self, paths: &[String]) -> impl Iterator<Item = String> {
        let mut seen = HashSet::new();
        let history = std::iter::once_with(|| {
            GitTree::path_history(&self.repo, self.head.as_deref()?, paths)
        })
        .flatten()
        .flatten();
        self.head
            .iter()
            .chain(&self.merge_base)
            .cloned()
            .chain(history)
            .filter(move |oid| seen.insert(oid.clone()))
    }

    // Delay reading bytes until the commit has exactly one admitted file and its
    // blob hasn't been tried. Keep the tree with the bytes for historical lowering.
    fn find_blob<T>(
        &self,
        paths: &[String],
        mut visit: impl FnMut(&GitTree, &str, &[u8]) -> Option<T>,
    ) -> Option<T> {
        if paths.is_empty() {
            return None;
        }
        let mut seen = HashSet::new();
        self.revisions(paths).find_map(|oid| {
            let tree = GitTree::at_commit(&self.repo, &oid, &oid).ok()?;
            let mut selected = None;
            for path in paths {
                if let Some(blob) = tree.historical_entry(path).ok()?
                    && selected.replace((path, blob)).is_some()
                {
                    return None;
                }
            }
            let (path, blob) = selected?;
            if !seen.insert(blob.oid().to_owned()) {
                return None;
            }
            let bytes = tree.bytes(path).ok()??;
            visit(&tree, path, &bytes)
        })
    }

    /// Return the first historical native section matching both the literal ID and
    /// its unit digest. Only repository-relative candidates retained by evaluation
    /// are searched, including when the evaluated document itself was absent.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE")]
    pub fn native(
        &self,
        input: &HeldEvaluation,
        document: &str,
        id: &str,
        pin: &str,
    ) -> Option<String> {
        if !is_digest(pin) {
            return None;
        }
        let paths = input.native_candidates.get(document)?;
        self.find_blob(paths, |_, path, bytes| {
            let text = std::str::from_utf8(bytes).ok()?;
            let form = input
                .baseline
                .get(document)
                .filter(|doc| Path::new(path).ends_with(&doc.path))
                .map(|doc| doc.form)
                .or_else(|| match path.rsplit_once('.')?.1 {
                    "xml" => Some(DocumentForm::Xml),
                    "md" => Some(DocumentForm::Markdown),
                    _ => None,
                })?;
            let doc = match form {
                DocumentForm::Xml => from_xml(text),
                DocumentForm::Markdown => from_markdown(text),
            }
            .ok()?;
            let section = find_section(&doc.sections, id)?;
            (unit_digest(section) == pin).then(|| section_xml(section))
        })
    }
}

#[cfg(test)]
#[path = "git_base_cases.rs"]
mod cases;
