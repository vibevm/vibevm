#![deny(unsafe_code)]
use super::*;
use ratatui_crossterm::crossterm::event::KeyCode as K;
use vibe_wt::{
    WtError, WtResult,
    git_client::{ChangelistStore, hunk_key::SelectionKey, is_reserved_default_name},
};

pub(crate) enum Target {
    Files(Vec<String>),
    Changes(Vec<SelectionKey>),
}
impl Target {
    pub(super) fn description(&self, l: UiLang) -> String {
        let what = match self {
            Self::Files(paths) if paths.len() == 1 => {
                format!("{} {}", l.tr("file", "файл"), clean_text(&paths[0]))
            }
            Self::Files(paths) => super::super::changes::plural_files_for(paths.len(), l),
            Self::Changes(keys) if keys.len() == 1 => {
                let a = &keys[0].anchor;
                format!(
                    "{} @{} {} {}",
                    l.tr("hunk", "кусок"),
                    a.old_start0 + 1,
                    l.tr("from", "из"),
                    clean_text(&String::from_utf8_lossy(&a.path))
                )
            }
            Self::Changes(keys) => format!("{}: {}", l.tr("hunks", "кусков"), keys.len()),
        };
        format!("{}: {what}", l.tr("Moving", "Переносится"))
    }
}
pub(crate) enum Destination {
    Existing(String),
    New { name: String, comment: String },
}
#[derive(Default)]
pub(super) struct NewList {
    pub name: String,
    pub comment: String,
    pub editing_comment: bool,
}
impl NewList {
    pub fn field(&mut self) -> &mut String {
        if self.editing_comment {
            &mut self.comment
        } else {
            &mut self.name
        }
    }
    pub fn error(&self, l: UiLang) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            Some(l.tr("Name is required", "Укажите название"))
        } else if is_reserved_default_name(self.name.trim()) {
            Some(l.tr("Reserved name", "Название зарезервировано"))
        } else {
            None
        }
    }
}
impl CommitScreenState {
    pub(super) fn open_move(&mut self) {
        if self.staging() || self.preview.is_some() {
            return;
        }
        let rows = self.rows();
        let Some(row) = rows.get(self.cursor).filter(|r| r.category == 0) else {
            return;
        };
        let Some(path) = &row.path else { return };
        let target = match self.focus {
            CommitFocus::Tree => {
                let mut paths = vec![path.clone()];
                if self.row_state(path, None) == CheckState::Checked {
                    paths = self
                        .all_paths()
                        .into_iter()
                        .filter(|p| self.row_state(p, None) == CheckState::Checked)
                        .collect();
                }
                Target::Files(paths)
            }
            CommitFocus::Diff => {
                let Some(key) = self.diff_key.as_ref().filter(|k| {
                    k.pair == DiffPair::HeadDisk && Some(*k) == self.current_diff_key().as_ref()
                }) else {
                    return;
                };
                let Some(diff) = self
                    .diff
                    .as_ref()
                    .filter(|d| d.rel_path == key.path && !d.is_secret_masked)
                else {
                    return;
                };
                if key.edits.is_empty() && row.list.is_none() {
                    Target::Files(vec![path.clone()])
                } else {
                    let cursor = diff.view.borrow().cursor;
                    let Some(first) = self.items(cursor, false).first().copied() else {
                        return;
                    };
                    let index = match first {
                        DiffItem::HunkHeader { hunk_index }
                        | DiffItem::RawLine { hunk_index, .. } => hunk_index,
                    };
                    let Some(edit) = key.edits.get(index) else {
                        return;
                    };
                    let marks = &self.snapshot.as_ref().unwrap().lists.selection.included;
                    let selected: Vec<_> = key
                        .edits
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            self.owned(path, *i)
                                && self.expanded_hunks.contains(&(path.clone(), *i))
                        })
                        .filter_map(|(_, e)| {
                            marks
                                .iter()
                                .find(|m| m.anchor == e.key.anchor && !m.lines.is_empty())
                                .cloned()
                        })
                        .collect();
                    if selected.iter().any(|m| m.anchor == edit.key.anchor) {
                        Target::Changes(selected)
                    } else {
                        Target::Changes(vec![edit.key.clone()])
                    }
                }
            }
            _ => return,
        };
        self.overlay = Some(Overlay::Move(0, target));
    }
    pub(super) fn move_key(
        &mut self,
        mut index: usize,
        target: Target,
        key: K,
        selector: bool,
        l: UiLang,
    ) {
        let Some(s) = &self.snapshot else { return };
        let count = s.lists.lists.len();
        match key {
            K::Down => index = (index + 1).min(count),
            K::Up => index = index.saturating_sub(1),
            K::Enter => {
                if let Some(list) = s.lists.lists.get(index) {
                    self.mutate(
                        Mutation::Move(Destination::Existing(list.id.clone()), target),
                        selector,
                        l,
                    );
                } else {
                    self.overlay = Some(Overlay::CreateMove(NewList::default(), target));
                }
                return;
            }
            _ => {}
        }
        self.overlay = Some(Overlay::Move(index, target));
    }
    pub(super) fn create_move_key(
        &mut self,
        mut form: NewList,
        target: Target,
        key: K,
        selector: bool,
        l: UiLang,
    ) {
        match key {
            K::Tab | K::BackTab => form.editing_comment = !form.editing_comment,
            K::Char(c) => form.field().push(c),
            K::Backspace => {
                form.field().pop();
            }
            K::Enter if form.error(l).is_none() => {
                self.mutate(
                    Mutation::Move(
                        Destination::New {
                            name: form.name.trim().into(),
                            comment: form.comment.trim().into(),
                        },
                        target,
                    ),
                    selector,
                    l,
                );
                return;
            }
            _ => {}
        }
        self.overlay = Some(Overlay::CreateMove(form, target));
    }
}

fn refused(reason: &str) -> WtError {
    WtError::MergePrecondition {
        reason: reason.into(),
    }
}
// Work against a fresh worker-side projection, not the revision before queued mark saves.
pub(super) fn apply(
    store: &ChangelistStore,
    root: &Path,
    place: &str,
    op: Mutation,
) -> WtResult<()> {
    let s = load(root)?;
    if s.place_id != place || s.mode != CommitMode::Changelists {
        return Err(refused("Refresh changelists / Обновите списки изменений"));
    }
    let (destination, target) = match op {
        Mutation::Active(id) => {
            let paths: Vec<_> = s
                .lists
                .lists
                .iter()
                .flat_map(|l| l.paths.iter().cloned())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let keys: Vec<_> = s
                .files
                .values()
                .flatten()
                .map(|e| e.key.anchor.clone())
                .collect();
            return store.set_active_checked(place, &id, Some(s.lists.revision), &paths, &keys);
        }
        Mutation::Move(d, t) => (d, t),
        _ => unreachable!(),
    };
    let stale = || refused("Selection changed; refresh / Отбор устарел, обновите изменения");
    let (paths, hunks) = match target {
        Target::Files(files) => {
            let conflicts = conflict_paths(&s.repo);
            if files.is_empty()
                || files.iter().any(|p| {
                    conflicts.contains(p.as_str())
                        || !s.repo.changes.entries.iter().any(|e| {
                            &e.rel_path == p
                                && !e.is_dir
                                && !matches!(
                                    e.kind,
                                    ChangeKind::IgnoredCache | ChangeKind::IgnoredOwn
                                )
                        })
                })
            {
                return Err(stale());
            }
            (files, Vec::new())
        }
        Target::Changes(changes) => {
            for k in &changes {
                if !s
                    .files
                    .values()
                    .flatten()
                    .any(|e| e.key.anchor == k.anchor && e.key.source_digest == k.source_digest)
                {
                    return Err(stale());
                }
                if !k.lines.is_empty() {
                    return Err(refused(
                        "Line ownership unavailable / Перенос строк недоступен",
                    ));
                }
            }
            (
                Vec::new(),
                changes.into_iter().map(|k| k.anchor).collect::<Vec<_>>(),
            )
        }
    };
    let (target_list, create_comment) = match &destination {
        Destination::Existing(id) => (id.as_str(), None),
        Destination::New { name, comment } => (name.as_str(), Some(comment.as_str())),
    };
    vibe_wt::git_client::move_to_changelist(
        root,
        place,
        target_list,
        create_comment,
        &paths,
        &hunks,
    )
    .map(|_| ())
}
