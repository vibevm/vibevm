#![deny(unsafe_code)]
//! Stage-based three-way alignment, independent of worktree conflict marker style.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{conflicts::align, git, safe_path};
use crate::{RepoContext, WtError, WtResult};
use serde::Serialize;
use std::{fs, io::Write, path::Path};

/// A side of the unmerged index.
/// ```
/// let _ = vibe_wt::git_client::ConflictSide::Ours;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ConflictSide {
    Ours,
    Theirs,
}
/// Classification determines whether line editing is available.
/// ```
/// let _ = vibe_wt::git_client::ConflictFileKind::BothModified;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ConflictFileKind {
    BothModified,
    BothAdded,
    ModifyDelete { kept_side: ConflictSide },
    Binary,
    Special,
}
/// Relationship of an aligned region to the ancestor.
/// ```
/// let _ = vibe_wt::git_client::ChunkKind::Conflict;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChunkKind {
    Common,
    OursOnly,
    TheirsOnly,
    BothSame,
    Conflict,
}
/// An aligned region; results are explicit even for automatically mergeable changes.
/// ```
/// let _: Option<vibe_wt::git_client::ThreeWayChunk> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThreeWayChunk {
    pub id: usize,
    pub kind: ChunkKind,
    pub base: Vec<String>,
    pub ours: Vec<String>,
    pub theirs: Vec<String>,
    pub result: Vec<String>,
    pub resolved: bool,
}
/// Text and resolution state read from Git's three index stages.
/// ```
/// let _: Option<vibe_wt::git_client::ThreeWayFile> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThreeWayFile {
    /// Original base blob length in bytes, if present.
    pub base_size: Option<u64>,
    /// Original ours blob length in bytes, if present.
    pub ours_size: Option<u64>,
    /// Original theirs blob length in bytes, if present.
    pub theirs_size: Option<u64>,

    pub rel_path: String,
    pub kind: ConflictFileKind,
    pub eol: String,
    pub has_trailing_eol: bool,
    pub base_text: Option<String>,
    pub ours_text: Option<String>,
    pub theirs_text: Option<String>,
    pub chunks: Vec<ThreeWayChunk>,
}
/// Explicit replacement for one aligned region.
/// ```
/// let _ = vibe_wt::git_client::ChunkChoice::BothOursFirst;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChunkChoice {
    Ours,
    Theirs,
    BothOursFirst,
    BothTheirsFirst,
    Base,
    Manual(Vec<String>),
}
/// Save edited text, select an index side, or delete the conflicted leaf.
/// ```
/// let _ = vibe_wt::git_client::ConflictResolution::AcceptTheirs;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictResolution {
    ResolvedBytes(Vec<u8>),
    AcceptOurs,
    AcceptTheirs,
    DeleteFile,
}
pub(super) fn bad(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "conflict".into(),
        reason: reason.to_string(),
    }
}
fn markers(bytes: &[u8]) -> bool {
    bytes.split(|b| *b == b'\n').any(|line| {
        [b"<<<<<<<", b"|||||||", b"=======", b">>>>>>>"]
            .iter()
            .any(|m| line.starts_with(*m))
    })
}
struct Stage {
    mode: String,
    oid: String,
}
fn stages(repo: &RepoContext, root: &Path, rel: &str) -> WtResult<[Option<Stage>; 3]> {
    let raw = git(repo, root, &["ls-files", "-u", "-z", "--", rel])?;
    let mut stages = [None, None, None];
    for row in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let row = std::str::from_utf8(row).map_err(bad)?;
        let (header, name) = row
            .split_once('\t')
            .ok_or_else(|| bad("invalid index stage"))?;
        if name != rel {
            return Err(bad("expected an exact unmerged leaf"));
        }
        let fields: Vec<_> = header.split_whitespace().collect();
        if fields.len() != 3 {
            return Err(bad("invalid index stage"));
        }
        let n = fields[2].parse::<usize>().map_err(bad)?;
        if !(1..=3).contains(&n) {
            return Err(bad("invalid stage number"));
        }
        stages[n - 1] = Some(Stage {
            mode: fields[0].into(),
            oid: fields[1].into(),
        });
    }
    if stages.iter().all(Option::is_none) {
        return Err(bad("path is not unmerged"));
    }
    Ok(stages)
}
fn lines(text: &str) -> Vec<String> {
    text.split_inclusive('\n')
        .map(|l| {
            l.strip_suffix('\n')
                .map(|l| l.strip_suffix('\r').unwrap_or(l))
                .unwrap_or(l)
                .to_owned()
        })
        .collect()
}
/// Inspect unmerged stages without writing audit, index, or worktree state.
/// ```
/// let _ = vibe_wt::git_client::inspect_three_way_conflict;
/// ```
pub fn inspect_three_way_conflict(
    repo: &RepoContext,
    worktree_root: &Path,
    rel_path: &str,
) -> WtResult<ThreeWayFile> {
    crate::git::audit::without_preview_writes(|| {
        safe_path(worktree_root, rel_path)?;
        let stages = stages(repo, worktree_root, rel_path)?;
        let special = stages
            .iter()
            .flatten()
            .any(|s| matches!(s.mode.as_str(), "120000" | "160000"));
        let mut blobs = [None, None, None];
        for (i, s) in stages.iter().enumerate() {
            if let Some(s) = s.as_ref().filter(|s| s.mode != "160000") {
                blobs[i] = Some(git(repo, worktree_root, &["cat-file", "-p", &s.oid])?);
            }
        }
        let kind = if special {
            ConflictFileKind::Special
        } else if stages[1].is_none() {
            ConflictFileKind::ModifyDelete {
                kept_side: ConflictSide::Theirs,
            }
        } else if stages[2].is_none() {
            ConflictFileKind::ModifyDelete {
                kept_side: ConflictSide::Ours,
            }
        } else if blobs.iter().flatten().any(|b| b.contains(&0)) {
            ConflictFileKind::Binary
        } else if stages[0].is_none() {
            ConflictFileKind::BothAdded
        } else {
            ConflictFileKind::BothModified
        };
        let text_kind = matches!(
            kind,
            ConflictFileKind::BothModified | ConflictFileKind::BothAdded
        );
        let [base_size, ours_size, theirs_size] =
            blobs.each_ref().map(|b| b.as_ref().map(|v| v.len() as u64));
        let mut texts = [None, None, None];
        for (i, b) in blobs.into_iter().enumerate() {
            if let Some(b) = b {
                texts[i] = if text_kind {
                    Some(String::from_utf8(b).map_err(bad)?)
                } else {
                    String::from_utf8(b).ok()
                };
            }
        }
        let preferred = texts[1].as_deref().or(texts[2].as_deref()).unwrap_or("");
        let crlf = preferred.matches("\r\n").count();
        let eol = if crlf > preferred.matches('\n').count() - crlf {
            "\r\n"
        } else {
            "\n"
        }
        .into();
        let has_trailing_eol = preferred.ends_with('\n');
        let chunks = if text_kind {
            align(
                &lines(texts[0].as_deref().unwrap_or("")),
                &lines(texts[1].as_deref().unwrap_or("")),
                &lines(texts[2].as_deref().unwrap_or("")),
            )?
        } else {
            vec![]
        };
        let [base_text, ours_text, theirs_text] = texts;
        Ok(ThreeWayFile {
            base_size,
            ours_size,
            theirs_size,
            rel_path: rel_path.into(),
            kind,
            eol,
            has_trailing_eol,
            base_text,
            ours_text,
            theirs_text,
            chunks,
        })
    })
}
/// Resolve only previously unresolved regions with an unambiguous change.
/// ```
/// let _ = vibe_wt::git_client::apply_non_conflicting;
/// ```
pub fn apply_non_conflicting(file: &mut ThreeWayFile) -> usize {
    let mut count = 0;
    for c in &mut file.chunks {
        if !c.resolved
            && matches!(
                c.kind,
                ChunkKind::OursOnly | ChunkKind::TheirsOnly | ChunkKind::BothSame
            )
        {
            c.result = if c.kind == ChunkKind::TheirsOnly {
                c.theirs.clone()
            } else {
                c.ours.clone()
            };
            c.resolved = true;
            count += 1;
        }
    }
    count
}
/// Choose a region's result, refusing marker-bearing manual input.
/// ```
/// let _ = vibe_wt::git_client::apply_chunk_choice;
/// ```
pub fn apply_chunk_choice(
    file: &mut ThreeWayFile,
    chunk_id: usize,
    choice: ChunkChoice,
) -> WtResult<()> {
    let c = file
        .chunks
        .iter_mut()
        .find(|c| c.id == chunk_id)
        .ok_or_else(|| bad("unknown chunk id"))?;
    c.result = match choice {
        ChunkChoice::Ours => c.ours.clone(),
        ChunkChoice::Theirs => c.theirs.clone(),
        ChunkChoice::BothOursFirst => [c.ours.clone(), c.theirs.clone()].concat(),
        ChunkChoice::BothTheirsFirst => [c.theirs.clone(), c.ours.clone()].concat(),
        ChunkChoice::Base => c.base.clone(),
        ChunkChoice::Manual(lines) => {
            if lines
                .iter()
                .any(|l| markers(l.as_bytes()) || l.contains(['\n', '\r']))
            {
                return Err(bad("manual lines contain markers or raw line endings"));
            }
            lines
        }
    };
    c.resolved = true;
    Ok(())
}
/// Render fully resolved text with the detected line ending convention.
/// ```
/// let _ = vibe_wt::git_client::render_resolved_bytes;
/// ```
pub fn render_resolved_bytes(file: &ThreeWayFile) -> WtResult<Vec<u8>> {
    if !matches!(
        file.kind,
        ConflictFileKind::BothModified | ConflictFileKind::BothAdded
    ) || file.chunks.iter().any(|c| !c.resolved)
    {
        return Err(bad(
            "unresolved text or a conflict requiring a whole-side choice",
        ));
    }
    let lines: Vec<_> = file
        .chunks
        .iter()
        .flat_map(|c| &c.result)
        .map(String::as_str)
        .collect();
    let mut text = lines.join(&file.eol);
    if file.has_trailing_eol && !lines.is_empty() {
        text.push_str(&file.eol);
    }
    if markers(text.as_bytes()) {
        return Err(bad("conflict markers remain"));
    }
    Ok(text.into_bytes())
}
/// Publish a resolution under a mutation lease and remove its unmerged stages.
/// ```
/// let _ = vibe_wt::git_client::save_resolved_conflict;
/// ```
pub fn save_resolved_conflict(
    worktree_root: &Path,
    rel_path: &str,
    resolution: ConflictResolution,
) -> WtResult<()> {
    let repo = RepoContext::discover(worktree_root)?;
    let dest = safe_path(worktree_root, rel_path)?;
    let _lease = crate::lease::acquire_mutation_lease_guard(
        &repo.git_common_dir,
        worktree_root,
        "retry conflict resolution",
    )?;
    let stages = stages(&repo, worktree_root, rel_path)?;
    let snapshot = || {
        crate::local_history::hooks::before_paths_mutation(
            &repo.git_common_dir,
            worktree_root,
            &crate::WtEnv::empty(),
            &[rel_path.into()],
            None,
            crate::local_history::HistoryReason::BeforeConflictResolve,
            Some("conflict resolve"),
        );
    };
    match resolution {
        ConflictResolution::ResolvedBytes(bytes) => {
            if markers(&bytes) {
                return Err(bad("conflict markers remain"));
            }
            if stages
                .iter()
                .flatten()
                .any(|s| matches!(s.mode.as_str(), "120000" | "160000"))
            {
                return Err(bad("special conflict requires a whole-side choice"));
            }
            let parent = dest.parent().ok_or_else(|| bad("missing parent"))?;
            for dir in parent.ancestors() {
                crate::ops_trash::dir_identity_nofollow(dir)?;
            }
            let identity = crate::ops_trash::dir_identity_nofollow(parent)?;
            let meta = match fs::symlink_metadata(&dest) {
                Ok(m) if m.is_file() && !m.is_symlink() => Some(m),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(WtError::io(&dest, e)),
                _ => return Err(bad("resolution target is not a regular leaf")),
            };
            let mut tmp =
                tempfile::NamedTempFile::new_in(parent).map_err(|e| WtError::io(parent, e))?;
            tmp.write_all(&bytes).map_err(|e| WtError::io(&dest, e))?;
            if let Some(m) = meta {
                tmp.as_file()
                    .set_permissions(m.permissions())
                    .map_err(|e| WtError::io(&dest, e))?;
            }
            tmp.as_file()
                .sync_all()
                .map_err(|e| WtError::io(&dest, e))?;
            snapshot();
            safe_path(worktree_root, rel_path)?;
            if crate::ops_trash::dir_identity_nofollow(parent)? != identity
                || fs::symlink_metadata(&dest).is_ok_and(|m| m.is_symlink())
            {
                return Err(bad("resolution path changed"));
            }
            tmp.persist(&dest)
                .map_err(|e| WtError::io(&dest, e.error))?;
            crate::ops_promote::journal::sync_dir(parent)?;
            git(&repo, worktree_root, &["add", "--", rel_path])?;
        }
        ConflictResolution::DeleteFile => {
            snapshot();
            git(&repo, worktree_root, &["rm", "-f", "--", rel_path])?;
        }
        side => {
            snapshot();
            let ours = side == ConflictResolution::AcceptOurs;
            if stages[if ours { 1 } else { 2 }].is_none() {
                git(&repo, worktree_root, &["rm", "-f", "--", rel_path])?;
            } else {
                git(
                    &repo,
                    worktree_root,
                    &[
                        "checkout",
                        if ours { "--ours" } else { "--theirs" },
                        "--",
                        rel_path,
                    ],
                )?;
                git(&repo, worktree_root, &["add", "--", rel_path])?;
            }
        }
    }
    Ok(())
}
