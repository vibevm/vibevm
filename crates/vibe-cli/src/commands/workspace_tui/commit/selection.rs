#![deny(unsafe_code)]
use super::*;
use vibe_wt::git_client::{
    Selection,
    hunk_key::{Fingerprint, Layer, SelectionKey},
};

#[derive(Default)]
pub(super) struct Marks {
    seeded: bool,
    stored: Selection,
    projected: Selection,
    touched: bool,
    active: Option<String>,
    pub read_only: bool,
}
fn replace(marks: &mut Selection, key: SelectionKey, on: bool) {
    marks.included.retain(|m| m.anchor != key.anchor);
    marks.excluded.retain(|m| m.anchor != key.anchor);
    if on {
        marks.included.push(key)
    } else {
        marks.excluded.push(key)
    }
}
impl CommitScreenState {
    pub(super) fn selectable_hunks(&self) -> Option<(&str, &[RawHunk])> {
        let diff = self.diff.as_ref()?;
        if diff.is_secret_masked || diff.view.borrow().document().is_none() {
            return None;
        }
        let path = self.diff_path.as_deref()?;
        self.raw_hunks
            .get(path)
            .filter(|h| !h.is_empty())
            .map(|h| (path, h.as_slice()))
    }
    pub(super) fn owned(&self, path: &str, index: usize) -> bool {
        let Some(k) = &self.diff_key else { return true };
        k.list
            .as_ref()
            .is_none_or(|id| k.path == path && k.edits.get(index).is_some_and(|e| &e.owner == id))
    }
    pub(super) fn selection_guard(&self, selection: &SelectionSet) -> Option<anchors::Guard> {
        let s = self.snapshot.as_ref().filter(|_| !self.staging())?;
        let files = selection
            .resolve_selected_paths(&self.all_paths())
            .into_iter()
            .filter_map(|p| Some((p.to_owned(), s.files.get(p)?.clone())))
            .collect();
        Some(anchors::Guard {
            id: s.place_id.clone(),
            files,
            marks: s.lists.selection.clone(),
        })
    }
    pub(super) fn seed_focus(&mut self) {
        if !self.marks.seeded
            && !self.staging()
            && self
                .selection
                .resolve_selected_paths(&self.all_paths())
                .is_empty()
        {
            self.restore_marks();
            self.refresh_overlay();
        }
    }
    pub(super) fn restore_marks(&mut self) {
        if self.staging() {
            return;
        }
        let Some(s) = self.snapshot.as_mut() else {
            return;
        };
        let first = self.marks.active.as_ref() != Some(&s.lists.active_id);
        if first {
            self.marks.active = Some(s.lists.active_id.clone());
            if self.message.text().is_empty()
                && !self.amend
                && let Some(l) = s
                    .lists
                    .lists
                    .iter()
                    .find(|l| l.id == s.lists.active_id && !l.comment.trim().is_empty())
            {
                self.message
                    .set_lines(l.comment.lines().map(str::to_owned).collect());
            }
        }
        let marks = &mut s.lists.selection;
        let persisted = marks.clone();
        if self.marks.seeded && *marks == self.marks.stored {
            *marks = self.marks.projected.clone();
        }
        self.marks.stored = persisted;
        let seed = !self.marks.seeded
            && !self.marks.touched
            && marks.included.is_empty()
            && marks.excluded.is_empty();
        self.marks.seeded = true;
        self.selection.clear_all();
        for set in [&mut marks.included, &mut marks.excluded] {
            set.retain_mut(|m| {
                let Some(e) = std::str::from_utf8(&m.anchor.path)
                    .ok()
                    .and_then(|p| s.files.get(p))
                    .and_then(|edits| edits.iter().find(|e| e.key.anchor == m.anchor))
                else {
                    return false;
                };
                if m.layer == Layer::HeadIndex && !e.staged || m.layer == Layer::IndexWork {
                    return false;
                }
                m.source_digest = e.key.source_digest;
                true
            });
        }
        for edits in s.files.values() {
            for e in edits {
                if e.owner == s.lists.active_id
                    && (seed || first && e.staged)
                    && !marks
                        .included
                        .iter()
                        .chain(&marks.excluded)
                        .any(|m| m.anchor == e.key.anchor)
                {
                    marks.included.push(e.key.clone())
                }
            }
        }
        self.marks.projected = marks.clone();
        self.materialize();
    }
    // SelectionSet is only a projection for the existing Git operation APIs.
    fn materialize(&mut self) {
        let Some(s) = &self.snapshot else { return };
        let marks = &s.lists.selection.included;
        for (path, edits) in &s.files {
            self.selection.clear_hunks(path);
            let full = edits.iter().all(|e| {
                marks
                    .iter()
                    .any(|m| m.anchor == e.key.anchor && m.lines.is_empty())
            });
            if self.selection.is_selected(path) != full {
                self.selection
                    .toggle_path(path, false, std::slice::from_ref(path));
            }
            if full {
                continue;
            }
            for (hunk_index, e) in edits.iter().enumerate() {
                if let Some(m) = marks.iter().find(|m| m.anchor == e.key.anchor) {
                    let lines = (!m.lines.is_empty()).then(|| {
                        m.lines
                            .iter()
                            .map(|(i, _)| LineRange {
                                start: *i as usize,
                                end: *i as usize,
                            })
                            .collect()
                    });
                    self.selection
                        .select_hunk(path, HunkSelection { hunk_index, lines });
                }
            }
        }
    }
    fn changed(&mut self, before: Selection) {
        self.marks.touched = true;
        self.marks.seeded = true;
        self.materialize();
        self.refresh_overlay();
        let Some(s) = &self.snapshot else { return };
        if self.marks.read_only || s.lists.selection == before {
            return;
        }
        let save = anchors::Save {
            id: s.place_id.clone(),
            before: self.marks.stored.clone(),
            marks: s.lists.selection.clone(),
            files: s.files.clone(),
        };
        self.marks.stored = save.marks.clone();
        self.marks.projected = save.marks.clone();
        self.enqueue(Command::SaveMarks(save));
    }
    pub(super) fn mark_paths(&mut self, paths: &[String], list: Option<&str>, on: bool) {
        let Some(s) = self.snapshot.as_mut() else {
            return;
        };
        let before = s.lists.selection.clone();
        for path in paths {
            if let Some(edits) = s.files.get(path) {
                for e in edits.iter().filter(|e| list.is_none_or(|id| id == e.owner)) {
                    replace(&mut s.lists.selection, e.key.clone(), on);
                }
            } else if self.selection.is_selected(path) != on {
                self.selection.toggle_path(path, false, paths);
            }
        }
        self.changed(before);
    }
    pub(super) fn mark_active(&mut self) {
        if let Some(s) = &self.snapshot
            && let Some(l) = s.lists.lists.iter().find(|l| l.id == s.lists.active_id)
        {
            self.mark_paths(&l.paths.clone(), Some(&l.id.clone()), true)
        }
    }
    pub(super) fn row_state(&self, path: &str, list: Option<&str>) -> CheckState {
        let Some(s) = &self.snapshot else {
            return CheckState::Unchecked;
        };
        let Some(edits) = s.files.get(path) else {
            return self.selection.state_for(path, false);
        };
        if self.selection.is_selected(path) {
            return CheckState::Checked;
        }
        let mut any = false;
        let mut all = true;
        for edit in edits.iter().filter(|e| list.is_none_or(|id| id == e.owner)) {
            let mark = s
                .lists
                .selection
                .included
                .iter()
                .find(|m| m.anchor == edit.key.anchor);
            any |= mark.is_some();
            all &= mark.is_some_and(|m| m.lines.is_empty());
        }
        if !any {
            CheckState::Unchecked
        } else if all {
            CheckState::Checked
        } else {
            CheckState::Partial
        }
    }
    pub(super) fn toggle_diff_item(&mut self, item: DiffItem) {
        let (index, line) = match item {
            DiffItem::HunkHeader { hunk_index } => (hunk_index, None),
            DiffItem::RawLine {
                hunk_index,
                raw_line_index,
            } => (hunk_index, Some(raw_line_index)),
        };
        let Some((path, hunks)) = self.selectable_hunks() else {
            return;
        };
        if !self.owned(path, index) {
            return;
        }
        let Some(h) = hunks.get(index) else { return };
        let Some(mut key) = self
            .snapshot
            .as_ref()
            .and_then(|s| s.files.get(path))
            .and_then(|v| v.get(index))
            .map(|e| e.key.clone())
        else {
            return;
        };
        let mut on = false;
        let mut full = true;
        for (i, l) in h
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind != RawLineKind::Context)
        {
            let checked = self.line_selected(path, index, i);
            if line.is_some() {
                if checked != (line == Some(i)) {
                    key.lines.push((
                        i as u64,
                        Fingerprint::signed_line(l.kind == RawLineKind::Added, &l.raw_bytes),
                    ));
                    on = true;
                } else {
                    full = false;
                }
            } else {
                on |= !checked;
            }
        }
        if full {
            key.lines.clear()
        }
        let marks = &mut self.snapshot.as_mut().unwrap().lists.selection;
        let before = marks.clone();
        replace(marks, key, on);
        self.changed(before);
    }
}
