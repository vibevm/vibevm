//! Commit controller: inspection and mutations run on one bounded background worker.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod bindings;
pub(crate) mod conflict_resolver;
mod conflict_whole;
mod modals;
mod remote_modal;
mod shelf_view;
use shelf_view::{Preview, RequestedTarget};
#[cfg(test)]
mod tests_w3a;
#[cfg(test)]
mod tests_w3b;
#[cfg(test)]
mod tests_w5a_tail;
#[cfg(test)]
mod tests_w6b_remote;
use modals::*;
mod cache;
mod diff_render;
mod input;
mod message_buf;
mod render;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_w2b;
#[cfg(test)]
#[rustfmt::skip]
mod tests_w2;
mod jobs;
mod ops;
use crate::commands::tg_i18n::UiLang;
use crate::commands::tree::tui::theme::{Theme, Tier};
pub(crate) use input::CommitAction;
use jobs::*;
use message_buf::CommitMessageBuf;
use ops::*;
use ratatui_core::text::Line;
use render::{Row, clean_text, status};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
};
use vibe_wt::git_client::{
    AmendPreview, ChangeKind, CheckState, DEFAULT_CHANGELIST_ID, DiffView, HunkSelection,
    LineRange, PlaceChangelists, RawHunk, RawLineKind, RemoteAheadBehind, RepoSnapshot,
    SelectionSet, SelectiveCommitExtReport, SelectiveCommitOptions,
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
    PushPreview(remote_modal::CommitPushModal),
    ConflictResolver(conflict_resolver::ConflictResolverModal),
    RenameShelf {
        shelf_id: String,
        input: String,
    },
    ShelveTitle(String),
    History(usize),
    Filter,
    New(String),
    Rename(String, String),
    Move(usize, String),
    Menu(usize),
    Properties(String),
    DangerConfirm(Confirmation),
    HookOutput {
        title: String,
        output: String,
        scroll: u16,
    },
}
#[derive(Default)]
pub(crate) struct CommitScreenState {
    keys: super::log::live_keys::LiveKeys,
    render_cache: std::cell::RefCell<cache::CommitRenderCache>,
    root: Option<PathBuf>,
    requested: Option<RequestedTarget>,
    preview: Option<Preview>,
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
    raw_hunks: BTreeMap<String, Vec<RawHunk>>,
    expanded_hunks: BTreeSet<(String, usize)>,
    diff_cursor: usize,
    amend: bool,
    amend_preview: Option<AmendPreview>,
    amend_req_id: u64,
    undo_req_id: u64,
    diff_width: std::cell::Cell<u16>,
    session_messages: Vec<String>,
    submitted_message: Option<String>,
    notice: Option<String>,
    worker: Option<CommitWorker>,
    pending: Option<Job>,
    generation: u64,
    cancel: Arc<AtomicBool>,
    busy: bool,
    commit_button: u8,
    push_after_commit: bool,
    ctrl_shift_k: bool,
    remote_cancel: Arc<AtomicBool>,
    remote_active: bool,
    inspecting_push: bool,
}
impl Drop for CommitScreenState {
    fn drop(&mut self) {
        self.reset_remote();
        self.cancel.store(true, Ordering::Release);
    }
}
impl CommitScreenState {
    pub(crate) fn set_ctrl_shift_k(&mut self, confirmed: bool) {
        self.ctrl_shift_k = confirmed;
    }
    fn request_rollback(&mut self, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        let known_paths = self.all_paths();
        let mut selection = self.selection.clone();
        if selection.resolve_selected_paths(&known_paths).is_empty() {
            selection.clear_all();
            if matches!(self.focus, CommitFocus::Tree | CommitFocus::Diff) {
                if let Some(path) = self.current_path().filter(|p| known_paths.contains(p)) {
                    selection.select_all(&[path]);
                }
            }
        }
        if selection.resolve_selected_paths(&known_paths).is_empty() {
            self.notice = Some(
                lang.tr(
                    "Select changes or focus a file to roll back",
                    "Выберите изменения или файл для отката",
                )
                .into(),
            );
            return;
        }
        if let Some(root) = self.root.clone() {
            self.overlay = Some(Overlay::DangerConfirm(Confirmation {
                confirm_focused: false,
                root,
                generation: self.generation,
                action: DangerAction::Rollback {
                    selection,
                    known_paths,
                },
            }));
        }
    }
    fn accept_rollback(&mut self, report: vibe_wt::git_client::SelectiveRollbackReport) {
        self.selection.clear_all();
        self.notice = Some(format!(
            "Rolled back files / Откат файлов: {} · Undo: Ctrl+Z / vwt undo / Отмена: Ctrl+Z / vwt undo",
            report.rolled_back_paths.len(),
        ));
        if let Some(root) = self.root.clone() {
            self.activate(root);
        }
    }
    pub(super) fn context_line(&self, width: u16, theme: &Theme, lang: UiLang) -> String {
        let Some(s) = &self.snapshot else {
            return lang.tr("Loading…", "Загрузка…").into();
        };
        let ascii = theme.tier() == Tier::T0;
        if let Some(rebase) = self.interactive() {
            let place = if s.place_id.is_empty() {
                s.context_place_label()
            } else {
                &s.place_id
            };
            return format!(
                "{} : {} {} {}",
                clean_text(place),
                clean_text(&rebase.branch),
                if ascii { "|" } else { "·" },
                lang.tr("rebasing", "перебазирование")
            );
        }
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
    pub(crate) fn ctrl_z_hint(&self, lang: UiLang) -> &'static str {
        if self.focus == CommitFocus::Message {
            lang.tr("Ctrl+Z: Undo typing", "Ctrl+Z: Отменить ввод")
        } else {
            lang.tr("Ctrl+Z: Undo last operation", "Ctrl+Z: Отменить операцию")
        }
    }
    pub(crate) fn activate(&mut self, root: PathBuf) {
        if self.busy && self.root.as_ref() == Some(&root) {
            return;
        }
        if self.root.as_ref() != Some(&root) {
            self.reset_remote();
            self.commit_button = 0;
            self.amend_req_id = self.amend_req_id.wrapping_add(1);
            self.undo_req_id = self.undo_req_id.wrapping_add(1);
            self.amend = false;
            self.amend_preview = None;
            self.snapshot = None;
            self.message = Default::default();
            self.selection.clear_all();
            self.filter.clear();
            self.collapsed = ["untracked".into(), "shelves".into()].into();
            self.cursor = 0;
            self.overlay = None;
            self.focus = CommitFocus::Tree;
        }
        self.requested = None;
        self.preview = None;
        if matches!(
            self.overlay,
            Some(
                Overlay::ConflictResolver(_)
                    | Overlay::ShelveTitle(_)
                    | Overlay::RenameShelf { .. }
            )
        ) {
            self.overlay = None;
        }
        self.root = Some(root);
        self.diff = None;
        self.raw_hunks.clear();
        self.expanded_hunks.clear();
        self.diff_cursor = 0;
        self.diff_path = None;
        self.reveal_secrets = false;
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.generation = self.generation.wrapping_add(1);
        self.enqueue(Command::LoadSnapshot);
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
        if reply.generation != self.generation {
            return false;
        }
        self.accept_response(reply);
        true
    }
    fn all_paths(&self) -> Vec<String> {
        self.snapshot
            .as_ref()
            .map(|s| {
                let conflicts = conflict_paths(&s.repo);
                s.repo
                    .changes
                    .entries
                    .iter()
                    .filter(|e| {
                        !e.is_dir
                            && !conflicts.contains(e.rel_path.as_str())
                            && !matches!(e.kind, ChangeKind::IgnoredOwn | ChangeKind::IgnoredCache)
                    })
                    .map(|e| e.rel_path.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
    fn current_path(&self) -> Option<String> {
        self.rows()
            .get(self.cursor)
            .and_then(|r| (r.category < 5).then(|| r.path.clone()).flatten())
    }
    fn request_diff(&mut self, reveal: bool) {
        if self.busy {
            return;
        }
        if self.request_shelf_preview() {
            return;
        }
        if self.historical_row() {
            self.diff = None;
            self.diff_path = None;
            self.notice = Some("Last commit: read-only / Последний коммит: только просмотр".into());
            return;
        }
        let path = self.current_path();
        if !reveal && path == self.diff_path {
            return;
        }
        self.diff_path = path.clone();
        self.diff = None;
        self.diff_scroll = 0;
        self.diff_cursor = 0;
        self.reveal_secrets = reveal;
        if let Some(rel_path) = path {
            let old_path = self
                .snapshot
                .as_ref()
                .and_then(|s| {
                    s.repo
                        .changes
                        .entries
                        .iter()
                        .find(|e| e.rel_path == rel_path)
                })
                .and_then(|e| e.old_path.clone());
            self.enqueue(Command::LoadDiffAndHunks {
                rel_path,
                old_path,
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
    fn build_rows(&self) -> Vec<Row> {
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
        if let Some(p) = self.amend_preview.as_ref().filter(|_| self.amend) {
            if !p.changed_paths.is_empty() {
                self.group_rows(
                    &mut rows,
                    "last-commit",
                    "",
                    None,
                    p.changed_paths.clone(),
                    7,
                );
            }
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
            .collect::<Vec<_>>();
        if !paths.is_empty() {
            self.group_rows(&mut rows, "untracked", "", None, paths, 4);
        }
        if !rows.is_empty() || !s.shelves.is_empty() || !s.stashes.is_empty() {
            self.shelf_rows(&mut rows);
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
        let filter = self.filter.to_lowercase();
        paths.retain(|p| p.to_lowercase().contains(&filter));
        if matches!(category, 2 | 4) && paths.is_empty() {
            return;
        }
        paths.sort_by(|a, b| a.split('/').cmp(b.split('/')));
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
        let mut folders = BTreeMap::<String, Vec<String>>::new();
        if self.grouping != CommitGrouping::Flat {
            for path in &paths {
                for (i, _) in path.match_indices('/') {
                    folders
                        .entry(path[..i].to_owned())
                        .or_default()
                        .push(path.clone());
                    if self.grouping == CommitGrouping::Module {
                        break;
                    }
                }
            }
        }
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
                if let Some(paths) = folders.remove(&folder) {
                    rows.push(Row {
                        key: folder_key.clone(),
                        label: parts[n - 1].into(),
                        depth: n,
                        path: None,
                        list: list.map(str::to_owned),
                        paths,
                        category: match category {
                            1 => 11,
                            7 => 7,
                            _ => 0,
                        },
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
                    category: if category == 1 {
                        8
                    } else if category == 7 {
                        7
                    } else {
                        0
                    },
                });
            }
        }
    }
}
