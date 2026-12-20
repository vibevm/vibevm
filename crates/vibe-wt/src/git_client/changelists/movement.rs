#![deny(unsafe_code)]
use super::super::{ChangeKind, ChangeTree, live::Live};
use super::*;
use crate::RepoContext;

/// The target list and the published place generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveOutcome {
    pub target_id: String,
    pub created: bool,
    pub revision: u64,
}

/// Include only explicitly assigned untracked files, never all untracked files.
pub(crate) fn inspect_lists(
    repo: &RepoContext,
    root: &Path,
    tree: &ChangeTree,
) -> WtResult<(Live, PlaceChangelists)> {
    let mut live = Live::inspect(repo, root, tree)?;
    let before = live.store.checkout_place(&live.id, root, false)?;
    if live.view.revision != before.revision {
        return Err(invalid("stale changelist revision"));
    }
    let assigned: BTreeSet<_> = before.lists.iter().flat_map(|l| &l.paths).collect();
    live.paths.extend(
        tree.entries
            .iter()
            .filter(|e| e.kind == ChangeKind::Untracked && assigned.contains(&e.rel_path))
            .map(|e| e.rel_path.clone()),
    );
    live.view = before.clone();
    live.view.reconcile(&live.paths, &live.keys)?;
    Ok((live, before))
}

pub(crate) fn refresh_lists(repo: &RepoContext, root: &Path) -> WtResult<()> {
    let tree = ChangeTree::inspect(repo, root)?;
    let (live, before) = inspect_lists(repo, root, &tree)?;
    live.store
        .publish_projection(&live.id, root, &before, live.view)?;
    Ok(())
}

impl PlaceChangelists {
    pub(crate) fn move_selection(
        &mut self,
        tree: &ChangeTree,
        target: &str,
        comment: Option<&str>,
        paths: &[String],
        hunks: &[HunkKey],
    ) -> WtResult<(String, bool)> {
        if tree.scan_truncated || (paths.is_empty() && hunks.is_empty()) {
            return Err(invalid(
                "a complete scan and nonempty selection are required",
            ));
        }
        let dirty: BTreeSet<_> = self
            .lists
            .iter()
            .flat_map(|l| l.owned_paths())
            .chain(
                tree.entries
                    .iter()
                    .filter(|e| e.kind == ChangeKind::Untracked && !e.is_dir)
                    .map(|e| e.rel_path.clone()),
            )
            .collect();
        for path in paths {
            relative(path)?;
            if !dirty.contains(path) {
                return Err(invalid(format!("not a dirty path: {path}")));
            }
        }
        let known: std::collections::HashSet<_> = self.anchors.iter().map(|a| &a.key).collect();
        for key in hunks {
            if !known.contains(key) || paths.iter().any(|p| p.as_bytes() == key.path) {
                return Err(invalid("stale hunk or overlapping file selection"));
            }
        }
        let (id, created) = match resolve_list_checked(self, target)? {
            Some(id) => (id.to_owned(), false),
            None => {
                let comment =
                    comment.ok_or_else(|| invalid(format!("unknown changelist: {target}")))?;
                let id = self.create(target)?.id;
                list_mut(self, &id)?.comment = comment.into();
                (id, true)
            }
        };
        self.move_paths(&id, paths)?;
        self.move_hunks(&id, hunks)?;
        Ok((id, created))
    }
}

/// Move whole dirty files or live hunk keys in one generation. A comment (even
/// empty) permits creation of a missing list; existing comments are untouched.
/// ```
/// let _ = vibe_wt::git_client::move_to_changelist;
/// ```
pub fn move_to_changelist(
    repo_root: &Path,
    place_id: &str,
    target_list: &str,
    create_comment: Option<&str>,
    paths: &[String],
    hunks: &[HunkKey],
) -> WtResult<MoveOutcome> {
    let repo = RepoContext::discover(repo_root)?;
    let root = repo
        .worktree_root
        .as_deref()
        .ok_or_else(|| invalid("working tree required"))?;
    let tree = ChangeTree::inspect(&repo, root)?;
    let (mut live, before) = inspect_lists(&repo, root, &tree)?;
    if live.id != place_id {
        return Err(invalid("wrong changelist place"));
    }
    let (target_id, created) =
        live.view
            .move_selection(&tree, target_list, create_comment, paths, hunks)?;
    let place = live
        .store
        .publish_projection(place_id, root, &before, live.view)?;
    Ok(MoveOutcome {
        target_id,
        created,
        revision: place.revision,
    })
}
