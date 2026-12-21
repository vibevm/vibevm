#![deny(unsafe_code)]
//! Single-hunk operations on the HEAD-to-worktree U0 pair.
use super::*;
use crate::{
    config::{CommitMode, GitWorkflowSettings, resolve_git_settings},
    git::audit::without_preview_writes,
};
use file_changes::{Projection, RunStage};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HunkTarget {
    /// One-based, excluding index-only changes.
    Number(usize),
    Key(HunkKey),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceptMessageSource {
    Explicit,
    ListComment,
    Template,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AcceptMessageProposal {
    pub message: String,
    pub source: AcceptMessageSource,
    pub list_name: Option<String>,
}
#[derive(Default, Debug, Clone)]
pub struct AcceptHunkOptions {
    pub message: Option<String>,
    pub run_hooks_override: Option<bool>,
    pub immediate_override: Option<bool>,
    /// Noninteractive commits require an explicit message, except for previews.
    pub interactive_tty: bool,
    pub dry_run: bool,
    pub user_settings_path: Option<PathBuf>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "action")]
#[allow(clippy::large_enum_variant)]
pub enum AcceptOutcome {
    #[serde(rename = "stage_hunk")]
    Staged {
        path: String,
        hunk_number: usize,
        hunk_key: HunkKey,
        mode: CommitMode,
        dry_run: bool,
    },
    #[serde(rename = "commit_hunk")]
    Committed {
        path: String,
        hunk_number: usize,
        hunk_key: HunkKey,
        mode: CommitMode,
        message: String,
        message_source: AcceptMessageSource,
        run_hooks: bool,
        #[serde(flatten)]
        report: CommitReport,
    },
}
pub(super) fn bad(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "accept".into(),
        reason: reason.into(),
    }
}

pub(crate) fn accept_place(repo: &RepoContext, root: &Path) -> WtResult<String> {
    let family = crate::family::FamilyStore::new(&repo.git_common_dir).read()?;
    let place = family.places.values().find(|p| Path::new(&p.path) == root);
    Ok(place_id::resolve_place_id(
        root,
        &repo.git_common_dir,
        place.map(|p| p.id.as_str()),
    ))
}
pub(super) fn settings(
    common: &Path,
    explicit: Option<&Path>,
) -> WtResult<(PathBuf, GitWorkflowSettings)> {
    let file = explicit.map(Path::to_owned).unwrap_or_else(|| {
        let env = crate::WtEnv::from_process();
        env.vibe_settings
            .or_else(|| env.home.map(|p| p.join(".vibe")))
            .map(|p| p.join("settings.toml"))
            .unwrap_or_default()
    });
    let prefs = resolve_git_settings(common, &file)?;
    Ok((file, prefs))
}
/// Recheck the exact projection after candidate preparation, while the real
/// index is locked. A changed ordinal must never select a replacement edit.
pub(super) struct Snapshot {
    pub(super) file: FileChanges,
    pub(super) settings_path: PathBuf,
}
impl Snapshot {
    pub(super) fn validate(&self, root: &Path) -> WtResult<()> {
        let f = &self.file;
        let current = without_preview_writes(|| {
            file_changes::inspect(root, &f.place_id, &f.path, Some(&self.settings_path))
        })?;
        if current.file != *f {
            return Err(bad("stale hunk snapshot; refresh before accepting"));
        }
        Ok(())
    }
}
pub(super) fn stage_numbers(
    file: &FileChanges,
    status: &HunkChangeStatus,
    unstaged: &[file_changes::LineRange],
) -> WtResult<Vec<usize>> {
    // StageSelection numbers I→W, not H→W. Match the projected runs by
    // their exact disk intervals, refusing a run shared by two parents.
    let mut hunks = Vec::new();
    for run in status.runs.iter().filter(|r| r.stage == RunStage::Unstaged) {
        if run.disk.start < status.disk.start
            || run.disk.end > status.disk.end
            || file
                .hunks
                .iter()
                .any(|h| h.key != status.key && h.runs.contains(run))
        {
            return Err(bad("ambiguous index-to-worktree hunk"));
        }
        let pos = unstaged
            .iter()
            .position(|r| *r == run.disk)
            .ok_or_else(|| bad("missing index-to-worktree hunk"))?;
        hunks.push(pos + 1);
    }
    Ok(hunks)
}
struct Target {
    repo: RepoContext,
    root: PathBuf,
    prefs: GitWorkflowSettings,
    snapshot: Snapshot,
    number: usize,
    status: HunkChangeStatus,
    unstaged: Vec<file_changes::LineRange>,
}
impl Target {
    fn load(
        repo_root: &Path,
        id: &str,
        path: &str,
        target: &HunkTarget,
        explicit: Option<&Path>,
    ) -> WtResult<Self> {
        without_preview_writes(|| {
            let repo = RepoContext::discover(repo_root)?;
            let root = root(&repo)?;
            if accept_place(&repo, &root)? != id {
                return Err(bad("wrong changelist place"));
            }
            let (settings_path, prefs) = settings(&repo.git_common_dir, explicit)?;
            let Projection {
                file,
                work,
                unstaged,
            } = file_changes::inspect(&root, id, path, Some(&settings_path))?;
            if prefs.commit_mode != file.mode {
                return Err(bad("commit mode changed"));
            }
            let number = match target {
                HunkTarget::Number(0) => {
                    return Err(bad("expected a one-based positive hunk number"));
                }
                HunkTarget::Number(n) => *n,
                HunkTarget::Key(key) => {
                    work.iter().position(|k| k == key).ok_or_else(|| {
                        bad("stale hunk key: not found in HEAD-to-worktree changes")
                    })? + 1
                }
            };
            let key = work.get(number - 1).ok_or_else(|| {
                bad(format!(
                    "hunk {number} not found in {} HEAD-to-worktree changes ({:?})",
                    work.len(),
                    file.availability
                ))
            })?;
            let mut matching = file.hunks.iter().filter(|h| h.key == *key);
            let status = matching.next().ok_or_else(|| bad("unmapped hunk"))?.clone();
            if matching.next().is_some() {
                return Err(bad("ambiguous hunk"));
            }
            Ok(Self {
                repo,
                root,
                prefs,
                snapshot: Snapshot {
                    file,
                    settings_path,
                },
                number,
                status,
                unstaged,
            })
        })
    }
    fn proposal(&self) -> WtResult<AcceptMessageProposal> {
        let f = &self.snapshot.file;
        if f.mode == CommitMode::Changelists {
            let view = ChangelistStore::new(&self.repo.git_common_dir).checkout_place(
                &f.place_id,
                &self.root,
                false,
            )?;
            if view.revision != f.revision.store_revision {
                return Err(bad("stale list revision"));
            }
            let list = view.lists.iter().find(|l| {
                self.status.list.as_ref().map_or_else(
                    || l.paths.contains(&f.path) || l.hunks.contains(&self.status.key),
                    |owner| owner.id == l.id,
                )
            });
            return Ok(propose(
                &self.prefs,
                &f.path,
                list.map(|l| (l.name.as_str(), l.comment.as_str())),
            ));
        }
        Ok(propose(&self.prefs, &f.path, None))
    }
    fn stage(self, dry_run: bool) -> WtResult<AcceptOutcome> {
        let path = self.snapshot.file.path.clone();
        let hunks = stage_numbers(&self.snapshot.file, &self.status, &self.unstaged)?;
        if !dry_run && !hunks.is_empty() {
            let pick = StageSelection {
                path: path.clone(),
                hunks,
                lines: vec![],
            };
            staging_op::change(&self.root, &[pick], false, Some(&self.snapshot))?;
            live::reconcile_after_write(&self.repo, &self.root)?;
        }
        Ok(AcceptOutcome::Staged {
            path,
            hunk_number: self.number,
            hunk_key: self.status.key,
            mode: self.prefs.commit_mode,
            dry_run,
        })
    }
    fn commit(self, options: &AcceptHunkOptions) -> WtResult<AcceptOutcome> {
        let (message, message_source) = match &options.message {
            Some(m) if m.trim().is_empty() => return Err(bad("empty commit message")),
            Some(m) => (m.clone(), AcceptMessageSource::Explicit),
            None if !options.interactive_tty => return Err(WtError::AcceptMessageRequired),
            None => {
                let proposal = self.proposal()?;
                (proposal.message, proposal.source)
            }
        };
        let path = self.snapshot.file.path.clone();
        let run_hooks = options
            .run_hooks_override
            .unwrap_or(self.prefs.accept_run_hooks);
        let mut selection = SelectionSet::default();
        selection.select_hunk(
            &path,
            HunkSelection {
                hunk_index: self.number - 1,
                lines: None,
            },
        );
        let mut opts = SelectiveCommitOptions::new(&message);
        opts.run_hooks = run_hooks;
        opts.dry_run = options.dry_run;
        let report = commit_op::execute(
            &self.root,
            &selection,
            std::slice::from_ref(&path),
            &opts,
            false,
            CommitExtFailpoint::None,
            Some(&self.snapshot),
        )?;
        Ok(AcceptOutcome::Committed {
            path,
            hunk_number: self.number,
            hunk_key: self.status.key,
            mode: self.prefs.commit_mode,
            message,
            message_source,
            run_hooks,
            report,
        })
    }
}
/// Preview the owning list comment or the user's literal template.
pub fn resolve_accept_message(
    repo_root: &Path,
    place_id: &str,
    path: &str,
    hunk: &HunkTarget,
    user_settings_path: Option<&Path>,
) -> WtResult<AcceptMessageProposal> {
    Target::load(repo_root, place_id, path, hunk, user_settings_path)?.proposal()
}
/// Stage by default, or use the immediate transaction in either commit mode.
pub fn accept_hunk(
    repo_root: &Path,
    place_id: &str,
    path: &str,
    hunk: &HunkTarget,
    options: &AcceptHunkOptions,
) -> WtResult<AcceptOutcome> {
    let target = Target::load(
        repo_root,
        place_id,
        path,
        hunk,
        options.user_settings_path.as_deref(),
    )?;
    if options
        .immediate_override
        .unwrap_or(target.prefs.accept_commits_immediately)
    {
        target.commit(options)
    } else {
        target.stage(options.dry_run)
    }
}
/// Force a single-hunk commit independently of the configured accept action.
pub fn commit_hunk(
    repo_root: &Path,
    place_id: &str,
    path: &str,
    hunk: &HunkTarget,
    options: &AcceptHunkOptions,
) -> WtResult<AcceptOutcome> {
    Target::load(
        repo_root,
        place_id,
        path,
        hunk,
        options.user_settings_path.as_deref(),
    )?
    .commit(options)
}

pub(super) fn propose(
    prefs: &GitWorkflowSettings,
    path: &str,
    list: Option<(&str, &str)>,
) -> AcceptMessageProposal {
    if let Some((name, comment)) = list.filter(|(_, c)| !c.trim().is_empty()) {
        AcceptMessageProposal {
            message: comment.into(),
            source: AcceptMessageSource::ListComment,
            list_name: Some(name.into()),
        }
    } else {
        AcceptMessageProposal {
            message: prefs.accept_message(path),
            source: AcceptMessageSource::Template,
            list_name: None,
        }
    }
}
