#![deny(unsafe_code)]
use super::*;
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
    pub(super) fn toggle_diff_item(&mut self, item: DiffItem) {
        let Some((path, hunks)) = self.selectable_hunks() else {
            return;
        };
        let path = path.to_owned();
        let mut selected: BTreeMap<usize, BTreeSet<usize>> = hunks
            .iter()
            .map(|h| {
                (
                    h.hunk_index,
                    h.lines
                        .iter()
                        .enumerate()
                        .filter(|(i, l)| {
                            l.kind != RawLineKind::Context
                                && self.line_selected(&path, h.hunk_index, *i)
                        })
                        .map(|(i, _)| i)
                        .collect(),
                )
            })
            .collect();
        match item {
            DiffItem::HunkHeader { hunk_index } => {
                let Some(h) = hunks.iter().find(|h| h.hunk_index == hunk_index) else {
                    return;
                };
                let all: BTreeSet<_> = h
                    .lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.kind != RawLineKind::Context)
                    .map(|(i, _)| i)
                    .collect();
                let current = selected.entry(hunk_index).or_default();
                if *current == all {
                    current.clear();
                } else {
                    *current = all;
                }
            }
            DiffItem::RawLine {
                hunk_index,
                raw_line_index,
            } => {
                let current = selected.entry(hunk_index).or_default();
                if !current.remove(&raw_line_index) {
                    current.insert(raw_line_index);
                }
            }
        }
        self.selection.clear_hunks(&path);
        if self.selection.is_selected(&path) {
            self.selection.toggle_path(&path, false, &self.all_paths());
        }
        for (hunk_index, lines) in selected.into_iter().filter(|(_, ls)| !ls.is_empty()) {
            self.selection.select_hunk(
                &path,
                HunkSelection {
                    hunk_index,
                    lines: Some(
                        lines
                            .into_iter()
                            .map(|i| LineRange { start: i, end: i })
                            .collect(),
                    ),
                },
            );
        }
    }
}
