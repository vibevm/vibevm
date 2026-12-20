#![deny(unsafe_code)]
//! Worker transport and request-bound interactive operations.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
pub(crate) struct Job {
    pub(crate) generation: u64,
    pub(crate) worktree_root: PathBuf,
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) command: Command,
}
pub(crate) enum Reply {
    SavedMarks,
    ModeCounts(staging::Counts),
    Refusal(String),
    PushPreview(vibe_wt::git_client::PushPreview, Vec<(String, String)>),
    RemoteFailed(String),
    RemoteDone(String),
    PullConflict(String),
    Snapshot(Box<Snapshot>),
    ThreeWay(Box<vibe_wt::git_client::ThreeWayFile>),
    ShelfPreview {
        shelf_id: String,
        files: Vec<vibe_wt::shelf::ShelfPreviewFile>,
    },
    StashPreview {
        index: usize,
        diff: String,
    },
    ConflictSaved(String),
    Shelved(vibe_wt::shelf::SelectiveShelfReport),
    Unshelved(vibe_wt::shelf::ShelfRestoreOutcome),
    StashResult(String),
    Partial(Result<diff_data::PartialOutcome, String>, UiLang),
    Diff(String, bool, LoadedDiff),
    DiffAndHunks {
        rel_path: String,
        reveal_secrets: bool,
        diff: LoadedDiff,
        raw_hunks: Vec<RawHunk>,
    },
    AmendPreview {
        req_id: u64,
        preview: AmendPreview,
    },
    UndoPreview {
        req_id: u64,
        report: vibe_wt::UndoReport,
    },
    CommittedExt(SelectiveCommitExtReport),
    Undone(vibe_wt::UndoReport),
    RolledBack(vibe_wt::git_client::SelectiveRollbackReport),
    Mutated,
    Staged,
}
pub(crate) struct Response {
    pub(crate) generation: u64,
    pub(crate) mutation: bool,
    pub(crate) commit: bool,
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
                    let save = matches!(job.command, Command::SaveMarks(_));
                    let mutation = job.command.is_mutation() || save;
                    let commit = matches!(job.command, Command::RunCommitExt { .. });
                    if !mutation && job.cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let result = staging::response(execute(&job.worktree_root, job.command));
                    if !mutation && job.cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    if save && result.is_ok() {
                        continue;
                    }
                    let response = Response {
                        generation: job.generation,
                        mutation,
                        commit,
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
    pub(super) files: anchors::Files,
    pub mode: CommitMode,
    pub(super) rebase_step_subject: Option<String>,
    pub interactive_rebase: Option<vibe_wt::replay_core::InteractiveRebaseState>,
    pub(crate) repo: RepoSnapshot,
    pub(crate) lists: PlaceChangelists,
    pub(crate) place_id: String,
    pub(crate) place_label: String,
    pub(crate) merge_target: Option<String>,
    pub(crate) target_counts: Option<(usize, usize)>,
    pub(crate) remote: Option<RemoteAheadBehind>,
    pub(crate) shelves: Vec<ShelfManifest>,
    pub(crate) stashes: Vec<vibe_wt::shelf::GitStashEntry>,
    pub(crate) recent_messages: Vec<String>,
}
impl Snapshot {
    pub(crate) fn rebase_step_subject(&self) -> Option<&str> {
        self.rebase_step_subject.as_deref()
    }

    pub(super) fn context_place_label(&self) -> &str {
        if self.place_label.is_empty()
            || (self.place_id == "wt0" && matches!(self.place_label.as_str(), "main" | "master"))
            || self.repo.branch.as_deref() == Some(self.place_label.as_str())
        {
            &self.place_id
        } else {
            &self.place_label
        }
    }
}
impl CommitScreenState {
    pub(super) fn confirm(&mut self, confirmation: Confirmation, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang)
            || self.root.as_ref() != Some(&confirmation.root)
            || self.generation != confirmation.generation
        {
            self.push_after_commit = false;
            return;
        }
        match confirmation.action {
            DangerAction::Stage(r) => self.dispatch_index(Command::Stage(r), selector, lang),
            DangerAction::Switch(c) => {
                self.dispatch_index(Command::SwitchMode(c.target), selector, lang)
            }
            DangerAction::Unbacked(change) => self.partial(Partial::Confirmed(change), lang),
            DangerAction::Abort => self.mutate(Mutation::Abort, selector, lang),
            DangerAction::DeleteShelf { shelf_id } => {
                self.run_shelf_command(Command::RunDeleteShelf { shelf_id }, selector, lang)
            }
            DangerAction::DropStash { index } => {
                self.run_shelf_command(Command::RunStashDrop { index }, selector, lang)
            }
            DangerAction::Rollback {
                selection,
                known_paths,
            } => {
                self.busy = true;
                self.enqueue(Command::RunRollback {
                    selection,
                    known_paths,
                });
            }
            ConfirmAction::Amend {
                req_id,
                selection,
                known_paths,
                message,
                expected_amend,
            } if self.amend && req_id == self.amend_req_id => {
                self.run_commit(selection, known_paths, message, Some(expected_amend));
            }
            ConfirmAction::Undo { op_id, .. } => {
                self.busy = true;
                self.enqueue(Command::RunUndo { op_id });
            }
            _ => self.push_after_commit = false,
        }
    }
    pub(super) fn accept_response(&mut self, reply: Response) {
        if reply.generation != self.generation {
            return;
        }
        let remote = reply.mutation && (self.remote_active || self.inspecting_push);
        if reply.mutation {
            self.remote_active = false;
            self.inspecting_push = false;
            self.busy = false;
            self.busy_since = None;
        }
        let result = match reply.result {
            Ok(result) => match self.accept_shelf_reply(result) {
                Some(result) => Ok(result),
                None => return,
            },
            Err(e) => Err(e),
        };
        match result {
            Ok(Reply::ModeCounts(c)) => self.danger(DangerAction::Switch(c), false, UiLang::En),
            Ok(Reply::Refusal(text)) => {
                self.push_after_commit = false;
                self.overlay = Some(Overlay::IndexRefusal(text, 0));
            }
            Ok(Reply::PushPreview(p, ahead)) => {
                self.overlay = Some(Overlay::PushPreview(
                    remote_modal::CommitPushModal::with_remote_ahead(p, ahead),
                ));
            }
            Ok(Reply::RemoteFailed(msg) | Reply::RemoteDone(msg) | Reply::PullConflict(msg)) => {
                self.notice = Some(msg);
                self.refresh_remote();
            }
            Err(e) => {
                let was_push = self.push_after_commit;
                if reply.mutation {
                    self.push_after_commit = false;
                }
                if remote {
                    self.refresh_remote();
                }
                if reply.commit {
                    if e.contains("amend preview drifted") {
                        self.amend_preview = None;
                        self.enqueue(Command::LoadAmendPreview {
                            req_id: self.amend_req_id,
                        });
                    } else if e.contains("hook failed") {
                        self.overlay = Some(Overlay::HookOutput {
                            title: hook_name(&e).into(),
                            output: hook_output(&e),
                            scroll: 0,
                        });
                    }
                }
                self.notice = Some(if reply.commit && e.contains("hook failed") {
                    if was_push {
                        commit_hook_no_push_status(hook_name(&e), UiLang::En)
                    } else {
                        hook_failure_status(hook_name(&e), UiLang::En)
                    }
                } else {
                    e
                });
            }
            Ok(Reply::SavedMarks) => {}
            Ok(Reply::Snapshot(snapshot)) => {
                if self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.mode != snapshot.mode)
                {
                    self.selection.clear_all();
                    self.cursor = 0;
                    self.focus = CommitFocus::Tree;
                }
                let prior = self
                    .snapshot
                    .as_ref()
                    .filter(|s| s.place_id == snapshot.place_id)
                    .map_or(&[][..], |s| s.lists.notices.as_slice());
                let notices = snapshot
                    .lists
                    .notices
                    .strip_prefix(prior)
                    .unwrap_or(&snapshot.lists.notices);
                if !notices.is_empty() {
                    let text = clean_text(&notices.join("; "));
                    self.notice = Some(match self.notice.take() {
                        Some(msg) => format!("{msg} · {text}"),
                        None => text,
                    });
                }
                let previous = self.restore_row.take();
                self.snapshot = Some(*snapshot);
                self.restore_marks();
                let rows = self.rows();
                if let Some((path, pair, list)) = previous {
                    let same = |r: &Row| r.path.as_ref() == Some(&path);
                    if let Some(i) = rows
                        .iter()
                        .position(|r| same(r) && r.pair == pair && r.list == list)
                        .or_else(|| rows.iter().position(same))
                    {
                        self.cursor = i;
                    } else {
                        self.focus = CommitFocus::Tree;
                        self.zoom = false;
                    }
                }
                self.cursor = self.cursor.min(rows.len().saturating_sub(1));
                self.raw_hunks.clear();
                self.expanded_hunks.clear();
                self.request_diff(false);
            }
            Ok(Reply::Diff(path, reveal, diff))
                if diff.key == self.diff_key
                    && self.diff_path.as_ref() == Some(&path)
                    && reveal == self.reveal_secrets =>
            {
                self.diff = Some(diff)
            }
            Ok(Reply::DiffAndHunks {
                rel_path,
                reveal_secrets,
                diff,
                raw_hunks,
            }) if diff.key == self.diff_key
                && self.diff_path.as_ref() == Some(&rel_path)
                && reveal_secrets == self.reveal_secrets
                && diff.whitespace == self.diff_prefs.whitespace
                && diff.show == self.show_anyway =>
            {
                self.raw_hunks.insert(rel_path, raw_hunks);
                // A contextual preview may already be visible. Reuse its viewport,
                // folds and syntax cache when the worker inspected identical bytes.
                if !self.diff.as_ref().is_some_and(|current| {
                    current.key == diff.key
                        && current.rel_path == diff.rel_path
                        && current.whitespace == diff.whitespace
                        && current.show == diff.show
                        && current.bytes == diff.bytes
                        && current.view.borrow().document().is_some()
                        && diff.view.borrow().document().is_some()
                }) {
                    self.diff = Some(diff);
                }
                self.refresh_overlay();
            }
            Ok(Reply::Partial(result, lang)) => self.accept_partial(result, lang),
            Ok(Reply::AmendPreview { req_id, preview })
                if self.amend && req_id == self.amend_req_id =>
            {
                if self.message.text().trim().is_empty() {
                    self.message.insert(&preview.message);
                }
                self.amend_preview = Some(preview);
            }
            Ok(Reply::UndoPreview { req_id, report }) if req_id == self.undo_req_id => {
                if let Some(op_id) = report.op_id.filter(|s| !s.trim().is_empty()) {
                    if let Some(root) = self.root.clone() {
                        self.overlay = Some(Overlay::DangerConfirm(Confirmation {
                            confirm_focused: false,
                            root,
                            generation: self.generation,
                            action: ConfirmAction::Undo {
                                op_id,
                                summary: report.summary,
                            },
                        }));
                    }
                } else {
                    self.notice = Some("No undoable operation / Нет операции для отмены".into());
                }
            }
            Ok(Reply::CommittedExt(report)) => {
                let push = std::mem::take(&mut self.push_after_commit)
                    && report
                        .commit_oid
                        .as_ref()
                        .is_some_and(|oid| !oid.trim().is_empty());
                if let Some(message) = self.submitted_message.take() {
                    self.session_messages.insert(0, message);
                }
                self.session_messages.truncate(20);
                self.notice = Some(format!(
                    "{} {}",
                    report
                        .commit_oid
                        .unwrap_or_default()
                        .chars()
                        .take(12)
                        .collect::<String>(),
                    report.hook_output.lines().next().unwrap_or_default()
                ));
                self.amend = false;
                self.amend_preview = None;
                self.message = Default::default();
                self.selection.clear_all();
                if push {
                    self.request_push_preview(false, UiLang::En);
                } else if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
            Ok(Reply::RolledBack(report)) => self.accept_rollback(report),
            Ok(Reply::Staged) => {
                let previous = self
                    .rows()
                    .get(self.cursor)
                    .and_then(|r| Some((r.path.clone()?, r.pair, r.list.clone())));
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                    self.restore_row = previous;
                }
            }
            Ok(Reply::Mutated) => {
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
            Ok(Reply::Undone(report)) => {
                self.notice = Some(format!(
                    "Undo / Отмена: {} · {}",
                    report.op_id.unwrap_or_default(),
                    report.summary
                ));
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
            _ => {}
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DiffItem {
    HunkHeader {
        hunk_index: usize,
    },
    RawLine {
        hunk_index: usize,
        raw_line_index: usize,
    },
}
impl CommitScreenState {
    pub(super) fn submit_and_push(&mut self, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        self.push_after_commit = true;
        self.submit(selector, lang);
    }
    pub(super) fn submit(&mut self, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        if let Some(reason) = self.disabled_reason(lang) {
            self.push_after_commit = false;
            self.notice = Some(reason.into());
            return;
        }
        let selection = if self.staging() {
            SelectionSet::default()
        } else {
            self.selection.clone()
        };
        let known_paths = self.all_paths();
        let message = self.message.text();
        let expected = self.amend_preview.clone().filter(|_| self.amend);
        if let Some(preview) = expected
            .as_ref()
            .filter(|p| !p.pushed_to_refs.is_empty() || !p.affected_children.is_empty())
        {
            if let Some(root) = self.root.clone() {
                self.overlay = Some(Overlay::DangerConfirm(Confirmation {
                    confirm_focused: false,
                    root,
                    generation: self.generation,
                    action: ConfirmAction::Amend {
                        req_id: self.amend_req_id,
                        selection,
                        known_paths,
                        message,
                        expected_amend: preview.clone(),
                    },
                }));
            }
        } else {
            self.run_commit(selection, known_paths, message, expected);
        }
    }
    pub(super) fn run_commit(
        &mut self,
        selection: SelectionSet,
        known_paths: Vec<String>,
        message: String,
        expected_amend: Option<AmendPreview>,
    ) {
        let mut opts = SelectiveCommitOptions::new(message.clone());
        opts.amend = expected_amend.is_some();
        opts.allow_pushed_amend = expected_amend
            .as_ref()
            .is_some_and(|p| !p.pushed_to_refs.is_empty());
        opts.allow_child_amend = expected_amend
            .as_ref()
            .is_some_and(|p| !p.affected_children.is_empty());
        self.submitted_message = Some(message);
        self.busy = true;
        self.enqueue(Command::RunCommitExt {
            guard: self.selection_guard(&selection),
            exact: self.staging(),
            selection,
            known_paths,
            opts,
            expected_amend,
        });
    }
}
impl CommitScreenState {
    pub(super) fn enqueue(&mut self, command: Command) {
        let Some(root) = self.root.clone() else {
            self.reset_remote();
            return;
        };
        if self.worker.is_none() {
            match CommitWorker::start() {
                Ok(worker) => self.worker = Some(worker),
                Err(e) => {
                    self.notice = Some(e.to_string());
                    self.reset_remote();
                    return;
                }
            }
        }
        if command.is_mutation() && !matches!(command, Command::Partial(..)) {
            self.last_revert_receipt = None;
        }
        let mut job = Job {
            generation: self.generation,
            worktree_root: root,
            cancel: self.cancel.clone(),
            command,
        };
        if let Command::SaveMarks(save) = &mut job.command {
            if let Some(prev) = self.pending_save.take()
                && prev.worktree_root == job.worktree_root
                && let Command::SaveMarks(prior) = prev.command
            {
                save.before = prior.before;
            }
            self.pending_save = Some(job);
        } else {
            self.pending = Some(job);
        }
        self.flush();
    }
    pub(super) fn flush(&mut self) {
        if let (Some(worker), Some(job)) = (&self.worker, self.pending_save.take()) {
            if let Err(TrySendError::Full(job)) = worker.tx.try_send(job) {
                self.pending_save = Some(job);
                return;
            }
        }
        if let (Some(worker), Some(job)) = (&self.worker, self.pending.take()) {
            match worker.tx.try_send(job) {
                Err(TrySendError::Full(job)) => self.pending = Some(job),
                Err(TrySendError::Disconnected(_)) => {
                    self.reset_remote();
                    self.worker = None;
                    self.notice = Some("Worker disconnected".into());
                }
                Ok(()) => {}
            }
        }
    }
}
