#![deny(unsafe_code)]
//! Commit controller: inspection and mutations run on one bounded background worker.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod banner;
mod bindings;
use banner::CommitBanner;
pub(crate) mod conflict_resolver;
mod conflict_whole;
mod context;
mod modals;
mod remote_modal;
mod rows;
mod shelf_diff;
mod shelf_view;
use shelf_diff::Preview;
use shelf_view::RequestedTarget;
#[cfg(test)]
mod tests_w3a;
#[cfg(test)]
mod tests_w3b;
#[cfg(test)]
mod tests_w5_perf_probe;
#[cfg(test)]
mod tests_w5a_tail;
#[cfg(test)]
mod tests_w6b_remote;
use modals::*;
mod anchors;
mod cache;
mod pairs;
mod selection;
mod staging;
use cache::{DiffKey, DiffPair};
use vibe_wt::config::CommitMode;
use vibe_wt::git_client::StageSelection;
mod diff_actions;
mod diff_data;
mod diff_render;
#[cfg(test)]
mod diff_tests;
use crate::commands::tree::tui::ui::diff as dv;
use diff_data::{LoadedDiff, Partial};
mod input;
mod list_actions;
mod message_buf;
mod render;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_w1_staging;
#[cfg(test)]
mod tests_w2_changelists;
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
    AmendPreview, ChangeKind, CheckState, DEFAULT_CHANGELIST_ID, HunkSelection, LineRange,
    PlaceChangelists, RawHunk, RawLineKind, RemoteAheadBehind, RepoSnapshot, SelectionSet,
    SelectiveCommitExtReport, SelectiveCommitOptions,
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
enum Overlay {
    IndexRefusal(String, usize),
    RevertError(String),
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
    Move(usize, list_actions::Target),
    CreateMove(list_actions::NewList, list_actions::Target),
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
    preferred_tree: Option<bool>,
    staged_first: bool,
    message: CommitMessageBuf,
    marks: selection::Marks,
    selection: SelectionSet,
    collapsed: BTreeSet<String>,
    cursor: usize,
    pub(crate) filter: String,
    overlay: Option<Overlay>,
    modal_layout:
        std::cell::RefCell<Option<crate::commands::tree::tui::ui::system::modal::ModalLayout>>,
    diff: Option<LoadedDiff>,
    diff_path: Option<String>,
    diff_key: Option<DiffKey>,
    restore_row: Option<(String, DiffPair, Option<String>)>,
    busy_since: Option<std::time::Instant>,
    busy_visible: bool,
    reveal_secrets: bool,
    pub(super) diff_prefs: dv::DiffPrefs,
    zoom: bool,
    narrow_notice: Option<String>,
    show_anyway: bool,
    range_anchor: Option<usize>,
    last_revert_receipt: Option<vibe_wt::git_client::RevertReceipt>,
    #[cfg(test)]
    history_env: Option<vibe_wt::WtEnv>,
    raw_hunks: BTreeMap<String, Vec<RawHunk>>,
    expanded_hunks: BTreeSet<(String, usize)>,

    amend: bool,
    amend_preview: Option<AmendPreview>,
    amend_req_id: u64,
    undo_req_id: u64,
    diff_width: std::cell::Cell<u16>,
    session_messages: Vec<String>,
    submitted_message: Option<String>,
    notice: Option<String>,
    commit_banner: Option<CommitBanner>,
    worker: Option<CommitWorker>,
    pending: Option<Job>,
    pending_save: Option<Job>,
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
        if self.staging() {
            self.notice = Some(
                lang.tr(
                    "Switch to changelists to roll back files",
                    "Для отката файлов переключитесь на списки",
                )
                .into(),
            );
            return;
        }
        if self.refuse_mutation(selector, lang) {
            return;
        }
        let known_paths = self.all_paths();
        let mut selection = if self.focus == CommitFocus::Diff {
            SelectionSet::default()
        } else {
            self.selection.clone()
        };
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
            if self.commit_banner.take().is_some() {
                self.notice = None;
            }
            self.commit_button = 0;
            self.amend_req_id = self.amend_req_id.wrapping_add(1);
            self.undo_req_id = self.undo_req_id.wrapping_add(1);
            self.amend = false;
            self.amend_preview = None;
            self.snapshot = None;
            self.marks = Default::default();
            self.message = Default::default();
            self.last_revert_receipt = None;
            self.zoom = false;
            self.selection.clear_all();
            self.filter.clear();
            self.collapsed = ["untracked".into(), "shelves".into()].into();
            self.cursor = 0;
            self.overlay = None;
            self.focus = CommitFocus::Tree;
        }
        self.restore_row = self.current_diff_key().map(|k| (k.path, k.pair, k.list));
        let git: vibe_wt::forge::preferences::GitPreferences = crate::commands::prefs::load(&root)
            .ok()
            .and_then(|p| vibe_settings::agents::AgentSettings::resolve_checked(&p.raw).ok())
            .and_then(|r| r.values.get("git")?.clone().try_into().ok())
            .unwrap_or_default();
        let tree = git.source_control_tree();
        // Preserve the interactive grouping override across snapshot reloads.
        if self.root.as_ref() != Some(&root) || self.preferred_tree != Some(tree) {
            self.grouping = if tree {
                CommitGrouping::Directory
            } else {
                CommitGrouping::Flat
            };
            self.preferred_tree = Some(tree);
        }
        self.staged_first = git.staged_first();
        self.diff_key = None;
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
        self.range_anchor = None;
        self.show_anyway = false;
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
            if !self.busy_visible
                && self
                    .busy_since
                    .is_some_and(|t| t.elapsed().as_millis() >= 150)
            {
                self.busy_visible = true;
                return true;
            }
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
        let key = self.current_diff_key();
        if !reveal && path == self.diff_path && self.diff_key == key {
            return;
        }
        if self.staging() || self.diff_key != key {
            self.raw_hunks.clear();
            self.expanded_hunks.clear();
        }
        self.diff_key = key;
        self.diff_path = path.clone();
        self.diff = None;
        self.range_anchor = None;
        self.show_anyway = false;
        self.reveal_secrets = reveal;
        if let Some(rel_path) = path {
            self.load_diff(rel_path);
        }
    }
    fn load_diff(&mut self, rel_path: String) {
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
            key: self.diff_key.clone(),
            rel_path,
            old_path,
            reveal_secrets: self.reveal_secrets,
            prefs: self.diff_prefs,
            show: self.show_anyway,
        });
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

#[cfg(test)]
mod tests_w3_lists_ui;
