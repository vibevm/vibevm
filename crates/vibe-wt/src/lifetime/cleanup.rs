#![deny(unsafe_code)]
use crate::error::WtResult;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Mutex,
};
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    #[default]
    Delete,
    Archive,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KeepWhen {
    #[default]
    Uncommitted,
    AnyLocalFiles,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub merged: bool,
    pub unchanged: bool,
    pub unchanged_days: u16,
    pub inactive: bool,
    pub inactive_days: u16,
    pub action: Action,
    pub automation: bool,
    pub workers: bool,
    pub bots: bool,
    pub keep_when: KeepWhen,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            merged: false,
            unchanged: false,
            unchanged_days: 1,
            inactive: false,
            inactive_days: 30,
            action: Action::Delete,
            automation: false,
            workers: false,
            bots: false,
            keep_when: KeepWhen::Uncommitted,
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "lowercase", deny_unknown_fields)]
pub enum Override {
    Off {},
    Custom { rules: Rules },
}
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub global: Rules,
    pub repositories: BTreeMap<String, Override>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    UnsupportedPolicy,
    ArchiveUnsupported(String),
    Busy,
}
impl Policy {
    pub fn with_repository(mut self, repo: &str, env: &crate::WtEnv) -> Result<Self, Refusal> {
        let path = Path::new(repo);
        let root = if path.is_absolute() {
            // The common Git directory identifies the member, not the settings directory.
            Some(if path.ends_with(".git") {
                path.parent().unwrap_or(path)
            } else {
                path
            })
        } else {
            env.repo_root_hint.as_deref()
        };
        let settings = match root {
            Some(root) => crate::repo_settings::Settings::for_checkout(env, root),
            None => crate::repo_settings::Settings::load(env),
        }
        .map_err(|_| Refusal::UnsupportedPolicy)?;
        if let Some(value) = settings.repo("workspace_cleanup_policy") {
            let policy = if value.as_str() == Some("off") {
                Override::Off {}
            } else if let Some(table) = value
                .as_table()
                .filter(|t| t.contains_key("automation_runs"))
            {
                // Unlike the host section, a registered override replaces all seven rules.
                let keys = [
                    "merged",
                    "unchanged",
                    "inactive",
                    "automation_runs",
                    "orchestration_workers",
                    "bot_workspaces",
                    "keep_ignored_files",
                ];
                if table.len() != keys.len()
                    || !keys.iter().all(|k| table.contains_key(*k))
                    || !table["keep_ignored_files"].is_str()
                    || ["unchanged", "inactive"]
                        .iter()
                        .any(|k| !table[*k].as_table().is_some_and(|t| t.len() == 2))
                {
                    return Err(Refusal::UnsupportedPolicy);
                }
                Override::Custom {
                    rules: Self::from_settings(table, Default::default())?.global,
                }
            } else if value.get("mode").is_some() {
                value
                    .clone()
                    .try_into()
                    .map_err(|_| Refusal::UnsupportedPolicy)?
            } else {
                Override::Custom {
                    rules: value
                        .clone()
                        .try_into()
                        .map_err(|_| Refusal::UnsupportedPolicy)?,
                }
            };
            if matches!(&policy,Override::Custom{rules} if !rules.valid()) {
                return Err(Refusal::UnsupportedPolicy);
            }
            self.repositories.insert(repo.into(), policy);
        }
        Ok(self)
    }

    pub(crate) fn for_prune(env: &crate::WtEnv, repo: &Path) -> Result<Self, Refusal> {
        let mut table = toml::Table::new();
        if let Some(root) = &env.vibe_settings {
            let raw = crate::recipe::storage::read(&root.join("settings.toml"), 4 * 1024 * 1024)
                .map_err(|_| Refusal::UnsupportedPolicy)?
                .unwrap_or_default();
            let doc: toml::Table = toml::from_str(&raw).map_err(|_| Refusal::UnsupportedPolicy)?;
            if let Some(value) = doc.get("agents").and_then(|a| a.get("cleanup")) {
                table = value.as_table().ok_or(Refusal::UnsupportedPolicy)?.clone();
            } else {
                // An explicit legacy prune still requests integrated branches when no policy exists.
                table.insert("merged".into(), true.into());
            }
        } else {
            table.insert("merged".into(), true.into());
        }
        Self::from_settings(&table, Default::default())?
            .with_repository(&repo.to_string_lossy(), env)
    }

    /// Apply the host-resolved agents.cleanup section without overriding repository holds.
    pub fn from_settings(
        t: &toml::Table,
        repositories: BTreeMap<String, Override>,
    ) -> Result<Self, Refusal> {
        let flag = |k: &str| match t.get(k) {
            None => Ok(false),
            Some(v) => v.as_bool().ok_or(Refusal::UnsupportedPolicy),
        };
        let retention = |k: &str, default| {
            let Some(v) = t.get(k) else {
                return Ok((false, default));
            };
            let enabled = v
                .get("enabled")
                .and_then(|v| v.as_bool())
                .ok_or(Refusal::UnsupportedPolicy)?;
            let days = v
                .get("after_days")
                .and_then(|v| v.as_integer())
                .filter(|n| (1..=3650).contains(n))
                .ok_or(Refusal::UnsupportedPolicy)?;
            Ok((enabled, days as u16))
        };
        let (inactive, inactive_days) = retention("inactive", 30)?;
        let (unchanged, unchanged_days) = retention("unchanged", 1)?;
        Ok(Self {
            repositories,
            global: Rules {
                inactive,
                inactive_days,
                unchanged,
                unchanged_days,
                merged: flag("merged")?,
                automation: flag("automation_runs")?,
                workers: flag("orchestration_workers")?,
                bots: flag("bot_workspaces")?,
                keep_when: match t.get("keep_ignored_files") {
                    None | Some(toml::Value::Boolean(false)) => KeepWhen::Uncommitted,
                    Some(toml::Value::Boolean(true)) => KeepWhen::AnyLocalFiles,
                    Some(v) if v.as_str() == Some("any-local-files") => KeepWhen::AnyLocalFiles,
                    Some(v) if v.as_str() == Some("uncommitted") => KeepWhen::Uncommitted,
                    _ => return Err(Refusal::UnsupportedPolicy),
                },
                ..Rules::default()
            },
        })
    }

    pub fn parse(bytes: &[u8], archive_supported: bool) -> Result<(Self, Vec<Refusal>), Refusal> {
        let mut policy: Self =
            serde_json::from_slice(bytes).map_err(|_| Refusal::UnsupportedPolicy)?;
        let mut notices = vec![];
        let mut validate = |id: &str, r: &mut Rules| {
            if id.trim().is_empty() || !r.valid() {
                return Err(Refusal::UnsupportedPolicy);
            }
            if !archive_supported && r.action == Action::Archive && r.inactive {
                r.inactive = false;
                notices.push(Refusal::ArchiveUnsupported(id.into()));
            }
            Ok(())
        };
        validate("global", &mut policy.global)?;
        for (id, rule) in &mut policy.repositories {
            if id.trim().is_empty() {
                return Err(Refusal::UnsupportedPolicy);
            }
            if let Override::Custom { rules } = rule {
                validate(id, rules)?
            }
        }
        Ok((policy, notices))
    }
}
impl Rules {
    fn valid(&self) -> bool {
        (1..=3650).contains(&self.inactive_days) && (1..=3650).contains(&self.unchanged_days)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hold {
    Root,
    Disabled,
    NoRules,
    Pinned,
    Unmatched,
    Recent,
    GitLocked,
    Active,
    LiveAgent,
    BotWork,
    SharedBot,
    BotStorage,
    OpenPr,
    Terminal,
    UnknownTerminal,
    Editor,
    Dirty,
    Unpushed,
    LocalFiles,
    UnknownGit,
    StoppedWsl,
    Sibling,
}
#[derive(Default, Clone)]
pub struct Member {
    pub repo: String,
    pub git_verified: bool,
    pub merged: bool,
    pub unchanged: bool,
    pub holds: BTreeSet<Hold>,
}
#[derive(Default, Clone)]
pub struct Candidate {
    /// Host-qualified identity.
    pub id: String,
    pub enclosing: Option<String>,
    pub siblings: Vec<String>,
    pub members: Vec<Member>,
    pub created_ms: u64,
    pub active_ms: u64,
    pub automation: bool,
    pub worker: bool,
    pub bot: bool,
}
impl Candidate {
    /// Workspace-wide protections are additive to each repository’s own evidence.
    #[must_use]
    pub fn with_runtime_holds(mut self, pinned: bool, dirty_buffers: bool) -> Self {
        for member in &mut self.members {
            if pinned {
                member.holds.insert(Hold::Pinned);
            }
            if dirty_buffers {
                member.holds.insert(Hold::Editor);
            }
        }
        self
    }
}
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Verdict {
    pub id: String,
    pub decision: Result<Action, Hold>,
    pub risks: BTreeMap<String, BTreeSet<Hold>>,
}
impl Verdict {
    pub fn escalated_since(&self, old: &Self) -> bool {
        self.id != old.id
            || self.risks.keys().ne(old.risks.keys())
            || self
                .risks
                .iter()
                .any(|(repo, r)| !old.risks.get(repo).is_some_and(|s| r.is_subset(s)))
    }
}
fn evaluate(c: &Candidate, p: &Policy, now: u64, bots: bool) -> Verdict {
    let age = now.saturating_sub(c.active_ms.max(c.created_ms));
    let mut risks = BTreeMap::new();
    let mut holds = BTreeSet::new();
    let mut action = None;
    for m in &c.members {
        let mut h = m.holds.clone();
        if !m.git_verified {
            h.insert(Hold::UnknownGit);
        }
        if !bots {
            h.remove(&Hold::SharedBot);
        }
        if m.repo.is_empty() || risks.insert(m.repo.clone(), h.clone()).is_some() {
            holds.insert(Hold::UnknownGit);
        }
        let r = match p.repositories.get(&m.repo) {
            Some(Override::Off {}) => {
                holds.insert(Hold::Disabled);
                holds.extend(h);
                continue;
            }
            Some(Override::Custom { rules }) => rules,
            None => &p.global,
        };
        if r.keep_when == KeepWhen::Uncommitted {
            h.remove(&Hold::LocalFiles);
        }
        holds.extend(h);
        if !r.valid()
            || !(r.merged
                || r.unchanged
                || r.inactive
                || r.automation
                || r.workers
                || r.bots && bots)
        {
            holds.insert(Hold::NoRules);
            continue;
        }
        let next = if r.merged && m.merged
            || r.unchanged && m.unchanged && age >= u64::from(r.unchanged_days) * 86_400_000
            || r.automation && c.automation
            || r.workers && c.worker
            || r.bots && bots && c.bot
        {
            Action::Delete
        } else if r.inactive && age >= u64::from(r.inactive_days) * 86_400_000 {
            r.action
        } else {
            holds.insert(Hold::Unmatched);
            continue;
        };
        if action.replace(next).is_some_and(|a| a != next) {
            holds.insert(Hold::Unmatched);
        }
    }
    if age < 3_600_000 {
        holds.insert(Hold::Recent);
    }
    let decision = match holds.first() {
        Some(h) => Err(*h),
        None => action.ok_or(Hold::UnknownGit),
    };
    Verdict {
        id: c.id.clone(),
        decision,
        risks,
    }
}
pub fn evaluate_cleanup_plan(
    candidates: &[Candidate],
    policy: &Policy,
    now_ms: u64,
    bots: bool,
) -> Vec<Verdict> {
    let mut rows = Vec::new();
    let mut blocked = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for c in candidates {
        if c.id.is_empty() || !ids.insert(&c.id) {
            blocked.insert(&c.id);
        }
    }
    for c in candidates {
        if c.enclosing.as_ref().is_some_and(|id| ids.contains(id)) {
            blocked.insert(&c.id);
            continue;
        }
        let row = evaluate(c, policy, now_ms, bots);
        if row.decision.is_err() {
            blocked.insert(&c.id);
        }
        rows.push(row);
    }
    loop {
        let before = blocked.len();
        for c in candidates {
            if blocked.contains(&c.id)
                || c.siblings
                    .iter()
                    .any(|id| !ids.contains(id) || blocked.contains(id))
            {
                blocked.insert(&c.id);
                blocked.extend(&c.siblings);
            }
        }
        if before == blocked.len() {
            break;
        }
    }
    for r in &mut rows {
        if r.decision.is_ok() && blocked.contains(&r.id) {
            r.decision = Err(Hold::Sibling);
        }
    }
    rows
}
#[derive(Default, Debug, Deserialize, Serialize, Clone)]
pub struct Report {
    pub deleted: u64,
    pub archived: u64,
    pub reclaimed_bytes: u64,
}
static RUN: Mutex<()> = Mutex::new(());
pub fn history(common: &Path) -> WtResult<Vec<Report>> {
    super::read_store(common, "cleanup-history")
}
/// The host supplies fresh evidence under the run lock and applies only unchanged approvals.
pub fn execute(
    common: &Path,
    approved: &[Verdict],
    refresh: impl FnOnce() -> Vec<Verdict>,
    mut apply: impl FnMut(&str, Action) -> WtResult<u64>,
) -> WtResult<Report> {
    let _guard = RUN.lock().unwrap_or_else(|e| e.into_inner());
    let mut report = Report::default();
    let fresh = refresh();
    let allowed: Vec<_> = approved.iter().filter(|v| v.decision.is_ok()).collect();
    if allowed.is_empty() || allowed.iter().any(|v| !fresh.contains(v)) {
        return Ok(report);
    }
    for v in allowed {
        if let Ok(action) = v.decision {
            let bytes = apply(&v.id, action)?;
            report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(bytes);
            match action {
                Action::Delete => report.deleted += 1,
                Action::Archive => report.archived += 1,
            }
        }
    }
    super::update_store(common, "cleanup-history", |rows| {
        rows.push(report.clone());
        ((), true)
    })?;
    Ok(report)
}
#[derive(Debug, PartialEq, Eq)]
pub enum Picker {
    Hidden,
    Selectable,
    Locked(Hold),
}
pub fn picker(all: bool, blockers: &BTreeSet<Hold>) -> Picker {
    if blockers.is_empty() {
        Picker::Selectable
    } else if all
        && blockers
            .iter()
            .all(|h| matches!(h, Hold::GitLocked | Hold::StoppedWsl))
    {
        Picker::Locked(if blockers.contains(&Hold::StoppedWsl) {
            Hold::StoppedWsl
        } else {
            Hold::GitLocked
        })
    } else {
        Picker::Hidden
    }
}

/// Shared integration proof for lifetime pruning and host cleanup.
pub fn merged(repo: &crate::RepoContext, branch: &str, target: &str) -> WtResult<bool> {
    Ok(branch != target
        && crate::git::integration::check_branch_integration(repo, branch, target)?
            .reason
            .is_some())
}
impl Member {
    /// Supplement runtime holds with local checkout evidence. Failed probes never imply cleanliness.
    pub fn inspect(
        &mut self,
        repo: &crate::RepoContext,
        wt: &crate::WorktreeInfo,
        target: &str,
    ) -> WtResult<()> {
        self.git_verified = false;
        self.merged = false;
        if crate::ops_remove::gates::is_main_worktree(repo, &wt.path) {
            self.holds.insert(Hold::Root);
        }
        if wt.is_locked {
            self.holds.insert(Hold::GitLocked);
        }
        if wt.is_bare
            || wt.is_prunable
            || wt.is_detached
            || target.is_empty()
            || crate::git::worktree_has_active_clean_filter(&wt.path)?
        {
            return Ok(());
        }
        let Some(branch) = wt.branch.as_deref() else {
            return Ok(());
        };
        if crate::lease::inspect_worktree_lease_readonly(&repo.git_common_dir, &wt.path)?
            .is_some_and(|(_, live)| live)
        {
            self.holds.insert(Hold::LiveAgent);
        }
        let status = repo.git(
            &wt.path,
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--ignored",
                "--untracked-files=all",
            ],
        )?;
        if !status.success {
            return Ok(());
        }
        for row in status.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            self.holds.insert(if row.starts_with(b"!! ") {
                Hold::LocalFiles
            } else {
                Hold::Dirty
            });
        }
        self.merged = merged(repo, branch, target)?;
        if !self.merged {
            let ahead = repo.git_checked(
                &wt.path,
                &["rev-list", "--max-count=1", "HEAD", "--not", "--remotes"],
            )?;
            if !ahead.is_empty() {
                self.holds.insert(Hold::Unpushed);
            }
        }
        self.git_verified = true;
        Ok(())
    }
}
