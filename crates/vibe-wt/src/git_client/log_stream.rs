specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::tags::{TagEntry, target_dir};
use super::{git, invalid, optional_git};
use crate::family::FamilyStore;
use crate::{RepoContext, WtResult};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
    sync::atomic::{AtomicBool, Ordering},
};
use std::{
    path::Path,
    process::{Command, Stdio},
};
/// LogFilter for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::LogFilter> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct LogFilter {
    pub branches: Vec<String>,
    pub only_my_family: bool,
    pub author: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub grep: Option<String>,
    pub paths: Vec<String>,
    pub max_count: Option<usize>,
}
/// LogBatchConfig for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::LogBatchConfig> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogBatchConfig {
    pub first_batch: usize,
    pub next_batch: usize,
}
/// LogCommitRow for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::LogCommitRow> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogCommitRow {
    pub oid: String,
    pub short_oid: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    pub author_timestamp: i64,
    pub subject: String,
}
/// LogRefKind for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::LogRefKind> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Copy)]
pub enum LogRefKind {
    Head,
    LocalBranch,
    RemoteBranch,
    Tag,
}
/// LogRefDecoration for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::LogRefDecoration> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogRefDecoration {
    pub ref_name: String,
    pub short_name: String,
    pub kind: LogRefKind,
    pub target_oid: String,
    pub place_badge: Option<String>,
}
/// LogRefsSnapshot for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::LogRefsSnapshot> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogRefsSnapshot {
    pub head_oid: Option<String>,
    pub head_branch: Option<String>,
    pub by_oid: BTreeMap<String, Vec<LogRefDecoration>>,
    pub tags: Vec<TagEntry>,
}
/// CommitFileChange for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::CommitFileChange> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitFileChange {
    pub status: String,
    pub path: String,
    pub old_path: Option<String>,
}
/// CommitDetails for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::CommitDetails> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitDetails {
    pub oid: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    pub author_timestamp: i64,
    pub committer_name: String,
    pub committer_email: String,
    pub committer_timestamp: i64,
    pub subject: String,
    pub body: String,
    pub files: Vec<CommitFileChange>,
    pub contained_in_branches: Vec<String>,
    pub contained_in_tags: Vec<String>,
}
impl Default for LogBatchConfig {
    fn default() -> Self {
        Self {
            first_batch: 100,
            next_batch: 500,
        }
    }
}
fn validate(query: &str) -> WtResult<()> {
    if query.trim().is_empty() || query.starts_with('-') || query.contains('\0') {
        return Err(invalid("invalid revision"));
    }
    Ok(())
}
/// Resolve a revision, peeling annotated tags.
/// ```
/// let _ = vibe_wt::git_client::resolve_commit_ref;
/// ```
pub fn resolve_commit_ref(root: &Path, query: &str) -> WtResult<String> {
    crate::git::audit::without_preview_writes(|| {
        validate(query)?;
        let repo = RepoContext::discover(root)?;
        let oid = repo.git_checked(
            &target_dir(&repo),
            &[
                "--no-optional-locks",
                "rev-parse",
                "--verify",
                &format!("{query}^{{commit}}"),
            ],
        )?;
        if oid.len() != 40 || !oid.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalid("invalid commit OID"));
        }
        Ok(oid)
    })
}
fn command(repo: &RepoContext, root: &Path, f: &LogFilter) -> WtResult<Command> {
    let mut cmd = Command::new("git");
    for k in crate::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(k);
    }
    cmd.current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args([
            "--no-optional-locks",
            "log",
            "--topo-order",
            "--parents",
            "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1e",
        ]);
    for (key, value) in [
        ("author", &f.author),
        ("since", &f.since),
        ("until", &f.until),
        ("grep", &f.grep),
    ] {
        if let Some(v) = value {
            cmd.arg(format!("--{key}={v}"));
        }
    }
    if f.grep.is_some() {
        cmd.arg("--regexp-ignore-case");
    }
    if let Some(n) = f.max_count {
        cmd.arg(format!("--max-count={n}"));
    }
    for b in &f.branches {
        validate(b)?;
        if b.starts_with('^') || b.contains("..") || b.contains(':') {
            return Err(invalid("expected a ref, not a revision range"));
        }
    }
    if f.only_my_family {
        let doc = FamilyStore::new(&repo.git_common_dir).read()?;
        let mut branches = Vec::new();
        for node in doc.nodes.values() {
            if let Some(b) = &node.branch {
                validate(b)?;
                branches.push(format!(
                    "refs/heads/{}",
                    crate::family::display_branch_name(b)
                ));
            }
        }
        if doc.nodes.is_empty() {
            branches.push("HEAD".into());
        }
        branches.retain(|b| {
            f.branches.is_empty()
                || f.branches
                    .iter()
                    .any(|q| q == b || q == crate::family::display_branch_name(b))
        });
        if branches.is_empty() {
            cmd.arg("--max-count=0");
        } else {
            cmd.args(branches);
        }
    } else if f.branches.is_empty() {
        cmd.args(["--branches", "--remotes", "--tags"]);
    } else {
        cmd.args(&f.branches);
    }
    cmd.arg("--").args(&f.paths);
    Ok(cmd)
}
fn parse_row(raw: &[u8]) -> WtResult<LogCommitRow> {
    let text = String::from_utf8_lossy(raw);
    let fields: Vec<_> = text.splitn(6, '\x1f').collect();
    let [oid, parents, name, email, time, subject] = fields.as_slice() else {
        return Err(invalid("malformed log record"));
    };
    if oid.len() != 40 || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("malformed log OID"));
    }
    Ok(LogCommitRow {
        oid: oid.to_string(),
        short_oid: oid[..7].into(),
        parents: parents.split_whitespace().map(str::to_owned).collect(),
        author_name: name.to_string(),
        author_email: email.to_string(),
        author_timestamp: time.parse().map_err(invalid)?,
        subject: subject.to_string(),
    })
}
fn drain(mut stderr: impl Read) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stderr.by_ref().take(65536).read_to_end(&mut bytes)?;
    std::io::copy(&mut stderr, &mut std::io::sink())?;
    Ok(bytes)
}
/// Return the number of delivered rows, including a batch declined by the receiver.
/// ```
/// let _ = vibe_wt::git_client::stream_log_commits;
/// ```
pub fn stream_log_commits(
    root: &Path,
    filter: &LogFilter,
    config: LogBatchConfig,
    cancel: &AtomicBool,
    on_batch: &mut dyn FnMut(Vec<LogCommitRow>) -> bool,
) -> WtResult<usize> {
    crate::git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(root)?;
        let root = target_dir(&repo);
        let mut child = command(&repo, &root, filter)?.spawn().map_err(invalid)?;
        let mut total = 0;
        let result = std::thread::scope(|scope| {
            let stderr = child
                .stderr
                .take()
                .ok_or_else(|| invalid("missing stderr"))?;
            let reader = std::thread::Builder::new()
                .spawn_scoped(scope, move || drain(stderr))
                .map_err(invalid)?;
            let consume = (|| -> WtResult<bool> {
                let stdout = child
                    .stdout
                    .take()
                    .ok_or_else(|| invalid("missing stdout"))?;
                let mut batch = Vec::new();
                let mut limit = config.first_batch.max(1);
                for record in BufReader::new(stdout).split(0x1e) {
                    if cancel.load(Ordering::Acquire) {
                        return Ok(false);
                    }
                    let raw = record.map_err(invalid)?;
                    let data = raw
                        .strip_prefix(b"\r\n")
                        .or_else(|| raw.strip_prefix(b"\n"))
                        .unwrap_or(&raw);
                    if data.is_empty() {
                        continue;
                    }
                    batch.push(parse_row(data)?);
                    if batch.len() == limit {
                        total += batch.len();
                        if !on_batch(std::mem::take(&mut batch)) || cancel.load(Ordering::Acquire) {
                            return Ok(false);
                        }
                        limit = config.next_batch.max(1);
                    }
                }
                if !batch.is_empty() && !cancel.load(Ordering::Acquire) {
                    total += batch.len();
                    return Ok(on_batch(batch));
                }
                Ok(true)
            })();
            if !matches!(consume, Ok(true)) {
                let _ = child.kill();
            }
            let status = child.wait();
            let errors = reader
                .join()
                .map_err(|_| invalid("stderr drain failed"))?
                .map_err(invalid)?;
            if consume? && !status.map_err(invalid)?.success() {
                let text = String::from_utf8_lossy(&errors);
                if total != 0 || !text.contains("does not have any commits yet") {
                    return Err(invalid(text));
                }
            }
            Ok(total)
        });
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    })
}
/// Snapshot decorations by peeled commit, including checked-out place labels.
/// ```
/// let _ = vibe_wt::git_client::load_log_refs;
/// ```
pub fn load_log_refs(root: &Path) -> WtResult<LogRefsSnapshot> {
    crate::git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(root)?;
        let root = &target_dir(&repo);
        let head_oid = optional_git(&repo, root, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        let head_branch = optional_git(&repo, root, &["symbolic-ref", "-q", "HEAD"])?
            .map(|s| crate::family::display_branch_name(&s).to_string());
        let doc = FamilyStore::new(&repo.git_common_dir).read()?;
        let mut badges = BTreeMap::new();
        for (i, w) in repo.list_worktrees()?.into_iter().enumerate() {
            if let Some(b) = w.branch {
                let badge = doc
                    .nodes
                    .values()
                    .find(|n| {
                        crate::git::canonicalize_with_parents(Path::new(&n.path))
                            == crate::git::canonicalize_with_parents(&w.path)
                    })
                    .map(|n| n.id.clone())
                    .unwrap_or_else(|| format!("wt{i}"));
                badges.insert(b, badge);
            }
        }
        let mut by_oid: BTreeMap<String, Vec<LogRefDecoration>> = BTreeMap::new();
        if let Some(oid) = &head_oid {
            by_oid
                .entry(oid.clone())
                .or_default()
                .push(LogRefDecoration {
                    ref_name: "HEAD".into(),
                    short_name: "HEAD".into(),
                    kind: LogRefKind::Head,
                    target_oid: oid.clone(),
                    place_badge: head_branch.as_ref().and_then(|b| badges.get(b)).cloned(),
                });
        }
        let refs = git(
            &repo,
            root,
            &[
                "for-each-ref",
                "--format=%(refname)%09%(objecttype)%09%(objectname)%09%(*objectname)",
                "refs/heads",
                "refs/remotes",
                "refs/tags",
            ],
        )?;
        let mut tags = Vec::new();
        for line in String::from_utf8_lossy(&refs).lines() {
            let parts: Vec<_> = line.split('\t').collect();
            let [name, ty, obj, peeled] = parts.as_slice() else {
                return Err(invalid("malformed ref"));
            };
            let short = name
                .splitn(3, '/')
                .nth(2)
                .ok_or_else(|| invalid("missing ref name"))?;
            let kind = if name.starts_with("refs/heads/") {
                LogRefKind::LocalBranch
            } else if name.starts_with("refs/remotes/") {
                LogRefKind::RemoteBranch
            } else {
                LogRefKind::Tag
            };
            let oid = if peeled.is_empty() { *obj } else { *peeled };
            if kind == LogRefKind::Tag {
                tags.push(TagEntry {
                    name: short.into(),
                    object_oid: obj.to_string(),
                    target_oid: oid.into(),
                    annotated: *ty == "tag",
                    tagger: None,
                    message: None,
                    timestamp: None,
                });
            }
            let place_badge = if kind == LogRefKind::LocalBranch {
                badges.get(short).cloned()
            } else {
                None
            };
            by_oid
                .entry(oid.into())
                .or_default()
                .push(LogRefDecoration {
                    ref_name: name.to_string(),
                    short_name: short.into(),
                    kind,
                    target_oid: oid.into(),
                    place_badge,
                });
        }
        Ok(LogRefsSnapshot {
            head_oid,
            head_branch,
            by_oid,
            tags,
        })
    })
}
/// Inspect one commit with rename-aware path changes and containing refs.
/// ```
/// let _ = vibe_wt::git_client::load_commit_details;
/// ```
pub fn load_commit_details(root: &Path, oid: &str) -> WtResult<CommitDetails> {
    crate::git::audit::without_preview_writes(|| {
        if oid.is_empty() || !oid.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalid("expected hex commit OID"));
        }
        let repo = RepoContext::discover(root)?;
        let root = &target_dir(&repo);
        let bytes = git(
            &repo,
            root,
            &[
                "show",
                "--no-patch",
                "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ce%x1f%ct%x1f%s%x1f%b",
                oid,
                "--",
            ],
        )?;
        let text = String::from_utf8_lossy(&bytes);
        let parts: Vec<_> = text.trim_end_matches('\n').splitn(10, '\x1f').collect();
        let [id, p, an, ae, at, cn, ce, ct, s, b] = parts.as_slice() else {
            return Err(invalid("malformed commit metadata"));
        };
        let diff = git(
            &repo,
            root,
            &[
                "diff-tree",
                "--no-commit-id",
                "--name-status",
                "-r",
                "-M",
                "-z",
                "--root",
                id,
                "--",
            ],
        )?;
        let paths = String::from_utf8_lossy(&diff);
        let mut iter = paths.split_terminator('\0');
        let mut files = vec![];
        while let Some(code) = iter.next() {
            let status = code.get(..1).ok_or_else(|| invalid("missing status"))?;
            let mut path = || {
                iter.next()
                    .map(str::to_owned)
                    .ok_or_else(|| invalid("missing filename"))
            };
            let old_path = matches!(status, "R" | "C").then(&mut path).transpose()?;
            files.push(CommitFileChange {
                status: status.into(),
                old_path,
                path: path()?,
            });
        }
        let contains = |kind| -> WtResult<Vec<String>> {
            let bytes = git(
                &repo,
                root,
                &[kind, "--contains", id, "--format=%(refname:strip=2)"],
            )?;
            Ok(String::from_utf8_lossy(&bytes)
                .lines()
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect())
        };
        Ok(CommitDetails {
            oid: id.to_string(),
            parents: p.split_whitespace().map(str::to_owned).collect(),
            author_name: an.to_string(),
            author_email: ae.to_string(),
            author_timestamp: at.parse().map_err(invalid)?,
            committer_name: cn.to_string(),
            committer_email: ce.to_string(),
            committer_timestamp: ct.parse().map_err(invalid)?,
            subject: s.to_string(),
            body: b.to_string(),
            files,
            contained_in_branches: contains("branch")?,
            contained_in_tags: contains("tag")?,
        })
    })
}
