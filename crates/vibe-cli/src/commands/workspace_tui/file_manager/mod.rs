#![deny(unsafe_code)]
//! File browsing state, independent of the enclosing terminal and shell.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
mod compare_nodes;
#[cfg(test)]
mod comparison_tests;
mod copy_path;
mod dialog;
mod history_ux;
mod hotlist;
mod input;
mod launchers;
mod live_keys;
mod menu;
mod modals_render;
mod native;
mod ops;
mod ops_guard;
mod pane;
mod panel_view;
mod panelize;
mod render;
pub(super) mod viewer;
pub(crate) use viewer::viewer_diff::{DiffSideSpec, DiffViewer, PairViewer};
#[cfg(test)]
mod w3_local_history_tests;
use super::{
    dir_prober::{AsyncDirProber, Listing, ProbeOwner, Update},
    tui_store::dir_meta_cache::DirMetaCache,
};
use crate::commands::tg_i18n::UiLang;
use crate::commands::tree::tui::ui::editor::{DeletePreflight, HistorySink, NoopHistorySink};
use crate::commands::tree::tui::ui::{DangerModalState, hit_map::HitMap};
pub(super) use ops::FsOp;
#[cfg(test)]
pub(super) use ops::{TransferKind, TransferPlan};
use pane::Pane;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    time::Instant,
};
mod slot_view;
mod state;
use ops::dialogs::SingleLinePrompt as Prompt;
use state::Modal;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    mpsc::{SyncSender, sync_channel},
};
type Reply = SyncSender<ops::ConflictChoice>;
#[derive(Default)]
struct DeleteProgress {
    cancel: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
    deleting: AtomicBool,
}
struct Transfer {
    state: Arc<(AtomicUsize, AtomicUsize, AtomicBool)>,
    conflicts: Receiver<(PathBuf, Reply)>,
}
pub(super) use state::{FileManagerAction, FileManagerMode};
pub(super) struct FileManagerWidget {
    pub(crate) comparison: super::compare_ui::Comparison,
    viewer_keys: super::log::live_keys::LiveKeys,
    keymaps: Option<(vibe_actions::Keymap, vibe_actions::Keymap)>,
    lang: UiLang,
    history_sink: Arc<dyn HistorySink>,
    slot_state: super::slot_engine::DualSlotState,
    owner_banner: Option<String>,
    columns_mode: bool,
    tree_columns: u8,
    column_cache_rev: std::collections::HashMap<PathBuf, u64>,
    #[cfg(test)]
    column_cache_writes: usize,
    column_cache: std::collections::BTreeMap<PathBuf, Vec<(PathBuf, bool)>>,
    dir_sizes: std::collections::HashMap<PathBuf, u64>,
    sizing: Option<(PathBuf, std::thread::JoinHandle<anyhow::Result<u64>>)>,
    shell: Option<(String, Receiver<anyhow::Result<Vec<u8>>>)>,
    preview: Option<char>,
    preview_tabs: bool,
    launchers: Vec<launchers::Launcher>,
    quick: Option<(PathBuf, Receiver<anyhow::Result<viewer::Viewer>>, String)>,
    mode: FileManagerMode,
    panes: [Pane; 2],
    owners: [Option<ProbeOwner>; 2],
    focus: usize,
    prefer_external_md: bool,
    host_focused: bool,
    transfer: Option<Transfer>,
    delete_progress: Option<Arc<DeleteProgress>>,
    cmdline: Prompt,
    cmdline_active: bool,
    modal: Modal,
    hits: HitMap,
    last_click: Option<(Instant, PathBuf)>,
    pub status: String,
    op: Option<Receiver<anyhow::Result<String>>>,
    compare: Option<Receiver<anyhow::Result<PathBuf>>>,
}
impl FileManagerWidget {
    #[allow(dead_code)]
    #[cfg(test)]
    pub(super) fn test_viewer(&mut self, path: PathBuf) {
        self.modal = Modal::Viewer(viewer::Viewer::start(path).recv().unwrap().unwrap());
    }
    pub(super) fn viewer_mut(&mut self) -> Option<&mut viewer::Viewer> {
        if let Modal::Viewer(v) = &mut self.modal {
            Some(v)
        } else {
            None
        }
    }
    pub(crate) fn set_history_sink(&mut self, sink: Arc<dyn HistorySink>) {
        self.history_sink = sink;
    }
    pub(crate) fn history_sink(&self) -> Arc<dyn HistorySink> {
        Arc::clone(&self.history_sink)
    }
    pub(crate) fn focus_path_on_load(&mut self, path: PathBuf) {
        self.panes[self.focus].pending_focus = Some(path);
    }
    pub(crate) fn focus_index(&self) -> usize {
        self.focus
    }
    pub(crate) fn set_focus_index(&mut self, index: usize) {
        self.focus = if self.mode == FileManagerMode::DualPane {
            index.min(1)
        } else {
            0
        };
        self.sync_slots();
    }
    #[cfg(test)]
    pub(crate) fn set_busy_for_test(&mut self) {
        let (_tx, rx) = std::sync::mpsc::channel();
        self.op = Some(rx);
    }
    pub fn new(mode: FileManagerMode, left: PathBuf, right: Option<PathBuf>) -> Self {
        Self {
            comparison: Default::default(),
            viewer_keys: Default::default(),
            keymaps: None,
            lang: UiLang::En,
            history_sink: Arc::new(NoopHistorySink),
            slot_state: super::slot_engine::DualSlotState::for_files(
                left.clone(),
                right.clone().unwrap_or_else(|| left.clone()),
            ),
            owner_banner: None,
            columns_mode: false,
            tree_columns: 2,
            column_cache_rev: Default::default(),
            #[cfg(test)]
            column_cache_writes: 0,
            column_cache: Default::default(),
            dir_sizes: Default::default(),
            sizing: None,
            shell: None,
            preview: None,
            preview_tabs: true,
            launchers: Vec::new(),
            quick: None,
            mode,
            owners: [Some(ProbeOwner::FilesLeft), Some(ProbeOwner::FilesRight)],
            panes: [Pane::new(left.clone()), Pane::new(right.unwrap_or(left))],
            focus: 0,
            prefer_external_md: false,
            host_focused: true,
            transfer: None,
            delete_progress: None,
            cmdline: Prompt::new(String::new()),
            cmdline_active: false,
            modal: Modal::None,
            hits: Default::default(),
            last_click: None,
            status: String::new(),
            op: None,
            compare: None,
        }
    }
    pub(super) fn prefer_external_md(&self) -> bool {
        self.prefer_external_md
    }
    #[cfg(test)]
    pub(super) fn set_prefer_external_md(&mut self, v: bool) {
        self.prefer_external_md = v;
    }
    pub(crate) fn set_host_focused(&mut self, focused: bool) {
        self.host_focused = focused;
    }

    pub(crate) fn with_probe_owner(mut self, left: ProbeOwner, right: Option<ProbeOwner>) -> Self {
        self.owners = [Some(left), right];
        self
    }
    pub(crate) fn is_busy(&self) -> bool {
        self.comparison.busy()
            || self.shell.is_some()
            || self.sizing.is_some()
            || self.op.is_some()
            || self.compare.is_some()
            || matches!(self.modal, Modal::Loading(_))
            || matches!(&self.modal,Modal::Diff(d) if d.busy())
    }
    pub(crate) fn retarget_left(&mut self, dir: PathBuf) -> bool {
        if self.is_busy() {
            return false;
        }
        self.dir_sizes.clear();
        self.panes[0].enter(dir);
        self.focus = 0;
        self.cmdline_active = false;
        self.cmdline = Prompt::new(String::new());
        self.comparison.reset();
        self.modal = Modal::None;
        self.hits.clear();
        self.last_click = None;
        self.status.clear();
        self.sync_slots();
        true
    }
    pub(crate) fn retarget_dual(&mut self, left: PathBuf, right: PathBuf) -> bool {
        if !self.retarget_left(left) {
            return false;
        }
        self.panes[1].enter(right);
        self.mode = FileManagerMode::DualPane;
        self.sync_slots();
        true
    }
    pub(super) fn active_root(&self) -> &Path {
        self.root(self.focus)
    }
    pub fn root(&self, index: usize) -> &Path {
        &self.panes[index].root
    }
    pub fn mouse_hit(&self, e: &ratatui_crossterm::crossterm::event::Event) -> bool {
        matches!(e,ratatui_crossterm::crossterm::event::Event::Mouse(m) if self.hits.hit(m.column,m.row).is_some())
    }
    pub fn captures(&self) -> bool {
        self.comparison.active()
            || self.cmdline_active
            || self.delete_progress.is_some()
            || self.transfer.is_some()
            || !matches!(self.modal, Modal::None)
    }
    pub(super) fn configure_preview(&mut self, prefs: &vibe_settings::resolver::ResolvedPrefs) {
        self.launchers = launchers::local(prefs);
        self.preview_tabs = prefs
            .get("agents.general.preview_tabs")
            .and_then(toml::Value::as_bool)
            .unwrap_or(true);
    }
    fn preview_click(&mut self, dir: bool) {
        if !dir && self.preview_tabs && self.preview.is_none() {
            self.preview = Some('q');
        }
    }
    pub(super) fn appearance(&mut self, hidden: bool, ignored: bool, follow: bool) {
        for p in &mut self.panes {
            p.hidden = hidden;
            p.hide_ignored = !ignored;
            p.follow_dirs = follow;
        }
    }
    pub fn refresh(&mut self) {
        for p in &mut self.panes {
            if p.panelized {
                p.enter(p.root.clone());
                continue;
            }
            // Do not wait for the next async listing. Keep dangling links and
            // marks that could not be checked due to a transient I/O error.
            p.marks.retain(|path| !matches!(path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound));
            p.generation = p.generation.wrapping_add(1);
            p.pending = true;
        }
        self.hits.clear();
    }
    pub fn visible_probe_requests(&mut self, prober: &mut AsyncDirProber) {
        for (i, p) in self.panes.iter_mut().enumerate() {
            if p.pending
                && (i == 0 || self.mode == FileManagerMode::DualPane)
                && let Some(owner) = self.owners[i]
                && prober.submit(
                    owner,
                    p.generation,
                    Listing::Explorer(p.root.clone(), p.hide_ignored, p.follow_dirs),
                )
            {
                p.pending = false;
            }
        }
    }
    pub fn apply_probe_updates(&mut self, owner: ProbeOwner, update: Update) {
        let Some(i) = self.owners.iter().position(|id| *id == Some(owner)) else {
            return;
        };
        let p = &mut self.panes[i];
        if p.pending || p.panelized {
            return;
        }
        match update {
            Update::Files(rows, more) => {
                p.update(rows, more);
                p.listing_rev = pane::next_listing_rev();
                self.hits.clear()
            }
            Update::EntryMeta(batch) => {
                p.meta.extend(batch);
                if matches!(p.sort, pane::SortKey::Size | pane::SortKey::MTime) {
                    p.sort_rows();
                    self.hits.clear()
                }
            }
            Update::Error(e) => {
                p.update(Vec::new(), false);
                p.listing_rev = 0;
                self.status = e
            }
            _ => {}
        }
    }
    pub fn execute(&mut self, op: FsOp, root: PathBuf) {
        let sink = self.history_sink();
        let lang = self.lang;
        if !self.is_busy() && matches!(op, FsOp::Delete(_)) {
            self.delete_progress = Some(Arc::default());
        }
        let progress = self.delete_progress.clone();
        self.start_op(root, move |roots| {
            op.run_with_progress(roots, sink.as_ref(), lang, progress.as_deref())
        });
    }
    pub(super) fn execute_transfer(&mut self, plan: ops::TransferPlan, root: PathBuf) {
        if self.is_busy() {
            self.status = "Operation in progress".into();
            return;
        }
        let (tx, conflicts) = sync_channel(1);
        let state = Arc::new((0.into(), plan.1.len().into(), false.into()));
        self.transfer = Some(Transfer {
            state: state.clone(),
            conflicts,
        });
        let sink = self.history_sink();
        self.start_op(root, move |roots| {
            plan.run_with_sink(
                roots,
                &state.2,
                |dst| {
                    let (reply, rx) = sync_channel(1);
                    if tx.send((dst.to_owned(), reply)).is_err() {
                        return ops::ConflictChoice::Abort;
                    }
                    rx.recv().unwrap_or(ops::ConflictChoice::Abort)
                },
                |done, total| {
                    state.0.store(done, Relaxed);
                    state.1.store(total, Relaxed);
                },
                false,
                sink.as_ref(),
            )?;
            Ok("Transfer complete".into())
        });
    }
    fn start_op(
        &mut self,
        root: PathBuf,
        run: impl FnOnce(&[PathBuf]) -> anyhow::Result<String> + Send + 'static,
    ) {
        if self.is_busy() {
            self.status = "Operation in progress".into();
            return;
        }
        let roots = [root, self.root(0).into(), self.root(1).into()];
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.op = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(run(&roots));
        });
    }
    pub(super) fn execute_shell_cmd(&mut self, cwd: PathBuf, cmd: String) {
        if self.is_busy() {
            self.status = "Operation in progress".into();
            return;
        }
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.shell = Some((format!("$ {cmd}"), rx));
        let sink = self.history_sink();
        std::thread::spawn(move || {
            let _ = tx.send(ops::run_shell_command_with_sink(&cwd, &cmd, sink.as_ref()));
        });
    }
    #[cfg(test)]
    pub(crate) fn wait_diff(&mut self) {
        if let Modal::Diff(d) = &mut self.modal {
            d.wait_ready();
        }
    }
    pub fn tick(&mut self) -> bool {
        if let Modal::Diff(d) = &mut self.modal
            && d.poll()
        {
            return true;
        }
        let mut changed = self.comparison.poll();
        if let Modal::Viewer(v) = &mut self.modal {
            changed = v.poll_scan();
        }
        if let Modal::Find(find) = &mut self.modal {
            changed = find.tick();
        }
        if let Some((title, rx)) = &self.shell
            && let Ok(result) = rx.try_recv()
        {
            match result {
                Ok(out) => {
                    self.modal = Modal::Viewer(viewer::Viewer::from_bytes(title.clone(), out))
                }
                Err(e) => self.status = e.to_string(),
            }
            self.shell = None;
            self.refresh();
            changed = true;
        }
        if self
            .sizing
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
            && let Some((path, job)) = self.sizing.take()
        {
            self.status = match job.join() {
                Ok(Ok(bytes)) => {
                    self.dir_sizes.insert(path, bytes);
                    format!("Dir size: {bytes} B")
                }
                Ok(Err(e)) => e.to_string(),
                Err(_) => "Sizing failed".into(),
            };
            changed = true;
        }
        if self.preview == Some('q') {
            let path = self.panes[self.focus].selected().map(|r| &r.0);
            if self.quick.as_ref().map(|v| &v.0) != path {
                self.quick =
                    path.map(|p| (p.clone(), viewer::Viewer::start(p.clone()), String::new()));
                changed = true;
            }
            if let Some((_, rx, text)) = &mut self.quick
                && let Ok(v) = rx.try_recv()
            {
                *text = v.map_or_else(|e| e.to_string(), |v| v.text);
                changed = true;
            }
        }
        if let Modal::Loading(rx) = &self.modal
            && let Ok(result) = rx.try_recv()
        {
            self.modal = match result {
                Ok(v) => Modal::Viewer(v),
                Err(e) => {
                    self.status = e.to_string();
                    Modal::None
                }
            };
            changed = true
        }
        if let Some(t) = &self.transfer {
            changed = true;
            if let Ok((path, reply_tx)) = t.conflicts.try_recv() {
                self.hits.clear();
                if !t.state.2.load(Relaxed) {
                    self.modal = Modal::Conflict {
                        path,
                        reply_tx,
                        selected: 0,
                    };
                }
            }
        }
        if let Some(rx) = &self.op
            && let Ok(result) = rx.try_recv()
        {
            self.status = result.unwrap_or_else(|e| format!("{e:#}"));
            self.op = None;
            self.transfer = None;
            self.delete_progress = None;
            self.refresh();
            changed = true
        }
        if let Some(rx) = &self.compare
            && let Ok(result) = rx.try_recv()
        {
            self.compare = None;
            match result {
                Ok(p) => self.panes[1 - self.focus].enter(p),
                Err(e) => self.status = e.to_string(),
            };
            changed = true
        }
        self.sync_slots();
        changed || self.delete_progress.is_some()
    }
}

#[cfg(test)]
mod tests;

#[test]
fn wtw1_busy_retarget_keeps_receiver_and_both_roots() {
    let mut files = FileManagerWidget::new(FileManagerMode::DualPane, "a".into(), Some("b".into()))
        .with_probe_owner(ProbeOwner::EmbeddedLeft, None);
    let (tx, rx) = std::sync::mpsc::channel();
    files.op = Some(rx);
    assert!(files.is_busy());
    assert!(!files.retarget_left("x".into()));
    assert!(!files.retarget_dual("x".into(), "y".into()));
    assert_eq!(
        (files.root(0), files.root(1)),
        (Path::new("a"), Path::new("b"))
    );
    tx.send(Ok("done".into())).unwrap();
    assert!(files.tick());
    assert_eq!(files.status, "done");
    assert!(!files.is_busy());
    assert!(files.retarget_left("c".into()));
    assert_eq!(
        (files.root(0), files.root(1)),
        (Path::new("c"), Path::new("b"))
    );
    assert!(files.retarget_dual("x".into(), "y".into()));
    assert_eq!(
        (files.root(0), files.root(1)),
        (Path::new("x"), Path::new("y"))
    );
    files.panes[0].pending = false;
    files.apply_probe_updates(ProbeOwner::FilesLeft, Update::Error("wrong".into()));
    assert!(files.status.is_empty());
    files.apply_probe_updates(ProbeOwner::EmbeddedLeft, Update::Error("embedded".into()));
    assert_eq!(files.status, "embedded");
}

#[cfg(test)]
mod tests_parity;
#[cfg(test)]
mod tests_w1_hotspots;

#[cfg(test)]
impl FileManagerWidget {
    pub(super) fn atlas_files(&mut self, embedded: bool, viewer: bool) {
        let root = PathBuf::from(if embedded {
            "/tmp/vwt-uis/atlas/"
        } else {
            "/tmp/vwt-uis/atlas"
        });
        for (i, p) in self.panes.iter_mut().enumerate() {
            *p = pane::Pane::new(root.clone());
            let mut meta = std::collections::HashMap::new();
            let rows = [
                ("atlas.rs", 4085),
                ("changes.md", 315),
                ("guide.md", 1292),
                ("routes.csv", 19),
            ]
            .into_iter()
            .map(|(name, size)| {
                let path = root.join(name);
                meta.insert(
                    path.clone(),
                    super::dir_prober::FileEntryMeta {
                        size,
                        mtime_secs: 1797636000,
                        ..Default::default()
                    },
                );
                (path, false)
            })
            .collect();
            p.update(rows, false);
            p.meta = meta;
            p.cursor = if !embedded && i == 0 { 2 } else { 1 };
        }
        if viewer {
            let text = "- Bootstrap route planner\n- Read the regional timetable\n- Validate station names\n- Reject empty transfers\n- Resolve platform numbers\n- Export the station list\n- Cache timetable lookups\n- Add city aliases\n- Filter inactive routes\n- Prefer express trains\n- Sort departures by time\n- Keep invalid stops out of results\n";
            self.modal = Modal::Viewer(viewer::Viewer::from_bytes(
                "/tmp/vwt-uis/atlas/changes.md".into(),
                text.as_bytes().to_vec(),
            ));
        }
    }
}

#[cfg(test)]
mod shell_tests;
