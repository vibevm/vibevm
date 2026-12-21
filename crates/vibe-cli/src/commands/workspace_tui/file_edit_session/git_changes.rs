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

use crate::commands::tree::tui::{
    theme::Theme,
    ui::editor::right_margin::{MarginMarker, MarkKind},
};
#[derive(Debug, Clone)]
pub(crate) struct ChangeNavTarget {
    pub line: usize,
    pub kind: ChangeKind,
    pub staged: bool,
    pub summary: String,
}
#[derive(Default)]
pub(crate) struct LiveGitChanges {
    pub(super) hits: std::cell::RefCell<Vec<(usize, u16, u16, Option<u16>)>>,
    pub(super) checks: BTreeMap<usize, bool>,
    pub(super) indexable: bool,
    pub(super) selection: Option<vibe_wt::git_client::Selection>,
    raw: Option<Arc<FileChanges>>,
    live_targets: Option<Vec<ChangeNavTarget>>,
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
        let mut changes = Self::from_file_changes(&fc, wide_ambiguous);
        if fc.mode == CommitMode::Changelists {
            changes.selection = vibe_wt::git_client::ChangelistStore::new(repo.git_common_dir)
                .read_place(&place)
                .ok()
                .filter(|p| p.revision == fc.revision.store_revision)
                .map(|p| p.selection);
        }
        changes.is_available().then_some(changes)
    }

    pub(crate) fn from_file_changes(fc: &FileChanges, wide_ambiguous: bool) -> Self {
        let mut result = Self::default();
        result.raw = Some(Arc::new(fc.clone()));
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
    pub(super) fn project(
        disk: Option<&Self>,
        map: &crate::commands::tree::tui::ui::editor::LineMap,
        matching: &BTreeMap<usize, usize>,
        wide: bool,
    ) -> Self {
        use crate::commands::tree::tui::ui::editor::LineMapHunkKind as H;
        let mut result = Self {
            raw: disk.and_then(|d| d.raw.clone()),
            wide_ambiguous: wide,
            ..Default::default()
        };
        let mut targets = Vec::new();
        for h in &map.hunks {
            let (kind, glyph) = match h.kind {
                H::Added => (ChangeKind::Added, "+"),
                H::Modified => (ChangeKind::Modified, "~"),
                H::DeletedBetween => (ChangeKind::DeletedBetween, "_"),
                H::WhitespaceOnly => (ChangeKind::WhitespaceOnly, "."),
            };
            let start = h
                .new_lines
                .start
                .saturating_sub(usize::from(h.new_lines.is_empty()));
            let count = h.new_lines.len().max(1);
            let mut staged = 0;
            for line in start..start + count {
                let m = matching
                    .get(&line)
                    .and_then(|i| disk?.marks.get(i))
                    .filter(|m| (m.kind == ChangeKind::DeletedBetween) == h.new_lines.is_empty());
                let stage = m.map_or(ChangeStage::Unstaged, |m| m.stage);
                staged += usize::from(stage == ChangeStage::Staged);
                result.marks.insert(
                    line,
                    Arc::new(LineChangeMark {
                        kind,
                        stage,
                        changelist: m.and_then(|m| m.changelist.clone()),
                    }),
                );
            }
            let stage = if staged == count {
                "staged"
            } else if staged == 0 {
                "unstaged"
            } else {
                "partial"
            };
            targets.push(ChangeNavTarget {
                line: start,
                kind,
                staged: staged == count,
                summary: format!("{}  {glyph}  {stage}", start + 1),
            });
        }
        result.live_targets = Some(targets);
        result
    }
    pub(super) fn marked_lines(&self) -> impl Iterator<Item = usize> + '_ {
        self.marks.keys().copied()
    }
    pub(crate) fn file_changes(&self) -> Option<&FileChanges> {
        self.raw.as_deref()
    }
    pub(crate) fn is_available(&self) -> bool {
        self.raw.as_ref().is_some_and(|fc| {
            matches!(
                fc.availability,
                ChangeAvailability::Clean
                    | ChangeAvailability::Tracked
                    | ChangeAvailability::UntrackedWholeFile
            )
        })
    }
    pub(crate) fn hunk_targets(&self) -> Vec<ChangeNavTarget> {
        if let Some(t) = &self.live_targets {
            return t.clone();
        }
        let Some(fc) = self.file_changes() else {
            return vec![];
        };
        if !self.has_marks() {
            return vec![];
        }
        let mut targets: Vec<_> = fc
            .hunks
            .iter()
            .map(|h| {
                let (kind, glyph, line) = match h.kind {
                    git::ChangeKind::Added => (ChangeKind::Added, "+", h.disk.start),
                    git::ChangeKind::Modified => (ChangeKind::Modified, "~", h.disk.start),
                    git::ChangeKind::DeletedBetween => (
                        ChangeKind::DeletedBetween,
                        "_",
                        h.disk.start.saturating_sub(1),
                    ),
                };
                let staged = h.stage == git::ChangeStage::Staged;
                let stage = match h.stage {
                    git::ChangeStage::Staged => "staged",
                    git::ChangeStage::Partial => "partial",
                    git::ChangeStage::Unstaged => "unstaged",
                };
                ChangeNavTarget {
                    line,
                    kind,
                    staged,
                    summary: format!("{}  {glyph}  {stage}", line + 1),
                }
            })
            .collect();
        targets.sort_by_key(|t| t.line);
        targets
    }
    pub(super) fn nav_label(
        &self,
        target: &ChangeNavTarget,
        text: &str,
        width: usize,
        cols: usize,
        t: &Theme,
        lang: crate::commands::tg_i18n::UiLang,
    ) -> String {
        use crate::commands::tree::tui::ui::editor_chrome::change_lane::paint_cell;
        use ratatui_core::{buffer::Buffer, layout::Rect};
        use unicode_segmentation::UnicodeSegmentation;
        use unicode_width::UnicodeWidthStr;
        let mut cell = Buffer::empty(Rect::new(0, 0, 1, 1));
        let mark = LineChangeMark {
            kind: target.kind,
            stage: if target.staged {
                ChangeStage::Staged
            } else {
                ChangeStage::Unstaged
            },
            changelist: self
                .marks
                .get(&target.line)
                .and_then(|m| m.changelist.clone()),
        };
        paint_cell(&mut cell, 0, 0, &mark, t, self.wide_ambiguous);
        let glyph = cell[(0, 0)].symbol();
        let stage = if target.staged {
            lang.tr("staged", "в индексе")
        } else if target.summary.ends_with("partial") {
            lang.tr("partial", "частично")
        } else {
            lang.tr("unstaged", "вне индекса")
        };
        let mut label = format!("{:>width$}  {glyph}  ", target.line + 1);
        let mut remaining = cols.saturating_sub(label.width() + stage.width() + 3);
        for g in text.trim().graphemes(true) {
            let g = if g.chars().any(char::is_control) {
                " "
            } else {
                g
            };
            if g.width() > remaining {
                break;
            }
            remaining -= g.width();
            label.push_str(g);
        }
        format!("{label} · {stage}")
    }
    pub(crate) fn next_change_line(&self, current_line: usize, forward: bool) -> Option<usize> {
        let targets = self.hunk_targets();
        let chosen = if forward {
            targets
                .iter()
                .find(|t| t.line > current_line)
                .or(targets.first())
        } else {
            targets
                .iter()
                .rev()
                .find(|t| t.line < current_line)
                .or(targets.last())
        };
        chosen.map(|t| t.line)
    }
    pub(crate) fn overview_markers(&self) -> Vec<MarginMarker> {
        self.marks
            .keys()
            .map(|&line| MarginMarker::new(line, Theme::CHANGE_OVERVIEW_ROLE, MarkKind::Change))
            .collect()
    }
    pub(crate) fn has_marks(&self) -> bool {
        !self.marks.is_empty()
    }
    pub(crate) fn set_wide_ambiguous(&mut self, wide: bool) {
        self.wide_ambiguous = wide;
    }
}
impl ChangeProvider for LiveGitChanges {
    fn register_mark(&self, line: usize, x: u16, y: u16, checkbox: Option<u16>) {
        self.hits.borrow_mut().push((line, x, y, checkbox));
    }
    fn checkbox(&self, line: usize) -> Option<bool> {
        self.checks.get(&line).copied()
    }
    fn selection_in_change(&self, line: usize) -> bool {
        self.checkbox(line) == Some(true)
    }
    fn review_state(
        &self,
    ) -> crate::commands::tree::tui::ui::editor_chrome::change_lane::ReviewState {
        crate::commands::tree::tui::ui::editor_chrome::change_lane::ReviewState {
            has_changes: self.has_marks(),
            indexable: self.indexable,
            changelists: self
                .file_changes()
                .is_some_and(|f| f.mode == CommitMode::Changelists),
        }
    }
    fn wide_ambiguous(&self) -> bool {
        self.wide_ambiguous
    }
    fn line_change(&self, line: usize) -> Option<LineChangeMark> {
        self.marks.get(&line).map(|mark| (**mark).clone())
    }
}
