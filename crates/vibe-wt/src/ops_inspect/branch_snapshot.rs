//! Committed branch contents, independent of physical checkout state.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{GitCommandOutput, RepoContext, WtError, WtResult, family, git};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Git tree entry classification; symlinks are blobs, never followed.
/// ```
/// assert_ne!(vibe_wt::BranchSnapshotEntryKind::Tree, vibe_wt::BranchSnapshotEntryKind::Blob);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BranchSnapshotEntryKind {
    Tree,
    Blob,
    Symlink,
    Submodule,
}
/// One committed entry with its exact UTF-8 lookup key.
/// ```
/// let _: Option<vibe_wt::BranchSnapshotEntry> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchSnapshotEntry {
    pub name: String,
    pub rel_path: String,
    pub kind: BranchSnapshotEntryKind,
    pub mode: String,
    pub object_id: String,
    pub size_bytes: Option<u64>,
}
/// Directory contents pinned to a commit, always read-only.
/// ```
/// let _: Option<vibe_wt::BranchSnapshotListing> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchSnapshotListing {
    pub full_ref: String,
    pub display_name: String,
    pub commit_oid: String,
    pub subdir: String,
    pub read_only: bool,
    pub entries: Vec<BranchSnapshotEntry>,
}
/// Raw committed bytes with binary detection performed before truncation.
/// ```
/// let _: Option<vibe_wt::BranchSnapshotFile> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchSnapshotFile {
    pub full_ref: String,
    pub commit_oid: String,
    pub rel_path: String,
    pub blob_oid: String,
    pub total_bytes: u64,
    pub truncated: bool,
    pub is_binary: bool,
    pub content: Vec<u8>,
}
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "branch snapshot path".into(),
        reason: reason.into(),
    }
}
fn normalize_git_rel_path(raw: &str, allow_empty: bool) -> WtResult<String> {
    if raw.is_empty() && allow_empty {
        return Ok(String::new());
    }
    let path = raw.strip_suffix('/').unwrap_or(raw);
    if path.is_empty()
        || raw.starts_with('/')
        || raw.contains(['\\', '\0'])
        || (raw.as_bytes().get(1) == Some(&b':') && raw.as_bytes()[0].is_ascii_alphabetic())
        || path
            .split('/')
            .any(|p| p.is_empty() || matches!(p, "." | ".."))
    {
        return Err(invalid(
            "expected a literal relative Git path without empty, dot or parent segments",
        ));
    }
    Ok(path.into())
}
pub(super) fn common_git(repo: &RepoContext, args: &[&str]) -> WtResult<GitCommandOutput> {
    let common = repo.git_common_dir.to_string_lossy();
    let mut argv = vec!["--git-dir", &common, "--no-optional-locks"];
    argv.extend_from_slice(args);
    git::run_git(&repo.git_common_dir, &argv, &[], Some(&repo.audit))
}
fn checked(repo: &RepoContext, args: &[&str]) -> WtResult<Vec<u8>> {
    let out = common_git(repo, args)?;
    if !out.success {
        return Err(invalid(format!(
            "{}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(out.stdout)
}
fn validate_snapshot_ref(repo: &RepoContext, full_ref: &str) -> WtResult<()> {
    if full_ref.is_empty()
        || full_ref.starts_with('-')
        || full_ref
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
        || ["~", "^", ":", "@{", ".."]
            .iter()
            .any(|s| full_ref.contains(s))
    {
        return Err(invalid(
            "expected a literal local/remote ref or full object ID",
        ));
    }
    if family::is_valid_hex_oid(full_ref) {
        return Ok(());
    }
    if !(full_ref.starts_with("refs/heads/") || full_ref.starts_with("refs/remotes/"))
        || !common_git(repo, &["check-ref-format", full_ref])?.success
    {
        return Err(invalid("invalid literal branch ref"));
    }
    Ok(())
}
fn commit(repo: &RepoContext, full_ref: &str) -> WtResult<String> {
    validate_snapshot_ref(repo, full_ref)?;
    let out = common_git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{full_ref}^{{commit}}"),
        ],
    )?;
    let oid = out.stdout_trimmed();
    if !out.success || !family::is_valid_hex_oid(&oid) {
        return Err(invalid("branch commit is missing or unborn"));
    }
    Ok(oid)
}
fn parse_entries(raw: &[u8], subdir: &str) -> WtResult<Vec<BranchSnapshotEntry>> {
    let mut entries = vec![];
    for rec in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let tab = rec
            .iter()
            .position(|b| *b == b'\t')
            .ok_or_else(|| invalid("malformed tree entry"))?;
        let meta =
            std::str::from_utf8(&rec[..tab]).map_err(|_| invalid("invalid tree metadata"))?;
        let name = std::str::from_utf8(&rec[tab + 1..])
            .map_err(|_| invalid("non-UTF-8 tree entry name"))?;
        let fields: Vec<_> = meta.split_whitespace().collect();
        if fields.len() != 4 {
            return Err(invalid("malformed tree metadata"));
        }
        let kind = match (fields[0], fields[1]) {
            ("160000", _) | (_, "commit") => BranchSnapshotEntryKind::Submodule,
            ("120000", _) => BranchSnapshotEntryKind::Symlink,
            ("040000", _) | (_, "tree") => BranchSnapshotEntryKind::Tree,
            _ => BranchSnapshotEntryKind::Blob,
        };
        entries.push(BranchSnapshotEntry {
            name: name.into(),
            rel_path: if subdir.is_empty() {
                name.into()
            } else {
                format!("{subdir}/{name}")
            },
            kind,
            mode: fields[0].into(),
            object_id: fields[2].into(),
            size_bytes: if fields[3] == "-" {
                None
            } else {
                Some(
                    fields[3]
                        .parse()
                        .map_err(|_| invalid("invalid blob size"))?,
                )
            },
        });
    }
    Ok(entries)
}
/// List only committed tree objects, without inspecting checkout file contents.
/// ```no_run
/// let listing = vibe_wt::list_branch_snapshot_dir(std::path::Path::new("."), "refs/heads/main", "")?;
/// assert!(listing.read_only);
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn list_branch_snapshot_dir(
    repo_hint: &Path,
    full_ref: &str,
    subdir: &str,
) -> WtResult<BranchSnapshotListing> {
    git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(repo_hint)?;
        let commit_oid = commit(&repo, full_ref)?;
        let subdir = normalize_git_rel_path(subdir, true)?;
        let mut tree_spec = format!("{commit_oid}:{subdir}");
        if !subdir.is_empty() {
            if checked(&repo, &["cat-file", "-t", &tree_spec])? != b"tree\n" {
                return Err(invalid("subdirectory is not a tree"));
            }
            tree_spec.push('/');
        }
        let mut entries = parse_entries(
            &checked(&repo, &["ls-tree", "-z", "-l", &tree_spec])?,
            &subdir,
        )?;
        entries.sort_by_key(|e| {
            (
                e.kind != BranchSnapshotEntryKind::Tree,
                e.name.to_lowercase(),
                e.name.clone(),
            )
        });
        Ok(BranchSnapshotListing {
            full_ref: full_ref.into(),
            display_name: family::display_branch_name(full_ref).into(),
            commit_oid,
            subdir,
            read_only: true,
            entries,
        })
    })
}
/// Read a literal blob (including symlink bytes), never following a filesystem link.
/// ```no_run
/// let file = vibe_wt::read_branch_snapshot_file(std::path::Path::new("."), "refs/heads/main", "README.md", 128)?;
/// assert!(file.content.len() <= 128);
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn read_branch_snapshot_file(
    repo_hint: &Path,
    full_ref: &str,
    rel_path: &str,
    max_bytes: usize,
) -> WtResult<BranchSnapshotFile> {
    git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(repo_hint)?;
        let commit_oid = commit(&repo, full_ref)?;
        let rel_path = normalize_git_rel_path(rel_path, false)?;
        let entries = parse_entries(
            &checked(
                &repo,
                &[
                    "--literal-pathspecs",
                    "ls-tree",
                    "-z",
                    "-l",
                    &commit_oid,
                    "--",
                    &rel_path,
                ],
            )?,
            "",
        )?;
        let [entry] = entries.as_slice() else {
            return Err(invalid("expected exactly one blob"));
        };
        if entry.name != rel_path
            || !matches!(
                entry.kind,
                BranchSnapshotEntryKind::Blob | BranchSnapshotEntryKind::Symlink
            )
        {
            return Err(invalid("path is not an exact blob or symlink"));
        }
        let blob_oid = entry.object_id.clone();
        let size = checked(&repo, &["cat-file", "-s", &blob_oid])?;
        let total_bytes = std::str::from_utf8(&size)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| invalid("invalid blob size"))?;
        let mut content = checked(&repo, &["cat-file", "blob", &blob_oid])?;
        let is_binary = content.iter().take(8192).any(|b| *b == 0);
        let truncated = content.len() > max_bytes;
        content.truncate(max_bytes);
        Ok(BranchSnapshotFile {
            full_ref: full_ref.into(),
            commit_oid,
            rel_path,
            blob_oid,
            total_bytes,
            truncated,
            is_binary,
            content,
        })
    })
}
