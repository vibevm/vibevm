#![deny(unsafe_code)]
use super::*;
use std::{collections::BTreeSet, sync::LazyLock};
use vibe_actions::{Keymap, Match};
use vibe_wt::git_client::RevertReceipt;

#[derive(Clone, Debug)]
pub enum DirDiffSource {
    Dirs {
        left_root: PathBuf,
        right_root: PathBuf,
        left_label: String,
        right_label: String,
        method: DirCompareMethod,
    },
    RevisionVsWorktree {
        worktree_root: PathBuf,
        rev: String,
        rev_label: String,
        rel_dir_prefix: Option<String>,
        include_untracked: bool,
    },
}
impl DirDiffSource {
    fn load(&self) -> vibe_wt::WtResult<Vec<DirDiffEntry>> {
        match self {
            Self::Dirs {
                left_root,
                right_root,
                method,
                ..
            } => compare_dirs_recursive(left_root, right_root, *method),
            Self::RevisionVsWorktree {
                worktree_root,
                rev,
                rel_dir_prefix,
                include_untracked,
                ..
            } => compare_dir_with_revision(
                worktree_root,
                rev,
                rel_dir_prefix.as_deref(),
                *include_untracked,
            ),
        }
    }
    fn copy(&self, rows: Vec<DirDiffEntry>, direction: SyncDirection, env: &WtEnv) -> Report {
        let (left, right) = match self {
            Self::Dirs {
                left_root,
                right_root,
                ..
            } => (SyncSource::Dir(left_root), right_root),
            Self::RevisionVsWorktree {
                worktree_root, rev, ..
            } => (SyncSource::Revision { worktree_root, rev }, worktree_root),
        };
        let mut report = Report::default();
        for row in rows {
            match sync_dir_diff_entry(left, right, &row, direction, env) {
                Ok(SyncOutcome::Created) => report.created += 1,
                Ok(SyncOutcome::Overwritten(receipt)) => report.receipts.push(receipt),
                Err(e) => {
                    report.failure = Some(format!("{}: {e}", row.rel_path));
                    break;
                }
            }
        }
        report
    }
}
#[derive(Default)]
pub(super) struct Report {
    pub created: usize,
    pub receipts: Vec<RevertReceipt>,
    failure: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirFilter {
    All,
    LeftOnly,
    RightOnly,
    Different,
    Equal,
}
impl From<DirEntryStatus> for DirFilter {
    fn from(s: DirEntryStatus) -> Self {
        match s {
            DirEntryStatus::LeftOnly => Self::LeftOnly,
            DirEntryStatus::RightOnly => Self::RightOnly,
            DirEntryStatus::Different => Self::Different,
            DirEntryStatus::Equal => Self::Equal,
        }
    }
}
#[derive(Debug)]
pub enum DirDiffAction {
    Continue,
    OpenFileDiff {
        entry: DirDiffEntry,
        source: DirDiffSource,
    },
    Close,
}
pub(super) enum Problem {
    ReadOnly,
    Load(String),
    Copy(String),
}
pub struct DirDiffModal {
    pub(super) source: DirDiffSource,
    pub(super) inspection_only: bool,
    pub(super) rows: Vec<DirDiffEntry>,
    pub(super) visible: Vec<usize>,
    pub(super) counts: [usize; 5],
    pub(super) marks: BTreeSet<usize>,
    pub(super) cursor: usize,
    pub(super) viewport: Rect,
    pub(super) filter: DirFilter,
    pub(super) query: String,
    pub(super) editing: bool,
    pub(super) loading: Job<Vec<DirDiffEntry>>,
    pub(super) copying: Job<Report>,
    pub(super) report: Report,
    pub(super) problem: Option<Problem>,
    #[cfg(test)]
    pub(super) env: Option<WtEnv>,
}
pub(super) static DEFAULTS: LazyLock<Keymap> =
    LazyLock::new(|| super::super::actions_catalog::WorkspaceActionBundle::build().keymap);
impl DirDiffModal {
    pub fn start(source: DirDiffSource) -> Self {
        let mut modal = Self {
            source,
            inspection_only: false,
            rows: vec![],
            visible: vec![],
            counts: [0; 5],
            marks: BTreeSet::new(),
            cursor: 0,
            viewport: Rect::default(),
            filter: DirFilter::All,
            query: String::new(),
            editing: false,
            loading: None,
            copying: None,
            report: Report::default(),
            problem: None,
            #[cfg(test)]
            env: None,
        };
        modal.reload();
        modal
    }
    fn reload(&mut self) {
        let source = self.source.clone();
        self.loading = spawn(move || source.load().map_err(|e| e.to_string()));
    }
    pub fn busy(&self) -> bool {
        self.loading.is_some() || self.copying.is_some()
    }
    #[cfg(test)]
    pub fn receipts(&self) -> &[RevertReceipt] {
        &self.report.receipts
    }
    pub fn poll(&mut self) -> bool {
        if let Some(result) = ready(&mut self.copying) {
            self.report = result.unwrap_or_else(|e| Report {
                failure: Some(e),
                ..Report::default()
            });
            self.problem = self.report.failure.take().map(Problem::Copy);
            self.reload();
            return true;
        }
        let Some(result) = ready(&mut self.loading) else {
            return false;
        };
        self.marks.clear();
        self.rows = result.unwrap_or_else(|e| {
            self.problem = Some(Problem::Load(e));
            vec![]
        });
        self.refresh();
        true
    }
    fn refresh(&mut self) {
        self.visible.clear();
        self.counts = [0; 5];
        let query = self.query.to_lowercase();
        for (i, row) in self.rows.iter().enumerate() {
            if !query.is_empty() && !row.rel_path.to_lowercase().contains(&query) {
                continue;
            }
            let category = DirFilter::from(row.status);
            self.counts[0] += 1;
            self.counts[category as usize] += 1;
            if self.filter == DirFilter::All || self.filter == category {
                self.visible.push(i);
            }
        }
        self.cursor = self.cursor.min(self.visible.len().saturating_sub(1));
    }
    fn copy(&mut self, direction: SyncDirection) {
        if self.inspection_only
            || direction == SyncDirection::RightToLeft
                && matches!(self.source, DirDiffSource::RevisionVsWorktree { .. })
        {
            self.problem = Some(Problem::ReadOnly);
            return;
        }
        let rows = if self.marks.is_empty() {
            let Some(&i) = self.visible.get(self.cursor) else {
                return;
            };
            vec![self.rows[i].clone()]
        } else {
            self.marks.iter().map(|&i| self.rows[i].clone()).collect()
        };
        let source = self.source.clone();
        #[cfg(test)]
        let env = self.env.clone();
        #[cfg(not(test))]
        let env: Option<WtEnv> = None;
        self.copying = spawn(move || {
            Ok(source.copy(rows, direction, &env.unwrap_or_else(WtEnv::from_process)))
        });
    }
    pub(super) fn offset(&self) -> usize {
        self.cursor
            .saturating_add(1)
            .saturating_sub(usize::from(self.viewport.height).max(1))
    }
    pub fn handle_mouse(&mut self, m: MouseEvent) {
        if self.busy()
            || self.problem.is_some()
            || !self.viewport.contains((m.column, m.row).into())
        {
            return;
        }
        let last = self.visible.len().saturating_sub(1);
        self.cursor = match m.kind {
            MouseEventKind::ScrollUp => self.cursor.saturating_sub(3),
            MouseEventKind::ScrollDown => (self.cursor + 3).min(last),
            MouseEventKind::Down(MouseButton::Left) => {
                let i = self.offset() + usize::from(m.row - self.viewport.y);
                if i <= last { i } else { self.cursor }
            }
            _ => self.cursor,
        };
    }
    pub fn handle_key(&mut self, k: KeyEvent) -> DirDiffAction {
        self.handle_key_with_map(k, &DEFAULTS)
    }
    pub fn handle_key_with_map(&mut self, mut k: KeyEvent, map: &Keymap) -> DirDiffAction {
        use DirDiffAction::*;
        if k.kind == KeyEventKind::Release {
            return Continue;
        }
        if self.problem.is_some() {
            if matches!(k.code, KeyCode::Esc | KeyCode::Enter) {
                self.problem = None;
            }
            return Continue;
        }
        if self.editing {
            match k.code {
                KeyCode::Enter => self.editing = false,
                KeyCode::Esc => {
                    self.query.clear();
                    self.editing = false;
                }
                _ => {
                    input(k, &mut self.query);
                }
            }
            self.cursor = 0;
            self.refresh();
            return Continue;
        }
        let repeat = k.kind == KeyEventKind::Repeat;
        k.kind = KeyEventKind::Press;
        if matches!(k.code, KeyCode::Char('>' | '<')) {
            k.modifiers.remove(KeyModifiers::SHIFT);
        }
        let Some(key) = keymap_bridge::event_to_key(&Event::Key(k)) else {
            return Continue;
        };
        // The global quit aliases close only the focused overlay.
        let Match::Found(addr, _) = map.resolve(&[key], |a| {
            a.group() == "vibe.files.compare" || (a.group() == "core" && a.name() == "quit")
        }) else {
            return Continue;
        };
        let id = addr.name();
        if matches!(id, "close" | "quit") && self.copying.is_none() {
            return Close;
        }
        if self.busy() {
            return Continue;
        }
        let page = usize::from(self.viewport.height).max(1);
        let last = self.visible.len().saturating_sub(1);
        match id {
            "first" => self.cursor = 0,
            "last" => self.cursor = last,
            "up" => self.cursor = self.cursor.saturating_sub(1),
            "down" => self.cursor = (self.cursor + 1).min(last),
            "page.up" => self.cursor = self.cursor.saturating_sub(page),
            "page.down" => self.cursor = (self.cursor + page).min(last),
            _ if repeat => {}
            "open.diff" => {
                if let Some(&i) = self.visible.get(self.cursor) {
                    return OpenFileDiff {
                        entry: self.rows[i].clone(),
                        source: self.source.clone(),
                    };
                }
            }
            "mark" => {
                if let Some(&i) = self.visible.get(self.cursor) {
                    if !self.marks.insert(i) {
                        self.marks.remove(&i);
                    }
                }
            }
            "copy.left" => self.copy(SyncDirection::RightToLeft),
            "copy.right" | "sync" => self.copy(SyncDirection::LeftToRight),
            "method.cycle" => {
                if let DirDiffSource::Dirs { method, .. } = &mut self.source {
                    use DirCompareMethod::*;
                    *method = match method {
                        Quick => SizeOnly,
                        SizeOnly => ThoroughSha256,
                        ThoroughSha256 => Quick,
                    };
                    self.reload();
                }
            }
            "filter.text" => self.editing = true,
            _ => {
                self.filter = match id {
                    "filter.all" => DirFilter::All,
                    "filter.left" => DirFilter::LeftOnly,
                    "filter.right" => DirFilter::RightOnly,
                    "filter.diff" => DirFilter::Different,
                    "filter.equal" => DirFilter::Equal,
                    _ => return Continue,
                };
                self.cursor = 0;
                self.refresh();
            }
        }
        Continue
    }
}
