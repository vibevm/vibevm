#![deny(unsafe_code)]
use crate::commands::tree::tui::ui::editor_chrome::change_lane::{
    ChangeKind, ChangeListRef, ChangeProvider, ChangeStage, LineChangeMark,
};
use std::{collections::BTreeMap, path::Path, sync::Arc};
use vibe_wt::{
    RepoContext,
    git_client::{
        file_changes::{self as git, ChangeAvailability, CommitMode, FileChanges, RunStage},
        place_id::resolve_place_id,
    },
};

#[derive(Default)]
pub(crate) struct LiveGitChanges {
    marks: BTreeMap<usize, Arc<LineChangeMark>>,
    wide_ambiguous: bool,
}

impl LiveGitChanges {
    pub(crate) fn load(file_path: &Path, wide_ambiguous: bool) -> Option<Self> {
        let file = file_path.canonicalize().ok()?;
        let repo = RepoContext::discover(file.parent()?).ok()?;
        let root = repo.worktree_root?.canonicalize().ok()?;
        let rel = file
            .strip_prefix(&root)
            .ok()?
            .to_str()?
            .replace(std::path::MAIN_SEPARATOR, "/");
        let place = resolve_place_id(&root, &repo.git_common_dir, None);
        let fc = git::file_changes(&root, &place, &rel).ok()?;
        let changes = Self::from_file_changes(&fc, wide_ambiguous);
        changes.has_marks().then_some(changes)
    }

    pub(crate) fn from_file_changes(fc: &FileChanges, wide_ambiguous: bool) -> Self {
        let mut result = Self::default();
        result.set_wide_ambiguous(wide_ambiguous);
        if !matches!(
            fc.availability,
            ChangeAvailability::Tracked | ChangeAvailability::UntrackedWholeFile
        ) {
            return result;
        }
        for hunk in &fc.hunks {
            let list = match fc.mode {
                CommitMode::Staging => None,
                CommitMode::Changelists => hunk.list.as_ref().map(|l| ChangeListRef {
                    color_slot: l.color_slot,
                    name: l.name.clone(),
                    inactive: l.inactive,
                }),
            };
            let mut add = |disk: git::LineRange, kind, staged: bool| {
                let kind = match kind {
                    git::ChangeKind::Added => ChangeKind::Added,
                    git::ChangeKind::Modified => ChangeKind::Modified,
                    git::ChangeKind::DeletedBetween => ChangeKind::DeletedBetween,
                };
                let stage = if staged {
                    ChangeStage::Staged
                } else {
                    ChangeStage::Unstaged
                };
                let mark = Arc::new(LineChangeMark {
                    kind,
                    stage,
                    changelist: list.clone(),
                });
                if kind == ChangeKind::DeletedBetween {
                    // Direct edits own the row; among coincident gaps prefer staged deletions.
                    let line = disk.start.saturating_sub(1);
                    if result
                        .marks
                        .get(&line)
                        .is_none_or(|m| staged && m.kind == ChangeKind::DeletedBetween)
                    {
                        result.marks.insert(line, mark);
                    }
                } else {
                    for line in disk {
                        result.marks.insert(line, mark.clone());
                    }
                }
            };
            if hunk.runs.is_empty() {
                add(
                    hunk.disk.clone(),
                    hunk.kind,
                    hunk.stage == git::ChangeStage::Staged,
                );
            }
            for run in &hunk.runs {
                add(run.disk.clone(), run.kind, run.stage == RunStage::Staged);
            }
        }
        result
    }
    pub(crate) fn has_marks(&self) -> bool {
        !self.marks.is_empty()
    }
    pub(crate) fn set_wide_ambiguous(&mut self, wide: bool) {
        self.wide_ambiguous = wide;
    }
}
impl ChangeProvider for LiveGitChanges {
    fn wide_ambiguous(&self) -> bool {
        self.wide_ambiguous
    }
    fn line_change(&self, line: usize) -> Option<LineChangeMark> {
        self.marks.get(&line).map(|mark| (**mark).clone())
    }
}
