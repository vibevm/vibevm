//! Commit controller: inspection and mutations run on one bounded background worker.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod diff_render;
mod input;
mod render;
#[cfg(test)]
mod tests;
#[cfg(test)]
#[rustfmt::skip]
mod tests_w2;
use super::shell_dispatch::commit_jobs::*;
use crate::commands::tg_i18n::UiLang;
use crate::commands::tree::tui::theme::{Theme, Tier};
pub(crate) use input::CommitAction;
use input::CommitMessageBuf;
use ratatui_core::text::Line;
use render::{Row, clean_text};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
};
use vibe_wt::git_client::{
    ChangeKind, DEFAULT_CHANGELIST_ID, DiffView, PlaceChangelists, RemoteAheadBehind, RepoSnapshot,
    SelectionSet, SelectiveCommitReport,
};
use vibe_wt::shelf::ShelfManifest;
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitFocus {
    #[default]
    Tree,
    Diff,
    Message,
    Buttons,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitGrouping {
    #[default]
    Directory,
    Flat,
    Module,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitDiffMode {
    #[default]
    Unified,
    SideBySide,
}
enum Overlay {
    History(usize),
    Filter,
    New(String),
    Rename(String, String),
    Move(usize, String),
    Menu(usize),
    Properties(String),
}
#[derive(Default)]
pub(crate) struct CommitScreenState {
    root: Option<PathBuf>,
    snapshot: Option<Snapshot>,
    focus: CommitFocus,
    grouping: CommitGrouping,
    message: CommitMessageBuf,
    selection: SelectionSet,
    collapsed: BTreeSet<String>,
    cursor: usize,
    pub(crate) filter: String,
    overlay: Option<Overlay>,
    diff: Option<DiffView>,
    diff_path: Option<String>,
    reveal_secrets: bool,
    diff_scroll: u16,
    diff_mode: CommitDiffMode,
    diff_width: std::cell::Cell<u16>,
    session_messages: Vec<String>,
    submitted_message: Option<String>,
    notice: Option<String>,
    worker: Option<CommitWorker>,
    pending: Option<Job>,
    generation: u64,
    cancel: Arc<AtomicBool>,
    busy: bool,
}
impl Drop for CommitScreenState {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
impl CommitScreenState {
    pub(super) fn context_line(&self, width: u16, theme: &Theme, lang: UiLang) -> String {
        let Some(s) = &self.snapshot else {
            return lang.tr("Loading…", "Загрузка…").into();
        };
        let ascii = theme.tier() == Tier::T0;
        let base = format!(
            "{} : {}",
            clean_text(s.context_place_label()),
            clean_text(s.repo.branch.as_deref().unwrap_or("HEAD"))
        );
        let (mut full, mut short) = (base.clone(), base);
        if let Some(target) = &s.merge_target {
            let target = clean_text(target.strip_prefix("refs/heads/").unwrap_or(target));
            full += &format!(" · {} {target}", lang.tr("into", "в"));
            short += &format!(" {} {target}", if ascii { "->" } else { "→" });
            if let Some((a, b)) = s.target_counts {
                full += &format!(
                    ": {a} {}, {b} {}",
                    lang.tr("ahead", "впереди"),
                    lang.tr("behind", "позади")
                );
                short += &if ascii {
                    format!(" +{a} -{b}")
                } else {
                    format!(" ↑{a} ↓{b}")
                };
            }
        }
        if let Some(r) = &s.remote {
            let remote = r
                .tracking_ref
                .strip_prefix("refs/remotes/")
                .unwrap_or(&r.tracking_ref)
                .split('/')
                .next()
                .unwrap_or("origin");
            full += &format!(
                " · {}: {} {}, {} {}",
                clean_text(remote),
                r.ahead,
                lang.tr("to push", "к отправке"),
                r.behind,
                lang.tr("to pull", "к получению")
            );
            short += &if ascii {
                format!(" remote +{} -{}", r.ahead, r.behind)
            } else {
                format!(" ☁ ↑{} ↓{}", r.ahead, r.behind)
            };
        }
        if Line::raw(&full).width() <= width as usize {
            full
        } else {
            short
        }
    }

    pub(crate) fn diff_mode(&self) -> CommitDiffMode {
        self.diff_mode
    }
    fn history(&self) -> Vec<String> {
        let mut messages = self.session_messages.clone();
        if let Some(s) = &self.snapshot {
            for message in &s.recent_messages {
                if !messages.contains(message) {
                    messages.push(message.clone());
                }
            }
        }
        messages
    }
    pub(crate) fn worktree_root(&self) -> Option<&Path> {
        self.root.as_deref()
    }
    pub(crate) fn focus_message(&mut self) {
        self.focus = CommitFocus::Message;
    }
    pub(crate) fn ctrl_z_hint(&self, lang: UiLang) -> &'static str {
        if self.focus == CommitFocus::Message {
            lang.tr("Ctrl+Z: Undo typing", "Ctrl+Z: Отменить ввод")
        } else {
            lang.tr("Ctrl+Z: Undo last operation", "Ctrl+Z: Отменить операцию")
        }
    }
    pub(crate) fn activate(&mut self, root: PathBuf) {
        if self.busy {
            return;
        }
        if self.root.as_ref() != Some(&root) {
            self.snapshot = None;
            self.message = Default::default();
            self.selection.clear_all();
            self.filter.clear();
            self.collapsed = ["untracked".into(), "shelves".into()].into();
            self.cursor = 0;
            self.overlay = None;
            self.focus = CommitFocus::Tree;
        }
        self.root = Some(root);
        self.diff = None;
        self.diff_path = None;
        self.reveal_secrets = false;
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.generation = self.generation.wrapping_add(1);
        self.enqueue(Command::LoadSnapshot);
    }
    fn enqueue(&mut self, command: Command) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.worker.is_none() {
            match CommitWorker::start() {
                Ok(worker) => self.worker = Some(worker),
                Err(e) => {
                    self.notice = Some(e.to_string());
                    self.busy = false;
                    return;
                }
            }
        }
        self.pending = Some(Job {
            generation: self.generation,
            worktree_root: root,
            cancel: self.cancel.clone(),
            command,
        });
        self.flush();
    }
    fn flush(&mut self) {
        if let (Some(worker), Some(job)) = (&self.worker, self.pending.take()) {
            match worker.tx.try_send(job) {
                Err(TrySendError::Full(job)) => self.pending = Some(job),
                Err(TrySendError::Disconnected(_)) => {
                    self.busy = false;
                    self.notice = Some("Worker disconnected".into());
                }
                Ok(()) => {}
            }
        }
    }
    pub(crate) fn poll(&mut self) -> bool {
        self.flush();
        let reply = self
            .worker
            .as_ref()
            .and_then(|w| w.rx.try_lock().ok()?.try_recv().ok());
        let Some(reply) = reply else {
            return false;
        };
        if reply.mutation {
            self.busy = false;
        }
        if reply.generation != self.generation {
            return false;
        }
        match reply.result {
            Err(e) => self.notice = Some(e),
            Ok(Reply::Snapshot(snapshot)) => {
                self.snapshot = Some(*snapshot);
                self.request_diff(false);
            }
            Ok(Reply::Diff(path, reveal, diff))
                if self.diff_path.as_ref() == Some(&path) && reveal == self.reveal_secrets =>
            {
                self.diff = Some(diff)
            }
            Ok(Reply::Committed(report)) => {
                if let Some(message) = self.submitted_message.take() {
                    self.session_messages.insert(0, message);
                }
                self.session_messages.truncate(20);
                self.notice = Some(report.commit_oid);
                self.message = Default::default();
                self.selection.clear_all();
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
            Ok(Reply::Mutated) => {
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
            _ => {}
        }
        true
    }
    fn all_paths(&self) -> Vec<String> {
        self.snapshot
            .as_ref()
            .map(|s| {
                s.repo
                    .changes
                    .entries
                    .iter()
                    .filter(|e| {
                        !e.is_dir
                            && !matches!(e.kind, ChangeKind::IgnoredOwn | ChangeKind::IgnoredCache)
                    })
                    .map(|e| e.rel_path.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
    fn current_path(&self) -> Option<String> {
        self.rows().get(self.cursor).and_then(|r| r.path.clone())
    }
    fn request_diff(&mut self, reveal: bool) {
        if self.busy {
            return;
        }
        let path = self.current_path();
        if !reveal && path == self.diff_path {
            return;
        }
        self.diff_path = path.clone();
        self.diff = None;
        self.diff_scroll = 0;
        self.reveal_secrets = reveal;
        if let Some(rel_path) = path {
            self.enqueue(Command::LoadDiff {
                rel_path,
                reveal_secrets: reveal,
            });
        }
    }
    fn mutate(&mut self, operation: Mutation, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let place = snapshot.place_id.clone();
        self.busy = true;
        self.enqueue(Command::Mutate { place, operation });
    }
    fn refuse_mutation(&mut self, selector: bool, lang: UiLang) -> bool {
        if selector {
            self.notice = Some(
                lang.tr(
                    "Selection mode: inspection only",
                    "Режим выбора: только просмотр",
                )
                .into(),
            );
        } else if self.busy {
            self.notice = Some(
                lang.tr("Operation in progress", "Операция выполняется")
                    .into(),
            );
        }
        selector || self.busy
    }
}

impl CommitScreenState {
    fn rows(&self) -> Vec<Row> {
        let Some(s) = &self.snapshot else {
            return vec![];
        };
        let mut rows = vec![];
        let conflicts = &s.repo.conflicts;
        if conflicts.in_progress.is_some() || !conflicts.entries.is_empty() {
            let paths = conflicts
                .entries
                .iter()
                .map(|e| e.rel_path.clone())
                .collect();
            self.group_rows(&mut rows, "conflicts", "", None, paths, 1);
        }
        for list in &s.lists.lists {
            self.group_rows(
                &mut rows,
                &format!("list:{}", list.id),
                &list.name,
                Some(&list.id),
                list.paths.clone(),
                if list.id == DEFAULT_CHANGELIST_ID {
                    2
                } else {
                    3
                },
            );
        }
        let paths = s
            .repo
            .changes
            .entries
            .iter()
            .filter(|e| e.kind == ChangeKind::Untracked && !e.is_dir)
            .map(|e| e.rel_path.clone())
            .collect();
        self.group_rows(&mut rows, "untracked", "", None, paths, 4);
        rows.push(Row {
            key: "shelves".into(),
            label: String::new(),
            depth: 0,
            path: None,
            list: None,
            paths: vec![],
            category: 5,
        });
        if !self.collapsed.contains("shelves") {
            for shelf in &s.shelves {
                let paths: std::collections::BTreeSet<_> = shelf
                    .staged_entries
                    .iter()
                    .chain(&shelf.working_entries)
                    .chain(&shelf.untracked_entries)
                    .map(|e| e.path.clone())
                    .collect();
                rows.push(Row {
                    key: String::new(),
                    label: shelf.branch.clone(),
                    depth: 1,
                    path: None,
                    list: None,
                    paths: paths.into_iter().collect(),
                    category: 6,
                });
            }
        }
        rows
    }
    fn group_rows(
        &self,
        rows: &mut Vec<Row>,
        key: &str,
        label: &str,
        list: Option<&str>,
        mut paths: Vec<String>,
        category: u8,
    ) {
        paths.sort_by(|a, b| a.split('/').cmp(b.split('/')));
        paths.retain(|p| p.to_lowercase().contains(&self.filter.to_lowercase()));
        rows.push(Row {
            key: key.into(),
            label: label.into(),
            depth: 0,
            path: None,
            list: list.map(str::to_owned),
            paths: paths.clone(),
            category,
        });
        if self.collapsed.contains(key) {
            return;
        }
        let mut folders = std::collections::BTreeSet::new();
        for path in &paths {
            let parts: Vec<_> = path.split('/').collect();
            let depth = match self.grouping {
                CommitGrouping::Flat => 0,
                CommitGrouping::Module => usize::from(parts.len() > 1),
                CommitGrouping::Directory => parts.len() - 1,
            };
            let mut hidden = false;
            for n in 1..=depth {
                let folder = parts[..n].join("/");
                let folder_key = format!("{key}/{folder}");
                if folders.insert(folder.clone()) {
                    rows.push(Row {
                        key: folder_key.clone(),
                        label: parts[n - 1].into(),
                        depth: n,
                        path: None,
                        list: list.map(str::to_owned),
                        paths: paths
                            .iter()
                            .filter(|p| p.starts_with(&format!("{folder}/")))
                            .cloned()
                            .collect(),
                        category: 0,
                    });
                }
                if self.collapsed.contains(&folder_key) {
                    hidden = true;
                    break;
                }
            }
            if !hidden {
                let label = if self.grouping == CommitGrouping::Directory {
                    parts.last().copied().unwrap_or_default().to_owned()
                } else if depth > 0 {
                    parts[depth..].join("/")
                } else {
                    path.clone()
                };
                rows.push(Row {
                    key: format!("{key}/{path}"),
                    label,
                    depth: depth + 1,
                    path: Some(path.clone()),
                    list: list.map(str::to_owned),
                    paths: vec![path.clone()],
                    category: 0,
                });
            }
        }
    }
}

pub(crate) struct Job {
    pub(crate) generation: u64,
    pub(crate) worktree_root: PathBuf,
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) command: Command,
}
pub(crate) enum Reply {
    Snapshot(Box<Snapshot>),
    Diff(String, bool, DiffView),
    Committed(SelectiveCommitReport),
    Mutated,
}
pub(crate) struct Response {
    pub(crate) generation: u64,
    pub(crate) mutation: bool,
    pub(crate) result: Result<Reply, String>,
}
pub(crate) struct CommitWorker {
    pub(crate) tx: SyncSender<Job>,
    pub(crate) rx: Arc<Mutex<Receiver<Response>>>,
}
impl CommitWorker {
    pub(crate) fn start() -> std::io::Result<Self> {
        let (tx, jobs) = mpsc::sync_channel::<Job>(1);
        let (out, rx) = mpsc::sync_channel(1);
        let rx = Arc::new(Mutex::new(rx));
        let drain = rx.clone();
        std::thread::Builder::new()
            .name("vwt-commit-worker".into())
            .spawn(move || {
                while let Ok(job) = jobs.recv() {
                    let mutation = matches!(
                        job.command,
                        Command::RunCommit { .. } | Command::Mutate { .. }
                    );
                    if !mutation && job.cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let result =
                        execute(&job.worktree_root, job.command).map_err(|e| e.to_string());
                    if !mutation && job.cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let response = Response {
                        generation: job.generation,
                        mutation,
                        result,
                    };
                    // Discard the previous reply, never wait for an inactive UI to poll.
                    if let Err(TrySendError::Full(response)) = out.try_send(response) {
                        if let Ok(receiver) = drain.lock() {
                            let _ = receiver.try_recv();
                        }
                        let _ = out.try_send(response);
                    }
                }
            })?;
        Ok(Self { tx, rx })
    }
}
pub(crate) struct Snapshot {
    pub(crate) repo: RepoSnapshot,
    pub(crate) lists: PlaceChangelists,
    pub(crate) place_id: String,
    pub(crate) place_label: String,
    pub(crate) merge_target: Option<String>,
    pub(crate) target_counts: Option<(usize, usize)>,
    pub(crate) remote: Option<RemoteAheadBehind>,
    pub(crate) shelves: Vec<ShelfManifest>,
    pub(crate) recent_messages: Vec<String>,
}
impl Snapshot {
    fn context_place_label(&self) -> &str {
        if self.place_label.is_empty()
            || self.repo.branch.as_deref() == Some(self.place_label.as_str())
        {
            &self.place_id
        } else {
            &self.place_label
        }
    }
}

pub(super) fn status(kind: ChangeKind, l: UiLang) -> &'static str {
    match kind {
        ChangeKind::Staged => l.tr("staged", "в индексе"),
        ChangeKind::Added => l.tr("added", "добавлен"),
        ChangeKind::Deleted => l.tr("deleted", "удалён"),
        ChangeKind::Renamed => l.tr("renamed", "переименован"),
        ChangeKind::Untracked => l.tr("untracked", "неотслеживаемый"),
        _ => l.tr("modified", "изменён"),
    }
}
