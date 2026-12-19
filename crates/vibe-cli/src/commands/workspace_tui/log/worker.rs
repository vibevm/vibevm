#![deny(unsafe_code)]
//! Bounded requests; replies must never wait for the active screen to drain them.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use history_ops::{HistoryDangerModal, Rewrite};
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::mpsc,
};
use vibe_wt::{WtResult, git_client as git, replay_core::*};

pub(super) enum Request {
    Fetch,
    Pull(git::PullMode),
    InspectPush,
    Push(git::PushRemoteOptions),
    Query(LogFilter),
    CherryPick(Vec<String>),
    Revert(Vec<String>),
    Reset(String, git::ResetMode, bool, RewriteSafetyReport),
    InspectRewriteSafety(Rewrite),
    WithMessage(Rewrite, String),
    PreviewRebase {
        preview_rev: u64,
        plan: RebasePlan,
    },
    StartRebase(RebasePlan, RewriteSafetyReport),
    ContinueRebase,
    AbortRebase,
    RecoverRebase,
    DiffTwoCommits(String, String),
    DiffCommitVsWt(String),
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
impl Request {
    pub fn is_remote(&self) -> bool {
        matches!(
            self,
            Self::Fetch | Self::Pull(_) | Self::InspectPush | Self::Push(_)
        )
    }
}
pub(super) enum RemoteReply {
    Fetching(String),
    PushPreview(git::PushPreview, Vec<(String, String)>),
    PullConflict(String, String),
    Done(String, String),
    Error(String, String, String),
    Cancelled,
}
pub(super) enum Reply {
    Remote {
        op_id: u64,
        root: PathBuf,
        result: RemoteReply,
    },
    Refs(LogRefsSnapshot),
    RebaseState(
        Option<InteractiveRebaseState>,
        BTreeMap<String, String>,
        Option<String>,
    ),
    Danger(HistoryDangerModal),
    Editor(rebase_modal::RebaseEditorModal),
    Message(Rewrite, String),
    RebasePreview {
        preview_rev: u64,
        preview: Option<RebasePreview>,
    },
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
    pub remote_op_id: Option<u64>,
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
                    if job.remote_op_id.is_none() && job.cancel.load(Ordering::Acquire) {
                        continue;
                    }
                    let send = |r| out.send((job.generation, r)).is_ok();
                    let mut error = Reply::Error("Operation failed", "Операция не выполнена");
                    let root = &job.root;
                    let result = match job.request {
                        request @ (Request::Fetch
                        | Request::Pull(_)
                        | Request::InspectPush
                        | Request::Push(_)) => {
                            if let Some(op_id) = job.remote_op_id {
                                if matches!(request, Request::Fetch) {
                                    send(Reply::Remote {
                                        op_id,
                                        root: root.clone(),
                                        result: RemoteReply::Fetching(configured_remote(root)),
                                    });
                                }
                                let result = remote(root, request, job.cancel);
                                if !send(Reply::Remote {
                                    op_id,
                                    root: job.root,
                                    result,
                                }) {
                                    break;
                                }
                            }
                            continue;
                        }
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
                        Request::DiffTwoCommits(a, b) => {
                            git::diff_two_commits(root, &a, &b).map(diff)
                        }
                        Request::DiffCommitVsWt(a) => {
                            git::diff_commit_vs_worktree(root, &a).map(diff)
                        }
                        Request::InspectRewriteSafety(op) => {
                            vibe_wt::git::audit::without_preview_writes(|| {
                                history_ops::prepare(root, op, None)
                            })
                        }
                        Request::WithMessage(op, msg) => {
                            vibe_wt::git::audit::without_preview_writes(|| {
                                history_ops::prepare(root, op, Some(msg))
                            })
                        }
                        Request::PreviewRebase { preview_rev, plan } => Ok(Reply::RebasePreview {
                            preview_rev,
                            preview: preview_interactive_rebase(root, &plan).ok(),
                        }),
                        Request::CherryPick(ids) => git::cherry_pick_commits(root, &ids, false)
                            .map(|r| history(r, ids.len(), true)),
                        Request::Revert(ids) => git::revert_commits(root, &ids, false)
                            .map(|r| history(r, ids.len(), false)),
                        Request::Reset(id, mode, allow, safety) => verify(root, &id, &safety)
                            .and_then(|_| git::reset_branch(root, &id, mode, allow, false))
                            .map(|_| {
                                Reply::Changed(
                                    "Branch reset · Ctrl+Z: undo".into(),
                                    "Ветка сброшена · Ctrl+Z: отменить".into(),
                                )
                            }),
                        Request::StartRebase(plan, safety) => verify(root, &plan.onto_oid, &safety)
                            .and_then(|_| start_interactive_rebase(root, &plan))
                            .map(|r| changed(Some(r))),
                        action @ (Request::ContinueRebase
                        | Request::AbortRebase
                        | Request::RecoverRebase) => resume(root, action),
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
    let state = session(root).map_err(|e| e.to_string())?;
    let refs = git::load_log_refs(root).map_err(|e| e.to_string())?;
    let mut subjects = BTreeMap::new();
    let mut badge = None;
    if let Some(s) = &state {
        if let Ok(repo) = vibe_wt::RepoContext::discover(root) {
            // Detached HEAD has no branch badge: match the owning checkout by path.
            if let Ok(path) = s.worktree_path.canonicalize() {
                badge = vibe_wt::family::FamilyStore::new(&repo.git_common_dir)
                    .read()
                    .ok()
                    .and_then(|doc| {
                        doc.nodes
                            .values()
                            .find(|n| {
                                Path::new(&n.path).canonicalize().ok().as_ref() == Some(&path)
                            })
                            .map(|n| n.id.clone())
                    })
                    .or_else(|| {
                        repo.list_worktrees()
                            .ok()?
                            .iter()
                            .position(|w| w.path.canonicalize().ok().as_ref() == Some(&path))
                            .map(|i| format!("wt{i}"))
                    });
            }
            for step in &s.steps {
                if cancel.load(Ordering::Acquire) {
                    return Ok(());
                }
                if let Ok(subject) = commit_subject(&repo, &step.oid) {
                    subjects.insert(step.oid.clone(), subject);
                }
            }
        }
    }
    if cancel.load(Ordering::Acquire) || !send(Reply::RebaseState(state, subjects, badge)) {
        return Ok(());
    }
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

pub(super) fn session(root: &Path) -> WtResult<Option<InteractiveRebaseState>> {
    match read_interactive_rebase_state(root)? {
        Some(s) => rebase_modal::owned(root, s),
        None => Ok(None),
    }
}
fn changed(outcome: Option<RebaseOutcome>) -> Reply {
    if let Some(RebaseOutcome::Completed {
        branch,
        input_commits,
        output_commits,
        ..
    }) = outcome
    {
        let branch = branch.trim_start_matches("refs/heads/");
        let noun = if input_commits == 1 {
            "commit"
        } else {
            "commits"
        };
        return Reply::Changed(
            format!("Rebased {branch}: {input_commits} {noun} → {output_commits} · Ctrl+Z: undo"),
            format!(
                "Перебазировано {branch}: {input_commits} → {output_commits} · Ctrl+Z: отменить"
            ),
        );
    }
    Reply::Changed("Rebase updated".into(), "Перебазирование обновлено".into())
}
fn resume(root: &Path, action: Request) -> WtResult<Reply> {
    let Some(s) = session(root)? else {
        return Ok(Reply::Error(
            "No local rebase",
            "Нет местного перебазирования",
        ));
    };
    match (action, rebase_modal::halted(&s)) {
        (Request::ContinueRebase, true) => {
            return continue_interactive_rebase(root).map(|r| changed(Some(r)));
        }
        (Request::AbortRebase, true) => abort_interactive_rebase(root)?,
        (Request::RecoverRebase, false) => {
            return recover_interactive_rebase(root).map(changed);
        }
        _ => {
            return Ok(Reply::Error(
                "Refresh rebase state",
                "Обновите состояние перебазирования",
            ));
        }
    }
    Ok(changed(None))
}
fn verify(root: &Path, onto: &str, expected: &RewriteSafetyReport) -> WtResult<()> {
    let repo = vibe_wt::RepoContext::discover(root)?;
    if inspect_rewrite_safety(&repo, root, onto)? != *expected {
        return Err(vibe_wt::WtError::MergePrecondition {
            reason: "Rewrite targets changed".into(),
        });
    }
    Ok(())
}
fn diff(report: git::CommitDiffReport) -> Reply {
    Reply::Diff(
        report
            .files
            .into_iter()
            .map(|f| f.patch)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}
fn history(r: git::HistoryOpReport, n: usize, pick: bool) -> Reply {
    let (en, ru) = if pick {
        ("Cherry-pick", "Перенос")
    } else {
        ("Revert", "Обратный коммит")
    };
    if r.halted_conflict {
        return Reply::Changed(
            format!("{en} halted on conflict — open [3] Commit to resolve"),
            format!("{ru}: конфликт — откройте [3] Коммит"),
        );
    }
    Reply::Changed(
        format!(
            "{en}ed {} · Ctrl+Z: undo",
            history_ops::count(n, UiLang::En)
        ),
        format!(
            "{ru}: {} · Ctrl+Z: отменить",
            history_ops::count(n, UiLang::Ru)
        ),
    )
}

pub(super) fn commit_subject(repo: &vibe_wt::RepoContext, oid: &str) -> WtResult<String> {
    Ok(read_commit_meta(repo, oid)?
        .message
        .lines()
        .next()
        .unwrap_or_default()
        .into())
}

fn lost_commits(root: &Path, preview: &git::PushPreview) -> Vec<(String, String)> {
    let Some(oid) = &preview.expected_remote_oid else {
        return vec![];
    };
    if preview.behind == 0 {
        return vec![];
    }
    vibe_wt::git::audit::without_preview_writes(|| {
        let range = format!("HEAD..{oid}");
        let args = [
            "--no-optional-locks",
            "log",
            "--format=%h%x1f%s",
            "-n",
            "20",
            &range,
        ];
        let Ok(out) = Command::new("git").current_dir(root).args(args).output() else {
            return Ok(vec![]);
        };
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|line| line.split_once('\x1f'))
            .map(|(id, msg)| (short(id).into(), msg.into()))
            .collect())
    })
    .unwrap_or_default()
}
fn configured_remote(root: &Path) -> String {
    let read = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    read(&["symbolic-ref", "--short", "-q", "HEAD"])
        .and_then(|b| read(&["config", "--get", &format!("branch.{b}.remote")]))
        .unwrap_or_else(|| "origin".into())
}
fn remote(root: &Path, request: Request, cancel: Arc<AtomicBool>) -> RemoteReply {
    use RemoteReply::*;
    if cancel.load(Ordering::Acquire) {
        return Cancelled;
    }
    let exec = vibe_wt::git::remote_exec::RemoteExecOptions {
        cancel: Some(cancel.clone()),
        ..Default::default()
    };
    let (op, remote) = match &request {
        Request::Push(o) => ("Push", o.remote.clone()),
        Request::Fetch => ("Fetch", None),
        Request::Pull(_) => ("Pull", None),
        _ => ("Push", None),
    };
    let result = match request {
        Request::InspectPush => git::preview_push(root, &Default::default()).map(|p| {
            let lost = lost_commits(root, &p);
            PushPreview(p, lost)
        }),
        Request::Fetch => super::fetch::run(root, exec),
        Request::Pull(mode) => git::pull_remote(
            root,
            &git::PullOptions {
                mode,
                exec,
                ..Default::default()
            },
        )
        .map(|r| {
            if r.halted_conflict {
                PullConflict(
                    "Resolve pull conflicts in [3] Commit".into(),
                    "Разрешите конфликты в [3] Коммит".into(),
                )
            } else {
                Done("Pull complete".into(), "Изменения интегрированы".into())
            }
        }),
        Request::Push(mut options) => {
            options.exec = exec;
            git::push_remote(root, &options)
                .map(|_| Done("Push complete".into(), "Изменения отправлены".into()))
        }
        _ => unreachable!(),
    };
    result.unwrap_or_else(|e| {
        let msg = e.to_string();
        if !msg.contains("result uncertain")
            && (cancel.load(Ordering::Acquire) || msg.contains("remote-cancelled"))
        {
            return Cancelled;
        }
        let name = remote.unwrap_or_else(|| configured_remote(root));
        let (en, ru, details) = remote_modal::format_remote_error(op, &name, &e);
        Error(en, ru, details)
    })
}
