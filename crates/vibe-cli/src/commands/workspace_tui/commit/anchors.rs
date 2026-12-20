#![deny(unsafe_code)]
//! Immutable projection of the schema-2 identities into a HEAD → disk diff.
use super::*;
use vibe_wt::{
    RepoContext, WtError, WtResult,
    git_client::{
        self as git,
        file_changes::{ChangeStage, file_changes},
        hunk_key::{Fingerprint, Layer, SelectionKey},
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edit {
    pub owner: String,
    pub key: SelectionKey,
    pub staged: bool,
}
pub(super) type Files = BTreeMap<String, Vec<Edit>>;
fn stale() -> WtError {
    WtError::MergePrecondition {
        reason:
            "Selection changed; refresh and review / Отбор устарел, обновите и проверьте изменения"
                .into(),
    }
}

pub(super) fn project(
    repo: &RepoSnapshot,
    id: &str,
    lists: &mut PlaceChangelists,
    live: &BTreeSet<String>,
) -> WtResult<Files> {
    let mut files = Files::new();
    for path in live {
        let file = file_changes(&repo.worktree_root, id, path)?;
        let rev = file.revision;
        if rev.head_oid != repo.head_oid || rev.store_revision != lists.revision {
            return Err(stale());
        }
        if file.hunks.is_empty() {
            continue;
        }
        let source_digest = rev
            .disk_digest
            .unwrap_or_else(|| Fingerprint::source(0, &[]));
        let mut edits = vec![];
        for h in file.hunks {
            let owner = h.list.ok_or_else(stale)?.id;
            edits.push(Edit {
                owner,
                key: SelectionKey {
                    anchor: h.key,
                    layer: Layer::HeadWork,
                    source_digest,
                    lines: vec![],
                },
                staged: h.stage == ChangeStage::Staged,
            });
        }
        edits.sort_by_key(|e| e.key.anchor.old_start0);
        files.insert(path.clone(), edits);
    }
    for list in &mut lists.lists {
        list.paths.retain(|p| !files.contains_key(p));
        list.hunks.clear();
        for (path, edits) in &files {
            let owned = edits.iter().filter(|e| e.owner == list.id);
            if owned.clone().next().is_some() {
                list.paths.push(path.clone());
            }
            list.hunks.extend(owned.map(|e| e.key.anchor.clone()));
        }
    }
    Ok(files)
}

pub(super) fn verify_diff(path: &str, edits: &[Edit], b: &[u8], raw: &[RawHunk]) -> WtResult<()> {
    let Some(first) = edits.first() else {
        return Ok(());
    };
    // The core projection supplies the source fingerprint and HEAD ranges.
    // Do not synthesize or parse patch headers in the UI.
    if edits.len() != raw.len()
        || ![0o100644, 0o100755, 0]
            .into_iter()
            .any(|mode| Fingerprint::source(mode, b) == first.key.source_digest)
        || edits.iter().zip(raw).any(|(edit, h)| {
            let key = &edit.key.anchor;
            key.path != path.as_bytes()
                || key.old_start0
                    != h.old_start.saturating_sub(usize::from(h.old_count != 0)) as u64
                || key.old_len != h.old_count as u64
        })
    {
        return Err(stale());
    }
    Ok(())
}

#[derive(Clone)]
pub(crate) struct Guard {
    pub id: String,
    pub files: Files,
    pub marks: git::Selection,
}
impl Guard {
    pub(super) fn validate(&self, root: &Path) -> WtResult<()> {
        let repo = RepoContext::discover(root)?;
        for (path, expected) in &self.files {
            let file = file_changes(root, &self.id, path)?;
            if file.hunks.len() != expected.len()
                || file.hunks.iter().any(|h| {
                    !expected.iter().any(|e| {
                        e.key.anchor == h.key
                            && h.list.as_ref().is_some_and(|l| l.id == e.owner)
                            && e.key.source_digest
                                == file
                                    .revision
                                    .disk_digest
                                    .unwrap_or_else(|| Fingerprint::source(0, &[]))
                    })
                })
            {
                return Err(stale());
            }
            let (_, b, raw) = pairs::read(
                DiffPair::HeadDisk,
                &repo,
                root,
                file.revision.head_oid.as_deref(),
                file.old_path.as_deref(),
                path,
                git::RAW_HUNK_HARD_BYTES,
            )?;
            verify_diff(path, expected, &b, &raw)?;
            for (edit, h) in expected.iter().zip(raw) {
                if let Some(mark) = self
                    .marks
                    .included
                    .iter()
                    .find(|m| m.anchor == edit.key.anchor)
                {
                    for &(i, fp) in &mark.lines {
                        let line = h.lines.get(i as usize).ok_or_else(stale)?;
                        if fp
                            != Fingerprint::signed_line(
                                line.kind == RawLineKind::Added,
                                &line.raw_bytes,
                            )
                        {
                            return Err(stale());
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

pub(crate) struct Save {
    pub id: String,
    pub before: git::Selection,
    pub marks: git::Selection,
    pub files: Files,
}
impl Save {
    pub(super) fn run(self, root: &Path) -> WtResult<()> {
        let store = git::ChangelistStore::new(RepoContext::discover(root)?.git_common_dir);
        let mut place = store.checkout_place(&self.id, root, true)?;
        if place.selection != self.before && place.selection != self.marks {
            return Err(stale());
        }
        let revision = place.revision;
        for (path, edits) in self.files {
            if !self
                .marks
                .included
                .iter()
                .chain(&self.marks.excluded)
                .any(|m| m.anchor.path == path.as_bytes())
            {
                continue;
            }
            for list in &mut place.lists {
                list.paths.retain(|p| p != &path);
                list.hunks.retain(|k| k.path != path.as_bytes());
            }
            place.anchors.retain(|a| a.key.path != path.as_bytes());
            for e in edits {
                let list = place
                    .lists
                    .iter_mut()
                    .find(|l| l.id == e.owner)
                    .ok_or_else(stale)?;
                list.hunks.push(e.key.anchor.clone());
                place.anchors.push(git::Anchor {
                    key: e.key.anchor,
                    variants: vec![Layer::HeadWork],
                    mode: None,
                });
            }
        }
        place.selection = self.marks;
        // Base store fallback: replace with set_selection_checked once live anchors are persisted.
        if store.read_place(&self.id)?.revision != revision {
            return Err(stale());
        }
        store.restore_place_snapshot(&self.id, &place.into())
    }
}
