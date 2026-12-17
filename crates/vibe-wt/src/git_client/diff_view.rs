specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{RevisionSource, git, invalid, relative, safe_path};
use crate::{RepoContext, ShelfEntryKind, ShelfStore, WtError, WtResult};
use std::{fs, io::Read, path::Path};

/// Maximum rendered input bytes.
/// ```
/// assert_eq!(vibe_wt::git_client::MAX_DIFF_BYTES, 128 * 1024);
/// ```
pub const MAX_DIFF_BYTES: usize = 128 * 1024;
/// Maximum rendered lines.
/// ```
/// assert_eq!(vibe_wt::git_client::MAX_DIFF_LINES, 2000);
/// ```
pub const MAX_DIFF_LINES: usize = 2000;
/// Byte-level line termination, independent of display text.
/// ```
/// assert_ne!(vibe_wt::git_client::DiffEol::Lf, vibe_wt::git_client::DiffEol::None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffEol {
    /// LF terminated.
    Lf,
    /// CRLF terminated.
    Crlf,
    /// No terminating newline.
    None,
}
/// Visual role of a diff line.
/// ```
/// let _ = vibe_wt::git_client::DiffLineKind::Masked;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    /// Unchanged content.
    Context,
    /// Inserted content.
    Added,
    /// Deleted content.
    Removed,
    /// Diff metadata.
    Header,
    /// Redacted content.
    Masked,
}
/// One rendered line with source coordinates.
/// ```
/// let _: Option<vibe_wt::git_client::DiffLine> = None;
/// ```
#[derive(Debug, Clone)]
pub struct DiffLine {
    /// Original line termination.
    pub eol: DiffEol,
    /// Visual role.
    pub kind: DiffLineKind,
    /// Old-file coordinate.
    pub old_line: Option<usize>,
    /// New-file coordinate.
    pub new_line: Option<usize>,
    /// Line content without newline.
    pub text: String,
}
/// A unified diff hunk or a whole-file content block.
/// ```
/// let _: Option<vibe_wt::git_client::DiffHunk> = None;
/// ```
#[derive(Debug, Clone)]
pub struct DiffHunk {
    /// Unified header, or a layer label for whole-file content.
    pub header: String,
    /// Renderable lines.
    pub lines: Vec<DiffLine>,
}
/// Bounded, secret-aware display model.
/// ```
/// let _: Option<vibe_wt::git_client::DiffView> = None;
/// ```
#[derive(Debug, Clone)]
pub struct DiffView {
    /// Validated relative path.
    pub rel_path: String,
    /// Requested content layer.
    pub source: RevisionSource,
    /// Content was withheld before any payload read.
    pub is_secret_masked: bool,
    /// Raw content contained NUL bytes.
    pub is_binary: bool,
    /// Byte or line cap was reached.
    pub truncated: bool,
    /// Renderable content blocks.
    pub hunks: Vec<DiffHunk>,
}
/// Build a bounded view, masking protected paths before even opening a shelf.
/// ```
/// let _ = vibe_wt::git_client::build_diff_view;
/// ```
pub fn build_diff_view(
    repo: &RepoContext,
    worktree_root: &Path,
    rel_path: &str,
    source: RevisionSource,
    reveal_secrets: bool,
) -> WtResult<DiffView> {
    relative(rel_path)?;
    let mut view = DiffView {
        rel_path: rel_path.into(),
        source: source.clone(),
        is_secret_masked: false,
        is_binary: false,
        truncated: false,
        hunks: vec![],
    };
    if !reveal_secrets && crate::ops_trash::is_protected_secret_or_config_path(Path::new(rel_path))
    {
        view.is_secret_masked = true;
        view.hunks.push(DiffHunk {
            header: "Protected content".into(),
            lines: vec![DiffLine {
                eol: DiffEol::None,
                kind: DiffLineKind::Masked,
                old_line: None,
                new_line: None,
                text: "Content hidden; reveal explicitly to inspect.".into(),
            }],
        });
        return Ok(view);
    }
    crate::git::audit::without_preview_writes(|| {
        let (raw, patch) = match &source {
            RevisionSource::Worktree => {
                let path = safe_path(worktree_root, rel_path)?;
                let content = match fs::symlink_metadata(&path) {
                    Ok(m) if m.is_symlink() => fs::read_link(&path)
                        .map_err(|e| WtError::io(&path, e))?
                        .to_string_lossy()
                        .as_bytes()
                        .to_vec(),
                    Ok(m) if m.is_file() => read_bounded(&path)?,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
                    Err(e) => return Err(WtError::io(&path, e)),
                    _ => return Err(invalid("diff requires a regular file or symlink")),
                };
                if content.contains(&0) {
                    (content, false)
                } else {
                    let patch = git(
                        repo,
                        worktree_root,
                        &["diff", "--no-ext-diff", "--no-textconv", "--", rel_path],
                    )?;
                    if patch.is_empty() {
                        (content, false)
                    } else {
                        (patch, true)
                    }
                }
            }
            RevisionSource::Index | RevisionSource::Head => {
                let spec = if source == RevisionSource::Index {
                    format!(":{rel_path}")
                } else {
                    format!("HEAD:{rel_path}")
                };
                (
                    git(
                        repo,
                        worktree_root,
                        &[
                            "show",
                            "--no-ext-diff",
                            "--no-textconv",
                            "--end-of-options",
                            &spec,
                        ],
                    )?,
                    false,
                )
            }
            RevisionSource::Shelf(id) => {
                let store = ShelfStore::new(&repo.git_common_dir);
                let manifest = store.read_manifest(id)?;
                let entry = manifest
                    .working_entries
                    .iter()
                    .chain(&manifest.untracked_entries)
                    .chain(&manifest.staged_entries)
                    .find(|e| e.path == rel_path)
                    .ok_or_else(|| invalid("path absent from shelf"))?;
                let raw = match &entry.entry {
                    ShelfEntryKind::RegularFile { sha256, .. } => {
                        read_bounded(&store.shelves_dir().join(id).join("blobs").join(sha256))?
                    }
                    ShelfEntryKind::Symlink { target, .. } => target.as_bytes().to_vec(),
                    ShelfEntryKind::Deleted => vec![],
                };
                (raw, false)
            }
        };
        render(view, &raw, patch, DiffLineKind::Context)
    })
}
fn render(
    mut view: DiffView,
    raw: &[u8],
    patch: bool,
    plain_kind: DiffLineKind,
) -> WtResult<DiffView> {
    view.truncated = raw.len() > MAX_DIFF_BYTES;
    let raw = &raw[..raw.len().min(MAX_DIFF_BYTES)];
    view.is_binary = raw.contains(&0);
    if view.is_binary {
        return Ok(view);
    }
    let mut hunk = DiffHunk {
        header: format!("{:?}", view.source),
        lines: vec![],
    };
    let (mut old, mut new) = (1, 1);
    for (i, (line, eol)) in raw_lines(raw).into_iter().enumerate() {
        if i >= MAX_DIFF_LINES {
            view.truncated = true;
            break;
        }
        if patch && line == "\\ No newline at end of file" {
            if let Some(previous) = hunk.lines.last_mut() {
                if previous.eol == DiffEol::Crlf {
                    previous.text.push('\r');
                }
                previous.eol = DiffEol::None;
            }
            continue;
        }
        if patch && line.starts_with("@@ ") {
            if !hunk.lines.is_empty() {
                view.hunks.push(hunk);
            }
            hunk = DiffHunk {
                header: line.clone(),
                lines: vec![],
            };
            let mut coords = line.split_whitespace().skip(1);
            old = coordinate(coords.next());
            new = coordinate(coords.next());
            continue;
        }
        let kind = if !patch {
            plain_kind
        } else if line.starts_with("+++") || line.starts_with("---") {
            DiffLineKind::Header
        } else if line.starts_with('+') {
            DiffLineKind::Added
        } else if line.starts_with('-') {
            DiffLineKind::Removed
        } else if line.starts_with(' ') {
            DiffLineKind::Context
        } else {
            DiffLineKind::Header
        };
        let old_line = matches!(kind, DiffLineKind::Context | DiffLineKind::Removed).then_some(old);
        let new_line = matches!(kind, DiffLineKind::Context | DiffLineKind::Added).then_some(new);
        if old_line.is_some() {
            old += 1;
        }
        if new_line.is_some() {
            new += 1;
        }
        hunk.lines.push(DiffLine {
            kind,
            eol,
            old_line,
            new_line,
            text: line.into(),
        });
    }
    if !hunk.lines.is_empty() {
        view.hunks.push(hunk);
    }
    Ok(view)
}
fn coordinate(s: Option<&str>) -> usize {
    s.and_then(|s| s.get(1..))
        .and_then(|s| s.split(',').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(1)
}
fn read_bounded(p: &Path) -> WtResult<Vec<u8>> {
    let mut raw = vec![];
    crate::ops_trash::open_regular_nofollow(p, false, None)?
        .take((MAX_DIFF_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| WtError::io(p, e))?;
    Ok(raw)
}
fn raw_lines(raw: &[u8]) -> Vec<(String, DiffEol)> {
    raw.split_inclusive(|b| *b == b'\n')
        .map(|part| {
            let (part, eol) = if let Some(p) = part.strip_suffix(b"\r\n") {
                (p, DiffEol::Crlf)
            } else if let Some(p) = part.strip_suffix(b"\n") {
                (p, DiffEol::Lf)
            } else {
                (part, DiffEol::None)
            };
            (String::from_utf8_lossy(part).into_owned(), eol)
        })
        .collect()
}
/// Compare HEAD with the working tree, including staged changes.
/// ```
/// let _ = vibe_wt::git_client::build_head_to_worktree_diff_view;
/// ```
pub fn build_head_to_worktree_diff_view(
    repo: &RepoContext,
    worktree_root: &Path,
    rel_path: &str,
    reveal_secrets: bool,
) -> WtResult<DiffView> {
    relative(rel_path)?;
    let path = safe_path(worktree_root, rel_path)?;
    if !reveal_secrets && crate::ops_trash::is_protected_secret_or_config_path(Path::new(rel_path))
    {
        return build_diff_view(
            repo,
            worktree_root,
            rel_path,
            RevisionSource::Worktree,
            false,
        );
    }
    crate::git::audit::without_preview_writes(|| {
        let mut view = DiffView {
            rel_path: rel_path.into(),
            source: RevisionSource::Worktree,
            is_secret_masked: false,
            is_binary: false,
            truncated: false,
            hunks: vec![],
        };
        let head = super::optional_git(
            repo,
            worktree_root,
            &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
        )?
        .is_some();
        let in_head = head
            && super::optional_git(
                repo,
                worktree_root,
                &["cat-file", "-e", &format!("HEAD:{rel_path}")],
            )?
            .is_some();
        let index = git(
            repo,
            worktree_root,
            &["ls-files", "--stage", "-z", "--", rel_path],
        )?;
        let head_entry = if in_head {
            git(
                repo,
                worktree_root,
                &["ls-tree", "-z", "HEAD", "--", rel_path],
            )?
        } else {
            vec![]
        };
        let submodule = index.starts_with(b"160000 ") || head_entry.starts_with(b"160000 ");
        if submodule {
            let old = String::from_utf8_lossy(&head_entry)
                .split_whitespace()
                .nth(2)
                .unwrap_or("(absent)")
                .to_owned();
            let new = if fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !m.is_symlink()) {
                super::optional_git(
                    repo,
                    &path,
                    &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
                )?
                .unwrap_or_else(|| "(absent)".into())
            } else {
                "(absent)".into()
            };
            if old != new {
                view.hunks.push(DiffHunk {
                    header: "Submodule".into(),
                    lines: vec![DiffLine {
                        kind: DiffLineKind::Header,
                        old_line: None,
                        new_line: None,
                        text: format!("Subproject commit {old} -> {new}"),
                        eol: DiffEol::None,
                    }],
                });
            }
            return Ok(view);
        }
        let content = match fs::symlink_metadata(&path) {
            Ok(m) if m.is_symlink() => fs::read_link(&path)
                .map_err(|e| WtError::io(&path, e))?
                .to_string_lossy()
                .as_bytes()
                .to_vec(),
            Ok(m) if m.is_file() => read_bounded(&path)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(WtError::io(&path, e)),
            _ => {
                return Err(invalid(
                    "diff requires a regular file, symlink or submodule",
                ));
            }
        };
        view.is_binary = content.contains(&0);
        view.truncated = content.len() > MAX_DIFF_BYTES;
        if view.is_binary {
            return Ok(view);
        }
        if head && (in_head || !index.is_empty()) {
            let patch = git(
                repo,
                worktree_root,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--unified=3",
                    "HEAD",
                    "--",
                    rel_path,
                ],
            )?;
            if patch.is_empty() {
                return Ok(view);
            }
            // Deleted binary files have no working bytes to inspect.
            view.is_binary = patch
                .split(|b| *b == b'\n')
                .any(|line| line.starts_with(b"Binary files ") && line.ends_with(b" differ"));
            if view.is_binary {
                return Ok(view);
            }
            render(view, &patch, true, DiffLineKind::Context)
        } else {
            let mut view = render(view, &content, false, DiffLineKind::Added)?;
            for hunk in &mut view.hunks {
                hunk.header = format!("@@ -0,0 +1,{} @@", hunk.lines.len());
            }
            Ok(view)
        }
    })
}
