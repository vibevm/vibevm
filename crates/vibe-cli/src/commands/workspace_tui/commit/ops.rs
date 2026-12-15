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
    Snapshot(Box<Snapshot>),
    Diff(String, bool, DiffView),
    DiffAndHunks {
        rel_path: String,
        reveal_secrets: bool,
        diff: DiffView,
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
                    let mutation = matches!(
                        job.command,
                        Command::RunCommitExt { .. }
                            | Command::RunUndo { .. }
                            | Command::RunRollback { .. }
                            | Command::Mutate { .. }
                    );
                    let commit = matches!(job.command, Command::RunCommitExt { .. });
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
    pub(super) fn context_place_label(&self) -> &str {
        if self.place_label.is_empty()
            || self.repo.branch.as_deref() == Some(self.place_label.as_str())
        {
            &self.place_id
        } else {
            &self.place_label
        }
    }
}

impl CommitScreenState {
    pub(super) fn accept_response(&mut self, reply: Response) {
        if reply.generation != self.generation {
            return;
        }
        if reply.mutation {
            self.busy = false;
        }
        match reply.result {
            Err(e) => {
                if reply.commit {
                    if e.contains("amend preview drifted") {
                        self.amend_preview = None;
                        self.enqueue(Command::LoadAmendPreview {
                            req_id: self.amend_req_id,
                        });
                    } else {
                        self.overlay = Some(Overlay::HookOutput {
                            title: "Commit / Коммит".into(),
                            output: e.clone(),
                            scroll: 0,
                        });
                    }
                }
                self.notice = Some(e);
            }
            Ok(Reply::Snapshot(snapshot)) => {
                self.snapshot = Some(*snapshot);
                self.raw_hunks.clear();
                self.expanded_hunks.clear();
                self.request_diff(false);
            }
            Ok(Reply::Diff(path, reveal, diff))
                if self.diff_path.as_ref() == Some(&path) && reveal == self.reveal_secrets =>
            {
                self.diff = Some(diff)
            }
            Ok(Reply::DiffAndHunks {
                rel_path,
                reveal_secrets,
                diff,
                raw_hunks,
            }) if self.diff_path.as_ref() == Some(&rel_path)
                && reveal_secrets == self.reveal_secrets =>
            {
                self.raw_hunks.insert(rel_path, raw_hunks);
                self.diff = Some(diff);
                self.diff_cursor = 0;
                self.diff_scroll = 0;
            }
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
                if let Some(root) = self.root.clone() {
                    self.activate(root);
                }
            }
            Ok(Reply::RolledBack(report)) => self.accept_rollback(report),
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
pub(super) struct Confirmation {
    pub root: PathBuf,
    pub generation: u64,
    pub action: ConfirmAction,
}
pub(super) type ConfirmAction = DangerAction;
pub(super) enum DangerAction {
    Rollback {
        selection: SelectionSet,
        known_paths: Vec<String>,
    },
    Amend {
        req_id: u64,
        selection: SelectionSet,
        known_paths: Vec<String>,
        message: String,
        expected_amend: AmendPreview,
    },
    Undo {
        op_id: String,
        summary: String,
    },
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
    pub(crate) fn amend_enabled(&self) -> bool {
        self.amend
    }
    pub(crate) fn amend_preview(&self) -> Option<&AmendPreview> {
        self.amend_preview.as_ref()
    }
    pub(crate) fn hook_output_open(&self) -> Option<&str> {
        match &self.overlay {
            Some(Overlay::HookOutput { output, .. }) => Some(output),
            _ => None,
        }
    }
    pub(super) fn toggle_amend(&mut self, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        self.amend_req_id = self.amend_req_id.wrapping_add(1);
        self.amend = !self.amend;
        self.amend_preview = None;
        if self.amend {
            self.enqueue(Command::LoadAmendPreview {
                req_id: self.amend_req_id,
            });
        } else if matches!(
            &self.overlay,
            Some(Overlay::DangerConfirm(Confirmation {
                action: ConfirmAction::Amend { .. },
                ..
            }))
        ) {
            self.overlay = None;
        }
    }
    pub(super) fn submit(&mut self, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        if let Some(reason) = self.disabled_reason(lang) {
            self.notice = Some(reason.into());
            return;
        }
        let selection = self.selection.clone();
        let known_paths = self.all_paths();
        let message = self.message.text();
        let expected = self.amend_preview.clone().filter(|_| self.amend);
        if let Some(preview) = expected
            .as_ref()
            .filter(|p| !p.pushed_to_refs.is_empty() || !p.affected_children.is_empty())
        {
            if let Some(root) = self.root.clone() {
                self.overlay = Some(Overlay::DangerConfirm(Confirmation {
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
    fn run_commit(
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
            selection,
            known_paths,
            opts,
            expected_amend,
        });
    }
    pub(super) fn confirm(&mut self, confirmation: Confirmation, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang)
            || self.root.as_ref() != Some(&confirmation.root)
            || self.generation != confirmation.generation
        {
            return;
        }
        match confirmation.action {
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
            _ => {}
        }
    }
    pub(super) fn selectable_hunks(&self) -> Option<(&str, &[RawHunk])> {
        let diff = self.diff.as_ref()?;
        if diff.is_binary || diff.is_secret_masked {
            return None;
        }
        let path = self.diff_path.as_deref()?;
        self.raw_hunks
            .get(path)
            .filter(|h| !h.is_empty())
            .map(|h| (path, h.as_slice()))
    }
    pub(super) fn diff_items(&self) -> Vec<DiffItem> {
        let mut items = vec![];
        if let Some((path, hunks)) = self.selectable_hunks() {
            for h in hunks {
                items.push(DiffItem::HunkHeader {
                    hunk_index: h.hunk_index,
                });
                if self.expanded_hunks.contains(&(path.into(), h.hunk_index)) {
                    for (i, l) in h
                        .lines
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.kind != RawLineKind::Context)
                    {
                        let _ = l;
                        items.push(DiffItem::RawLine {
                            hunk_index: h.hunk_index,
                            raw_line_index: i,
                        });
                    }
                }
            }
        }
        items
    }
    pub(super) fn line_selected(&self, path: &str, hunk: usize, line: usize) -> bool {
        self.selection
            .hunk_selections()
            .get(path)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || self.selection.is_selected(path),
                |ss| {
                    ss.iter().any(|s| {
                        s.hunk_index == hunk
                            && s.lines.as_ref().is_none_or(|rs| {
                                rs.iter().any(|r| r.start <= line && line <= r.end)
                            })
                    })
                },
            )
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
    pub(super) fn diff_key(&mut self, code: ratatui_crossterm::crossterm::event::KeyCode) -> bool {
        use ratatui_crossterm::crossterm::event::KeyCode as K;
        let items = self.diff_items();
        let Some(item) = items.get(self.diff_cursor).copied() else {
            return false;
        };
        match code {
            K::Up | K::PageUp => {
                self.diff_cursor =
                    self.diff_cursor
                        .saturating_sub(if code == K::Up { 1 } else { 10 })
            }
            K::Down | K::PageDown => {
                self.diff_cursor =
                    (self.diff_cursor + if code == K::Down { 1 } else { 10 }).min(items.len() - 1)
            }
            K::Char(' ') => self.toggle_diff_item(item),
            K::Right | K::Enter | K::Left => {
                let hunk_index = match item {
                    DiffItem::HunkHeader { hunk_index } | DiffItem::RawLine { hunk_index, .. } => {
                        hunk_index
                    }
                };
                let key = (self.diff_path.clone().unwrap_or_default(), hunk_index);
                if code == K::Left {
                    self.expanded_hunks.remove(&key);
                    self.diff_cursor = self
                        .diff_items()
                        .iter()
                        .position(|i| *i == DiffItem::HunkHeader { hunk_index })
                        .unwrap_or(0);
                } else if matches!(item, DiffItem::HunkHeader { .. }) {
                    self.expanded_hunks.insert(key);
                }
            }
            _ => return false,
        }
        self.track_diff_cursor();
        true
    }
    pub(super) fn track_diff_cursor(&mut self) {
        let row = self.raw_cursor_row(self.diff_width.get());
        self.diff_scroll = row.saturating_sub(3).min(u16::MAX as usize) as u16;
    }
}

impl CommitScreenState {
    pub(super) fn enqueue(&mut self, command: Command) {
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
    pub(super) fn flush(&mut self) {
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
}

impl CommitScreenState {
    pub(crate) fn worktree_root(&self) -> Option<&Path> {
        self.root.as_deref()
    }
    pub(crate) fn focus_message(&mut self) {
        self.focus = CommitFocus::Message;
    }
}
