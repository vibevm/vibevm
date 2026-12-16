//! Bounded requests; replies must never wait for the active screen to drain them.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::mpsc,
};
use vibe_wt::git_client as git;

pub(super) enum Request {
    Query(LogFilter),
    LoadDetails(String),
    JumpRef(String),
    LoadCommitDiff(String),
    CreateTag {
        name: String,
        target_oid: String,
        message: Option<String>,
    },
    DeleteTag(String),
    PreviewUndo,
    RunUndo(String),
}
pub(super) enum Reply {
    Refs(LogRefsSnapshot),
    Batch(Vec<LogCommitRow>),
    Done,
    Details(CommitDetails),
    Jump(String),
    Diff(String),
    Preview(String, String),
    Changed(String, String),
    Error(&'static str, &'static str),
}
pub(super) struct Job {
    pub generation: u64,
    pub root: PathBuf,
    pub cancel: Arc<AtomicBool>,
    pub request: Request,
}
pub(super) struct LogWorker {
    pub tx: mpsc::SyncSender<Job>,
    pub rx: mpsc::Receiver<(u64, Reply)>,
}
impl LogWorker {
    pub fn start() -> std::io::Result<Self> {
        let (tx, jobs) = mpsc::sync_channel::<Job>(8);
        let (out, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("vwt-log-worker".into())
            .spawn(move || {
                for job in jobs {
                    if job.cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let send = |r| out.send((job.generation, r)).is_ok();
                    let mut error = Reply::Error("Operation failed", "Операция не выполнена");
                    let root = &job.root;
                    let result = match job.request {
                        Request::Query(filter) => {
                            let result = stream(root, &filter, &job.cancel, &send);
                            if result.is_err() {
                                send(Reply::Error(
                                    "Cannot load history",
                                    "Не удалось загрузить историю",
                                ));
                            }
                            send(Reply::Done);
                            continue;
                        }
                        Request::LoadDetails(oid) => {
                            error =
                                Reply::Error("Cannot load details", "Не удалось загрузить детали");
                            git::load_commit_details(root, &oid).map(Reply::Details)
                        }
                        Request::JumpRef(q) => {
                            error = Reply::Error("Commit not found", "Коммит не найден");
                            git::resolve_commit_ref(root, &q).map(Reply::Jump)
                        }
                        Request::LoadCommitDiff(oid) => {
                            vibe_wt::git::audit::without_preview_writes(|| {
                                Ok(match patch(root, &oid) {
                                    Some(text) => Reply::Diff(text),
                                    None => Reply::Error(
                                        "Cannot load diff",
                                        "Не удалось загрузить изменения",
                                    ),
                                })
                            })
                        }
                        Request::CreateTag {
                            name,
                            target_oid,
                            message,
                        } => {
                            let short = short(&target_oid);
                            git::create_tag(
                                root,
                                &git::TagCreateOptions {
                                    name: name.clone(),
                                    target: Some(target_oid.clone()),
                                    message,
                                    dry_run: false,
                                },
                            )
                            .map(|_| {
                                Reply::Changed(
                                    format!("Created tag {name} at {short} · Ctrl+Z: undo"),
                                    format!("Создан тег {name} на {short} · Ctrl+Z: отменить"),
                                )
                            })
                        }
                        Request::DeleteTag(name) => git::delete_tag(root, &name, false).map(|_| {
                            Reply::Changed(
                                format!("Deleted tag {name} · Ctrl+Z: undo"),
                                format!("Удалён тег {name} · Ctrl+Z: отменить"),
                            )
                        }),
                        request @ (Request::PreviewUndo | Request::RunUndo(_)) => {
                            let op_id = if let Request::RunUndo(id) = request {
                                Some(id)
                            } else {
                                None
                            };
                            let dry_run = op_id.is_none();
                            error = Reply::Error("Undo unavailable", "Отмена недоступна");
                            vibe_wt::run_undo(
                                root,
                                &vibe_wt::WtEnv::from_process(),
                                &vibe_wt::UndoOptions {
                                    list: false,
                                    op_id,
                                    dry_run,
                                },
                            )
                            .map(|report| {
                                if !dry_run {
                                    return Reply::Changed(
                                        "Operation undone".into(),
                                        "Операция отменена".into(),
                                    );
                                }
                                match report.op_id.filter(|s| !s.trim().is_empty()) {
                                    Some(id) => Reply::Preview(id, report.summary),
                                    None => Reply::Error("Nothing to undo", "Нечего отменять"),
                                }
                            })
                        }
                    };
                    if !send(result.unwrap_or(error)) {
                        break;
                    }
                }
            })?;
        Ok(Self { tx, rx })
    }
}
pub(super) fn stream(
    root: &Path,
    filter: &LogFilter,
    cancel: &AtomicBool,
    send: &dyn Fn(Reply) -> bool,
) -> Result<(), String> {
    let refs = git::load_log_refs(root).map_err(|e| e.to_string())?;
    if cancel.load(Ordering::Acquire) || !send(Reply::Refs(refs)) {
        return Ok(());
    }
    git::stream_log_commits(
        root,
        filter,
        git::LogBatchConfig {
            first_batch: 100,
            next_batch: 500,
        },
        cancel,
        &mut |batch| !cancel.load(Ordering::Acquire) && send(Reply::Batch(batch)),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn patch(root: &Path, oid: &str) -> Option<String> {
    const LIMIT: u64 = 256 * 1024;
    let mut child = Command::new("git")
        .current_dir(root)
        .args([
            "--no-optional-locks",
            "show",
            "--format=",
            "--patch",
            "--stat",
            "--no-ext-diff",
            "--no-textconv",
            oid,
            "--",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut bytes = Vec::new();
    let read = child.stdout.take()?.take(LIMIT + 1).read_to_end(&mut bytes);
    let truncated = bytes.len() > LIMIT as usize;
    if truncated || read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    read.ok()?;
    if truncated {
        bytes.truncate(LIMIT as usize);
        bytes.extend_from_slice(b"\n...");
    } else if !status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
