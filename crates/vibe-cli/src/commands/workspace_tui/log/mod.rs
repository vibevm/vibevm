#![deny(unsafe_code)]
//! Cached history and UI-side streaming reducer.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod bindings;
mod cache;
mod details_render;
mod diff_modal;
use diff_modal::ComparisonKind;
pub(crate) mod graph;
mod history_ops;
mod input;
pub(super) mod live_keys;
mod modals;
mod modals_menu;
pub(super) mod rebase_modal;
mod remote_modal;
mod render;
#[cfg(test)]
mod tests_graph;
#[cfg(test)]
mod tests_screen;
#[cfg(test)]
mod tests_w5b;
#[cfg(test)]
mod tests_w6a_polish;
mod worker;
use super::{Theme, UiLang, branch_tree::*};
use crate::commands::tree::tui::ui::system;
mod fetch;
mod modals_m1;
use graph::*;
use modals::Overlay;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
pub(crate) use render::LogLayoutMode;
use std::{
    cell::Cell,
    collections::{BTreeMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use vibe_wt::git_client::{CommitDetails, LogCommitRow, LogFilter, LogRefKind, LogRefsSnapshot};
use worker::{Job, LogWorker, RemoteReply, Reply, Request};

pub(crate) enum LogAction {
    Handled,
    Edit(PathBuf, Option<usize>),
    OpenCommit,
    OpenInFiles(PathBuf),
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Pane {
    Branches,
    #[default]
    Table,
    Details,
}
#[derive(Default, Clone, Copy)]
struct Geometry {
    width: u16,
    height: u16,
    rows: Rect,
    start: usize,
    table_height: usize,
    details_height: usize,
    details_rows: usize,
}
struct Lanes(GraphLayouter);
impl Default for Lanes {
    fn default() -> Self {
        Self(GraphLayouter::new())
    }
}
#[derive(Default)]
pub(crate) struct LogScreenState {
    pub(crate) comparison: super::compare_ui::Comparison,
    keys: super::log::live_keys::LiveKeys,
    root: Option<PathBuf>,
    worker: Option<LogWorker>,
    ctrl_shift_k: bool,
    open_commit: bool,
    remote_op_id: u64,
    remote_root: Option<PathBuf>,
    remote_cancel: Arc<AtomicBool>,
    remote_busy: bool,
    remote_fetch: bool,
    remote_name: Option<String>,
    diff_rows: std::cell::Cell<usize>,
    last_remote_error_output: Option<String>,
    query_gen: u64,
    cancel: Arc<AtomicBool>,
    pending_query: Option<Job>,
    streaming: bool,
    pub now_epoch_secs: i64,
    filter: LogFilter,
    refs_rev: u64,
    render_cache: std::cell::RefCell<cache::LogRenderCache>,
    refs: Option<LogRefsSnapshot>,
    branch_tree_model: Option<BranchTreeModel>,
    collapsed: HashSet<String>,
    branches_open: Option<bool>,
    branch: usize,
    commits: Vec<LogCommitRow>,
    lanes: Lanes,
    graph_rows: Vec<GraphRow>,
    cursor: usize,
    marks: Vec<String>,
    details_pending: Option<(String, Instant)>,
    details_cache: VecDeque<CommitDetails>,
    file: usize,
    scroll: usize,
    focus: Pane,
    editor_epoch: u64,
    rebase_step_subjects: BTreeMap<String, String>,
    rebase_place_badge: Option<String>,
    rebase_state: Option<vibe_wt::replay_core::InteractiveRebaseState>,
    overlay: Option<Overlay>,
    diff: Option<Box<diff_modal::LogDiff>>,
    notice: Option<(String, String)>,
    geometry: Cell<Geometry>,
}
fn short(oid: &str) -> &str {
    oid.get(..7).unwrap_or(oid)
}
impl Drop for LogScreenState {
    fn drop(&mut self) {
        self.invalidate_remote();
        self.cancel.store(true, Ordering::Release);
    }
}
impl LogScreenState {
    pub(crate) fn jump_blame(&mut self, root: PathBuf, oid: String) {
        self.activate(root);
        self.enqueue(Request::JumpRef(oid));
    }
    pub(crate) fn set_ctrl_shift_k(&mut self, confirmed: bool) {
        self.ctrl_shift_k = confirmed;
    }
    pub(crate) fn take_open_commit(&mut self) -> bool {
        std::mem::take(&mut self.open_commit)
    }
    fn invalidate_remote(&mut self) {
        self.last_remote_error_output = None;
        self.remote_cancel.store(true, Ordering::Release);
        self.remote_op_id += 1;
        self.remote_busy = false;
        self.remote_root = None;
        self.open_commit = false;
    }
    pub(crate) fn captures(&self) -> bool {
        self.diff.is_some() || self.comparison.active() || self.overlay.is_some()
    }
    pub(crate) fn worktree_root(&self) -> Option<&Path> {
        self.root.as_deref()
    }
    pub(crate) fn activate(&mut self, root: PathBuf) {
        if self.root.as_ref() != Some(&root) {
            self.filter = LogFilter::default();
            self.collapsed.clear();
            self.branch = 0;
            self.focus = Pane::Table;
        }
        if self.root.as_ref() != Some(&root) {
            self.invalidate_remote();
        }
        self.root = Some(root);
        self.reload();
    }
    pub(crate) fn save_filter(&self) -> String {
        let f = &self.filter;
        serde_json::to_string(&(
            &f.branches,
            f.only_my_family,
            &f.author,
            &f.since,
            &f.until,
            &f.grep,
            &f.paths,
            f.max_count,
        ))
        .unwrap_or_default()
    }
    pub(crate) fn restore(&mut self, root: PathBuf, saved: &str) {
        if self.root.as_ref() == Some(&root) && self.save_filter() == saved {
            return;
        }
        if let Ok((branches, only_my_family, author, since, until, grep, paths, max_count)) =
            serde_json::from_str(saved)
        {
            self.filter = LogFilter {
                branches,
                only_my_family,
                author,
                since,
                until,
                grep,
                paths,
                max_count,
            };
        }
        if self.root.as_ref() != Some(&root) {
            self.invalidate_remote();
        }
        self.root = Some(root);
        self.reload();
    }
    fn update_clock(&mut self) {
        self.now_epoch_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
    }
    fn reset(&mut self, root: PathBuf) {
        self.update_clock();
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::default();
        self.query_gen += 1;
        self.root = Some(root);
        self.pending_query = None;
        self.details_pending = None;
        self.commits.clear();
        self.graph_rows.clear();
        self.lanes.0.clear();
        self.details_cache.clear();
        self.install_refs(None);
        self.rebase_state = None;
        self.rebase_step_subjects.clear();
        self.rebase_place_badge = None;
        self.branch_tree_model = None;
        self.marks.clear();
        self.cursor = 0;
        self.file = 0;
        self.scroll = 0;
        self.overlay = None;
        self.diff = None;
        self.notice = None;
        self.streaming = true;
        let mut g = self.geometry.get();
        g.rows = Rect::default();
        self.geometry.set(g);
    }
    fn reload(&mut self) {
        if let Some(root) = self.root.clone() {
            self.reset(root);
            self.enqueue(Request::Query(self.filter.clone()));
        }
    }
    fn say(&mut self, en: &str, ru: &str) {
        self.notice = Some((en.into(), ru.into()));
    }
    fn enqueue(&mut self, request: Request) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.worker.is_none() {
            self.worker = LogWorker::start().ok();
        }
        let remote_op_id = if request.is_remote() {
            if self.remote_busy {
                return self.say("Remote busy", "Сетевая операция уже запущена");
            }
            self.remote_op_id += 1;
            self.remote_cancel = Arc::default();
            Some(self.remote_op_id)
        } else {
            None
        };
        if remote_op_id.is_some() {
            self.remote_fetch = matches!(request, Request::Fetch);
            self.remote_name = None;
        }
        let job = Job {
            remote_op_id,
            generation: self.query_gen,
            cancel: if remote_op_id.is_some() {
                self.remote_cancel.clone()
            } else {
                self.cancel.clone()
            },
            root,
            request,
        };
        self.send(job);
    }
    fn remote_progress(&self, l: UiLang) -> String {
        if self.remote_fetch {
            if let Some(n) = &self.remote_name {
                return l
                    .tr(
                        &format!("Fetching from {n}…"),
                        &format!("Получение из {n}…"),
                    )
                    .into();
            }
            return l.tr("Fetching…", "Получение…").into();
        }
        l.tr("Remote operation in progress", "Сетевая операция…")
            .into()
    }
    fn send(&mut self, job: Job) {
        use std::sync::mpsc::TrySendError;
        let remote = job.remote_op_id.is_some();
        match self.worker.as_ref().map(|w| w.tx.try_send(job)) {
            Some(Ok(())) if remote => {
                self.remote_busy = true;
                self.remote_root = self.root.clone();
                self.notice = None;
            }
            Some(Ok(())) => {}
            Some(Err(TrySendError::Full(job))) => match job.request {
                Request::Query(_) => self.pending_query = Some(job),
                Request::LoadDetails(oid) => self.details_pending = Some((oid, Instant::now())),
                _ => self.say("Busy; retry", "Занято, повторите"),
            },
            _ => {
                self.streaming = false;
                self.say("Worker unavailable", "Не удалось запустить обработчик");
            }
        }
    }
    pub(crate) fn poll(&mut self) -> bool {
        if let Some(job) = self.pending_query.take() {
            self.send(job);
        }
        let old = self.now_epoch_secs;
        self.update_clock();
        let mut changed = self.comparison.poll() || old / 60 != self.now_epoch_secs / 60;
        changed |= self.diff.as_mut().is_some_and(|d| d.poll());
        for _ in 0..8 {
            let Some((generation, r)) = self.worker.as_ref().and_then(|w| w.rx.try_recv().ok())
            else {
                break;
            };
            self.accept(generation, r);
            changed = true;
        }
        if self
            .details_pending
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= Duration::from_millis(80))
            && let Some((oid, _)) = self.details_pending.take()
            && !self.details_cache.iter().any(|d| d.oid == oid)
        {
            self.enqueue(Request::LoadDetails(oid));
            changed = true;
        }
        changed
    }
    fn accept(&mut self, generation: u64, reply: Reply) {
        match reply {
            Reply::Remote {
                op_id,
                root,
                result,
            } => {
                if op_id != self.remote_op_id || Some(&root) != self.remote_root.as_ref() {
                    return;
                }
                self.remote_busy = false;
                self.remote_root = None;
                self.last_remote_error_output = None;
                match result {
                    RemoteReply::Fetching(name) => {
                        self.remote_busy = true;
                        self.remote_root = Some(root);
                        self.remote_name = Some(name);
                    }
                    RemoteReply::Cancelled if self.remote_fetch && self.remote_name.is_some() => {
                        let n = self.remote_name.as_deref().unwrap();
                        self.say(
                            &format!("Fetch from {n} cancelled"),
                            &format!("Получение из {n} отменено"),
                        )
                    }
                    RemoteReply::Cancelled => {
                        self.say("Remote operation cancelled", "Сетевая операция отменена")
                    }
                    RemoteReply::Error(en, ru, details) => {
                        self.last_remote_error_output = Some(details);
                        self.notice = Some((en, ru));
                    }
                    RemoteReply::PushPreview(p, lost) => {
                        self.notice = None;
                        self.overlay = Some(Overlay::PushPreview(if lost.is_empty() {
                            remote_modal::PushModalState::new(p)
                        } else {
                            remote_modal::PushModalState::with_remote_ahead(p, lost)
                        }));
                    }
                    RemoteReply::PullConflict(en, ru) => {
                        self.open_commit = true;
                        self.reload();
                        self.notice = Some((en, ru));
                    }
                    RemoteReply::Done(en, ru) => {
                        self.reload();
                        self.notice = Some((en, ru));
                    }
                }
            }
            _ if generation != self.query_gen => return,
            Reply::RebaseState(s, subjects, badge) => {
                self.rebase_state = s;
                self.rebase_step_subjects = subjects;
                self.rebase_place_badge = badge;
            }
            Reply::Danger(m) => {
                if match (&m.op, &self.overlay) {
                    (
                        history_ops::Rewrite::Start(_, _, rev),
                        Some(Overlay::RebaseEditor(editor)),
                    ) => editor.preview_rev == *rev,
                    (history_ops::Rewrite::Start(..), _) => false,
                    (_, other) => other.is_none(),
                } {
                    self.overlay = Some(Overlay::HistoryDanger(m));
                }
            }
            Reply::Message(op, msg) => {
                if self.overlay.is_none() {
                    self.overlay = Some(Overlay::RewordInput(op, msg));
                }
            }
            Reply::Editor(mut m) => {
                if self.overlay.is_none() {
                    self.editor_epoch += 1;
                    m.preview_rev = self.editor_epoch << 32;
                    self.enqueue(m.preview());
                    self.overlay = Some(Overlay::RebaseEditor(m));
                }
            }
            Reply::RebasePreview {
                preview_rev,
                preview,
            } => {
                if let Some(Overlay::RebaseEditor(m)) = &mut self.overlay
                    && preview_rev == m.preview_rev
                {
                    m.error = preview.is_none();
                    m.cached_preview = preview;
                }
            }
            Reply::Refs(refs) => {
                let items = refs
                    .by_oid
                    .values()
                    .flatten()
                    .filter_map(|r| {
                        let (group, glyph_ascii, glyph_unicode) = match r.kind {
                            LogRefKind::Head => return None,
                            LogRefKind::LocalBranch => (BranchTreeGroup::Local, "-", "●"),
                            LogRefKind::RemoteBranch => (BranchTreeGroup::Remote, ">", "→"),
                            LogRefKind::Tag => (BranchTreeGroup::Tags, "#", "◇"),
                        };
                        Some(BranchTreeItem {
                            id: r.ref_name.clone(),
                            group,
                            label: r.short_name.clone(),
                            badge: r.place_badge.clone(),
                            delta: None,
                            where_label: short(&r.target_oid).into(),
                            glyph_ascii,
                            glyph_unicode,
                            needs_alignment: false,
                        })
                    })
                    .collect();
                self.branch_tree_model = Some(BranchTreeModel::from_items(items));
                self.install_refs(Some(refs));
                self.branch = self
                    .branch
                    .min(self.rows(UiLang::En).len().saturating_sub(1));
            }
            Reply::Batch(batch) => {
                let start = self.commits.is_empty();
                let inputs: Vec<_> = batch
                    .iter()
                    .map(|c| GraphCommitInput {
                        oid: c.oid.clone(),
                        parents: c.parents.clone(),
                    })
                    .collect();
                self.graph_rows.extend(self.lanes.0.push_batch(&inputs));
                self.commits.extend(batch);
                if start {
                    self.select(0);
                }
            }
            Reply::Done => self.streaming = false,
            Reply::Details(d) => self.cache(d),
            Reply::Jump(oid) => {
                if let Some(index) = self.commits.iter().position(|c| c.oid == oid) {
                    self.select(index);
                    self.focus = Pane::Table;
                    self.show_table();
                } else {
                    self.say(
                        "Commit filtered out or not loaded",
                        "Коммит отфильтрован или не загружен",
                    );
                }
            }
            Reply::Preview(id, summary) => {
                if self.overlay.is_none() {
                    self.overlay = Some(Overlay::UndoConfirm(id, summary, false));
                }
            }
            Reply::Changed(en, ru) => {
                self.reload();
                self.notice = Some((en, ru));
            }
            Reply::Error(en, ru) => self.say(en, ru),
        }
    }
    fn oid(&self) -> Option<&str> {
        self.commits.get(self.cursor).map(|c| c.oid.as_str())
    }
    fn details(&self) -> Option<&CommitDetails> {
        let oid = self.oid()?;
        self.details_cache.iter().find(|d| d.oid == oid)
    }
    fn cache(&mut self, d: CommitDetails) {
        self.details_cache.retain(|c| c.oid != d.oid);
        self.details_cache.push_front(d);
        self.details_cache.truncate(64);
    }
    fn select(&mut self, i: usize) {
        self.cursor = i;
        self.file = 0;
        self.scroll = 0;
        self.details_pending = None;
        if let Some(oid) = self.oid().map(str::to_owned) {
            if let Some(i) = self.details_cache.iter().position(|c| c.oid == oid) {
                if let Some(d) = self.details_cache.remove(i) {
                    self.details_cache.push_front(d);
                }
            } else {
                self.details_pending = Some((oid, Instant::now()));
            }
        }
    }
    fn open(&self, width: u16) -> bool {
        self.branches_open.unwrap_or(width >= 128)
    }
}
#[cfg(test)]
mod tests_w6b_remote;
#[cfg(test)]
mod tests_w6c_closing;

#[cfg(test)]
pub(super) fn draw_sample_history_danger(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    let report = vibe_wt::replay_core::RewriteSafetyReport {
        current_branch: Some("topic".into()),
        head_oid: "1".repeat(40),
        affected_oids: vec!["a".repeat(40), "b".repeat(40)],
        sibling_conflict: None,
        child_branches: vec![vibe_wt::replay_core::AffectedChildBranch {
            branch: "refs/heads/feat/auth-ui".into(),
            place_badge: Some("wt2".into()),
            worktree_path: None,
        }],
        pushed_refs: vec!["refs/remotes/origin/feat/auth".into()],
        needs_force_push: true,
    };
    let m = history_ops::HistoryDangerModal::new(
        history_ops::Rewrite::Reset("abc1234".into()),
        Some(report),
        None,
    );
    Overlay::HistoryDanger(m).draw(area, buf, theme, lang, &LogScreenState::default());
}

#[cfg(test)]
mod tests_w1_captures;
