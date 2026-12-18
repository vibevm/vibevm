//! Workspace adapter: only the destructive-operation barrier waits for storage.
#![deny(unsafe_code)]
use crate::commands::tree::tui::ui::editor::{
    DeletePreflight, HistoryEvent, HistoryOpKind as Op, HistorySink, PreDeleteReport,
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
use vibe_reflink::is_symlink_or_junction;
use vibe_wt::{
    RepoContext, WtEnv,
    local_history::{
        HistoryPrefs, HistoryReason as Reason, LocalHistoryStore as Store, RecordRequest,
    },
    secret_filter::is_secret_path,
};

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Route {
    root: PathBuf,
    common: Option<PathBuf>,
}
impl Route {
    fn resolve(path: &Path) -> Result<(Self, PathBuf)> {
        let abs = std::path::absolute(path)?;
        let parent = abs.parent().context("missing history parent")?;
        let ancestors: Vec<_> = parent.ancestors().collect();
        for dir in ancestors.into_iter().rev().filter(|p| p.has_root()) {
            ensure!(
                !is_symlink_or_junction(&fs::symlink_metadata(dir)?),
                "symlink in history path"
            );
        }
        let parent = parent.canonicalize()?;
        let file = parent.join(abs.file_name().context("missing history filename")?);
        let route = match RepoContext::discover(&parent) {
            Ok(repo) => Self {
                root: repo.worktree_root.context("no worktree")?.canonicalize()?,
                common: Some(repo.git_common_dir),
            },
            Err(err) => {
                ensure!(
                    !parent.ancestors().any(|p| p.join(".git").exists()),
                    "{err}"
                );
                Self {
                    root: parent,
                    common: None,
                }
            }
        };
        route.root.to_str().context("invalid worktree path")?;
        let rel = file.strip_prefix(&route.root)?.to_owned();
        Ok((route, rel))
    }
    fn key(&self) -> &str {
        self.root.to_str().expect("validated root")
    }
    fn open(&self, env: &WtEnv) -> Result<Store> {
        // Opening the store can normalize private directory permissions. Respect
        // an existing read-only store before attempting that initialization.
        let root = match &self.common {
            Some(dir) => Some(dir.join("vwt/history")),
            None => env
                .xdg_data_home
                .clone()
                .or_else(|| env.home.as_ref().map(|p| p.join(".local/share")))
                .map(|p| p.join("vwt/history/nogit")),
        };
        if let Some(root) = root
            && root.try_exists()?
        {
            ensure!(
                !fs::metadata(root)?.permissions().readonly(),
                "read-only history store"
            );
        }
        let prefs = HistoryPrefs::default();
        Ok(match &self.common {
            Some(dir) => Store::open_git(dir, prefs)?,
            None => Store::open_nogit(env, prefs)?,
        })
    }
    // Check an entire directory at once, with NUL delimiters for unusual names.
    fn ignored_batch(&self, paths: &[PathBuf]) -> Result<BTreeSet<PathBuf>> {
        use std::{io::Write, process::Stdio};
        if self.common.is_none() || HistoryPrefs::default().include_gitignored || paths.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut input = Vec::new();
        for path in paths {
            if let Some(text) = path.to_str() {
                input.extend_from_slice(text.replace(std::path::MAIN_SEPARATOR, "/").as_bytes());
                input.push(0);
            }
        }
        let mut child = Command::new("git")
            .current_dir(&self.root)
            .args(["check-ignore", "--stdin", "-z"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut stdin = child.stdin.take().context("missing git stdin")?;
        let writer = std::thread::spawn(move || stdin.write_all(&input));
        let out = child.wait_with_output()?;
        writer
            .join()
            .map_err(|_| anyhow::anyhow!("git input failed"))??;
        ensure!(
            matches!(out.status.code(), Some(0 | 1)),
            "git check-ignore failed"
        );
        Ok(std::str::from_utf8(&out.stdout)?
            .split_terminator(char::from(0))
            .map(PathBuf::from)
            .collect())
    }
    fn ignored(&self, rel: &Path) -> Result<bool> {
        if self.common.is_none() || HistoryPrefs::default().include_gitignored {
            return Ok(false);
        }
        let out = Command::new("git")
            .current_dir(&self.root)
            .args(["check-ignore", "-q", "--"])
            .arg(rel)
            .output()?;
        match out.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => anyhow::bail!("git check-ignore failed for {}", rel.display()),
        }
    }
}

enum Message {
    Event(HistoryEvent),
    Barrier(mpsc::SyncSender<()>),
}
pub(super) struct LocalHistorySink {
    env: WtEnv,
    tx: mpsc::Sender<Message>,
}
impl LocalHistorySink {
    pub(super) fn new() -> Self {
        Self::with_env(WtEnv::from_process())
    }
    pub(super) fn with_env(env: WtEnv) -> Self {
        let (tx, rx) = mpsc::channel();
        let worker = env.clone();
        std::thread::spawn(move || {
            for msg in rx {
                match msg {
                    Message::Event(event) => {
                        let _ = persist(&worker, event);
                    }
                    Message::Barrier(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        Self { tx, env }
    }
    fn capture(
        &self,
        paths: &[PathBuf],
        cancel: &AtomicBool,
        on_progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<PreDeleteReport> {
        self.flush();
        let mut groups = BTreeMap::<Route, Vec<PathBuf>>::new();
        for path in paths {
            ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
            let (route, rel) = Route::resolve(path)?;
            groups.entry(route).or_default().push(rel);
        }
        let mut report = PreDeleteReport {
            op_id: format!(
                "delete-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos()
            ),
            ..Default::default()
        };
        let mut completed = 0;
        for (route, targets) in groups {
            ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
            let store = route.open(&self.env)?;
            let failure = std::cell::RefCell::new(None);
            let result = store.capture_before_delete_tree_with_progress(
                &route.root,
                route.key(),
                &targets,
                &report.op_id,
                &|rel| {
                    route.ignored(rel).unwrap_or_else(|err| {
                        failure.replace(Some(err));
                        true
                    })
                },
                cancel,
                &mut |done, total| on_progress(completed + done, completed + total),
            )?;
            completed += result.saved_files;
            if let Some(err) = failure.into_inner() {
                return Err(err);
            }
            report.saved_files += result.saved_files;
            report.excluded_secrets += result.excluded_secrets;
            report.excluded_too_large += result.excluded_too_large;
            report.excluded_gitignored += result.excluded_gitignored;
            if result.saved_files > 0 {
                report.restore_command = Some(if paths.len() > 1 {
                    "vwt history deleted".into()
                } else {
                    let rel = argument(&targets[0]);
                    if fs::symlink_metadata(&paths[0])?.is_dir() {
                        format!("vwt history deleted {rel}")
                    } else {
                        format!("vwt history restore {rel} 1")
                    }
                });
            }
        }
        Ok(report)
    }
}
fn argument(path: &Path) -> String {
    let text = path.to_string_lossy();
    if text.starts_with('-') {
        return argument(&Path::new(".").join(path));
    }
    if text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"-._/".contains(&b))
    {
        text.into_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}
impl Drop for LocalHistorySink {
    fn drop(&mut self) {
        self.flush();
    }
}
impl HistorySink for LocalHistorySink {
    fn record(&self, event: HistoryEvent) {
        let _ = self.tx.send(Message::Event(event));
    }
    fn flush(&self) {
        let (tx, rx) = mpsc::sync_channel(0);
        if self.tx.send(Message::Barrier(tx)).is_ok() {
            let _ = rx.recv();
        }
    }
    fn capture_before_delete(&self, paths: &[PathBuf]) -> Result<PreDeleteReport, String> {
        self.capture_before_delete_cancellable(paths, &AtomicBool::new(false), &|_, _| {})
    }
    fn capture_before_delete_cancellable(
        &self,
        paths: &[PathBuf],
        cancel: &AtomicBool,
        on_progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<PreDeleteReport, String> {
        self.capture(paths, cancel, on_progress)
            .map_err(|e| e.to_string())
    }
    fn preflight_delete(&self, paths: &[PathBuf]) -> DeletePreflight {
        let mut report = DeletePreflight::default();
        let mut seen = BTreeSet::new();
        for path in paths {
            let Ok((route, target)) = Route::resolve(path) else {
                report.omitted += 1;
                continue;
            };
            let mut pending = vec![vec![target]];
            while let Some(batch) = pending.pop() {
                let ignored = route.ignored_batch(&batch);
                let mut children = Vec::new();
                for rel in batch {
                    let file = route.root.join(&rel);
                    if !seen.insert(file.clone()) {
                        continue;
                    }
                    let Ok(meta) = fs::symlink_metadata(&file) else {
                        report.omitted += 1;
                        continue;
                    };
                    if is_symlink_or_junction(&meta) {
                        report.skipped_symlinks += 1;
                        continue;
                    }
                    if meta.is_file() {
                        report.total_files += 1;
                    }
                    let list = if is_secret_path(&rel) {
                        &mut report.excluded_secrets
                    } else if ignored.as_ref().map_or_else(
                        |_| route.ignored(&rel).unwrap_or(true),
                        |set| set.contains(&rel),
                    ) {
                        &mut report.excluded_gitignored
                    } else if meta.is_dir() {
                        match fs::read_dir(&file) {
                            Ok(entries) => {
                                for entry in entries {
                                    match entry {
                                        Ok(e) => children.push(rel.join(e.file_name())),
                                        Err(_) => report.omitted += 1,
                                    }
                                }
                            }
                            Err(_) => report.omitted += 1,
                        };
                        continue;
                    }
                    // The tree store applies the binary limit to text too; metadata suffices.
                    else if meta.len() > HistoryPrefs::default().max_delete_binary_bytes {
                        &mut report.excluded_too_large
                    } else {
                        continue;
                    };
                    if list.len() < 10 {
                        list.push(file)
                    } else {
                        report.omitted += 1
                    }
                }
                if !children.is_empty() {
                    pending.push(children);
                }
            }
        }
        report
    }
}
fn persist(env: &WtEnv, event: HistoryEvent) -> Result<()> {
    use HistoryEvent::*;
    let (path, bytes, reason) = match event {
        Opened { path, bytes, .. } => (path, bytes, Reason::Open),
        Saved { path, bytes, .. } => (path, bytes, Reason::Save),
        ExternalChange { path, bytes, .. } => (path, bytes, Reason::ExternalChange),
        OpOutcome {
            op: Op::Rename | Op::Move,
            path: Some(src),
            dst: Some(dst),
            committed: true,
            op_id,
        } => {
            let (from, old) = Route::resolve(&src)?;
            let (to, new) = Route::resolve(&dst)?;
            if from == to {
                from.open(env)?
                    .record_rename(from.key(), &old, &new, &op_id)?;
            } else if from.common == to.common {
                from.open(env)?
                    .record_move(from.key(), &old, to.key(), &new, &op_id)?;
            }
            return Ok(());
        }
        PreExternalOp {
            path: Some(path),
            op,
            op_id,
            label,
            ..
        } => {
            let (route, rel) = Route::resolve(&path)?;
            if !is_secret_path(&rel) && !route.ignored(&rel)? {
                // Never persist shell text: command lines can contain credentials.
                let (reason, label) = if op == Op::Shell {
                    (Reason::Shell, "shell")
                } else {
                    (Reason::ExternalCommand, label.as_str())
                };
                route.open(env)?.record_marker(
                    route.key(),
                    op_id.as_deref(),
                    reason,
                    Some(label),
                )?;
            }
            return Ok(());
        }
        _ => return Ok(()),
    };
    if let (Some(path), Some(bytes)) = (path, bytes) {
        let (route, rel) = Route::resolve(&path)?;
        if !is_secret_path(&rel) && !route.ignored(&rel)? {
            route.open(env)?.record_bytes(RecordRequest {
                worktree_key: route.key(),
                rel_path: &rel,
                bytes: &bytes,
                reason,
                label: None,
                op_id: None,
                is_delete: false,
            })?;
        }
    }
    Ok(())
}
#[cfg(test)]
#[path = "local_history_sink_tests.rs"]
mod local_history_sink_tests;
