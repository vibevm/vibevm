//! Compile-time TOCTOU-safe lifecycle hook approval and execution.
//!
//! Checked-in repository configuration (`.vwt.toml`) is an untrusted execution
//! surface. [`HookPlan`] snapshots raw hook templates once at the command gate
//! and validates them against [`ApprovalsStore`], freezing approved templates
//! into an opaque [`ApprovedHookPlan`]. Because [`ApprovedHookPlan`] has no
//! public constructor other than [`ApprovedHookPlan::empty`] and
//! [`HookPlan::approve`], a mid-command checkout or rebase cannot swap in
//! unapproved hooks.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

#[cfg(unix)]
mod control_unix;
#[cfg(windows)]
mod control_windows;
mod exec;
mod ledger;
mod logs;
mod protocol;
mod runner;
pub use runner::{
    CancelWorktreeHooksReport, cancel_hook, cancel_worktree_hooks, clear_unverified_hook_run,
    hook_logs, hook_status, launch_phases_pipeline, launch_pipeline, resolve_worktree_run_id,
    run_pipeline,
};

// A synchronous dispatch may nest, and independent embedding threads can dispatch
// concurrently. Restore the previous scheduling policy even on unwind.
#[derive(Clone, Copy, Default)]
struct Schedule {
    wait: Option<bool>,
    machine_output: bool,
}
thread_local! { static SCHEDULE: std::cell::Cell<Schedule> = const { std::cell::Cell::new(Schedule{wait:None,machine_output:false}) }; }
pub(crate) fn with_scheduling<T>(
    wait: Option<bool>,
    machine_output: bool,
    run: impl FnOnce() -> T,
) -> T {
    struct Restore(Schedule);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCHEDULE.set(self.0);
        }
    }
    let _restore = Restore(SCHEDULE.replace(Schedule {
        wait,
        machine_output,
    }));
    run()
}

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{ApprovalsStore, CliConfigOverrides, HooksConfig, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::RepoContext;

use exec::{hook_command, prompt_tty_confirmation};

/// Lifecycle phases supported by `vwt` hooks.
///
/// ```
/// use vibe_wt::hooks::HookPhase;
///
/// assert_eq!(HookPhase::PreSwitch.as_str(), "pre-switch");
/// assert_eq!(HookPhase::PostRemove.to_string(), "post-remove");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum HookPhase {
    /// Executed before switching worktrees.
    PreSwitch,
    /// Executed after switching worktrees.
    PostSwitch,
    /// Executed before hydrating/initializing a worktree.
    PreInit,
    /// Executed after hydrating/initializing a worktree.
    PostInit,
    /// Executed before merging a worktree branch into its target.
    PreMerge,
    /// Executed after merging a worktree branch into its target.
    PostMerge,
    /// Executed before removing a worktree.
    PreRemove,
    /// Executed after removing a worktree.
    PostRemove,
}

impl HookPhase {
    /// Canonical kebab-case phase name.
    ///
    /// ```
    /// use vibe_wt::hooks::HookPhase;
    ///
    /// assert_eq!(HookPhase::PostInit.as_str(), "post-init");
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PreSwitch => "pre-switch",
            Self::PostSwitch => "post-switch",
            Self::PreInit => "pre-init",
            Self::PostInit => "post-init",
            Self::PreMerge => "pre-merge",
            Self::PostMerge => "post-merge",
            Self::PreRemove => "pre-remove",
            Self::PostRemove => "post-remove",
        }
    }

    /// Return all hook phases in lifecycle order.
    ///
    /// ```
    /// use vibe_wt::hooks::HookPhase;
    ///
    /// assert_eq!(HookPhase::all().len(), 8);
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn all() -> [Self; 8] {
        [
            Self::PreSwitch,
            Self::PostSwitch,
            Self::PreInit,
            Self::PostInit,
            Self::PreMerge,
            Self::PostMerge,
            Self::PreRemove,
            Self::PostRemove,
        ]
    }

    pub(crate) fn commands_in(self, hooks: &HooksConfig) -> &[String] {
        match self {
            Self::PreSwitch => &hooks.pre_switch,
            Self::PostSwitch => &hooks.post_switch,
            Self::PreInit => &hooks.pre_init,
            Self::PostInit => &hooks.post_init,
            Self::PreMerge => &hooks.pre_merge,
            Self::PostMerge => &hooks.post_merge,
            Self::PreRemove => &hooks.pre_remove,
            Self::PostRemove => &hooks.post_remove,
        }
    }
}

impl fmt::Display for HookPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Runtime context supplied when rendering and executing an approved hook phase.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::hooks::HookContext;
///
/// let ctx = HookContext {
///     repo: "demo".to_owned(),
///     repo_root: PathBuf::from("/ws/demo"),
///     worktree_path: PathBuf::from("/ws/demo.feat"),
///     branch: "feat".to_owned(),
///     target_branch: Some("main".to_owned()),
///     slot: Some(1),
///     port_offset: Some(100),
/// };
/// assert_eq!(ctx.slot, Some(1));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HookContext {
    /// Repository short name (`{repo}`).
    pub repo: String,
    /// Repository root path (`{repo_path}`).
    pub repo_root: PathBuf,
    /// Worktree directory where the hook runs (`{worktree}`).
    pub worktree_path: PathBuf,
    /// Branch name associated with the worktree (`{branch}`).
    pub branch: String,
    /// Optional target/base branch name (`{target}`).
    pub target_branch: Option<String>,
    /// Optional allocated slot (`{slot}`).
    pub slot: Option<u32>,
    /// Optional slot port offset (`{port_offset}`).
    pub port_offset: Option<u32>,
}

/// Execution receipt returned for each hook command that ran.
///
/// ```
/// use vibe_wt::hooks::{HookPhase, HookRunResult};
///
/// let receipt = HookRunResult {
///     phase: HookPhase::PostInit,
///     command: "echo ok".to_owned(),
///     exit_code: Some(0),
/// };
/// assert_eq!(receipt.exit_code, Some(0));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HookRunResult {
    /// Lifecycle phase executed.
    pub phase: HookPhase,
    /// Rendered command string that was spawned.
    pub command: String,
    /// Child process exit status code.
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlannedHook {
    phase: HookPhase,
    raw_template: String,
}

/// Unapproved snapshot of hook templates collected at the command gate.
///
/// Convert into an executable [`ApprovedHookPlan`] via [`HookPlan::approve`].
///
/// ```
/// use vibe_wt::config::{ApprovalsStore, HooksConfig};
/// use vibe_wt::hooks::{HookPhase, HookPlan};
///
/// let mut hooks = HooksConfig::default();
/// hooks.post_init.push("echo ready".to_owned());
/// let plan = HookPlan::from_hooks("/repo/.git", &hooks, &[HookPhase::PostInit]);
/// let store = ApprovalsStore::default();
/// // Non-TTY without --yes fails closed:
/// assert!(plan.clone().approve(&store, false, false).is_err());
/// // Ephemeral --yes succeeds without mutating approvals:
/// let approved = plan.approve(&store, true, false).unwrap();
/// assert_eq!(approved.commands_for(HookPhase::PostInit), vec!["echo ready"]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HookPlan {
    repo_key: String,
    entries: Vec<PlannedHook>,
}

impl HookPlan {
    /// Build a [`HookPlan`] directly from an already-loaded [`HooksConfig`].
    ///
    /// ```
    /// use vibe_wt::config::HooksConfig;
    /// use vibe_wt::hooks::{HookPhase, HookPlan};
    ///
    /// let plan = HookPlan::from_hooks("/repo/.git", &HooksConfig::default(), &[HookPhase::PreSwitch]);
    /// assert!(plan.is_empty());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn from_hooks(
        repo_key: impl Into<String>,
        hooks: &HooksConfig,
        phases: &[HookPhase],
    ) -> Self {
        let mut entries = Vec::new();
        for &phase in phases {
            for cmd in phase.commands_in(hooks) {
                let trimmed = cmd.trim();
                if !trimmed.is_empty() {
                    entries.push(PlannedHook {
                        phase,
                        raw_template: cmd.clone(),
                    });
                }
            }
        }
        Self {
            repo_key: repo_key.into(),
            entries,
        }
    }

    /// Snapshot hook templates once at the command gate from the 4-tier config cascade.
    ///
    /// ```
    /// use std::process::Command;
    /// use vibe_wt::config::CliConfigOverrides;
    /// use vibe_wt::env::WtEnv;
    /// use vibe_wt::git::RepoContext;
    /// use vibe_wt::hooks::{HookPhase, HookPlan};
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path()).status().unwrap().success());
    /// let repo = RepoContext::discover(dir.path()).unwrap();
    /// let plan = HookPlan::collect(&repo, Some(dir.path()), &WtEnv::empty(), &CliConfigOverrides::default(), &[HookPhase::PreInit]).unwrap();
    /// assert!(plan.is_empty());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn collect(
        repo: &RepoContext,
        worktree_dir: Option<&Path>,
        env: &WtEnv,
        cli: &CliConfigOverrides,
        phases: &[HookPhase],
    ) -> WtResult<Self> {
        let cfg = ResolvedConfig::load(repo, worktree_dir, env, cli)?;
        let repo_key = repo.git_common_dir.to_string_lossy().into_owned();
        Ok(Self::from_hooks(repo_key, &cfg.hooks, phases))
    }

    /// Return `true` if no hooks are scheduled in any requested phase.
    ///
    /// ```
    /// use vibe_wt::config::HooksConfig;
    /// use vibe_wt::hooks::{HookPhase, HookPlan};
    ///
    /// let plan = HookPlan::from_hooks("/repo/.git", &HooksConfig::default(), &[HookPhase::PreMerge]);
    /// assert!(plan.is_empty());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Validate all raw hook templates against `store` and freeze them into an
    /// opaque [`ApprovedHookPlan`].
    ///
    /// - Templates already recorded in `store` for the exact `repo_key` pass immediately.
    /// - `yes = true` approves unapproved templates ephemerally for this single
    ///   invocation and NEVER mutates `store` or writes `approvals.toml`.
    /// - `is_tty = false` without `yes` fails closed immediately with
    ///   [`WtError::HookApprovalRequired`].
    /// - `is_tty = true` without `yes` prompts interactively on stderr/stdin.
    ///
    /// ```
    /// use vibe_wt::config::{ApprovalsStore, HooksConfig};
    /// use vibe_wt::hooks::{HookPhase, HookPlan};
    ///
    /// let mut hooks = HooksConfig::default();
    /// hooks.pre_switch.push("echo switching".to_owned());
    /// let mut store = ApprovalsStore::default();
    /// store.approve("/repo/.git", "echo switching").unwrap();
    /// let approved = HookPlan::from_hooks("/repo/.git", &hooks, &[HookPhase::PreSwitch])
    ///     .approve(&store, false, false)
    ///     .unwrap();
    /// assert!(!approved.is_empty());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn approve(
        self,
        store: &ApprovalsStore,
        yes: bool,
        is_tty: bool,
    ) -> WtResult<ApprovedHookPlan> {
        self.approve_with_prompt(store, yes, is_tty, prompt_tty_confirmation)
    }

    /// Same as [`HookPlan::approve`], with an injectable confirmation closure for
    /// interactive TTY prompting.
    ///
    /// ```
    /// use vibe_wt::config::{ApprovalsStore, HooksConfig};
    /// use vibe_wt::hooks::{HookPhase, HookPlan};
    ///
    /// let mut hooks = HooksConfig::default();
    /// hooks.pre_merge.push("cargo test".to_owned());
    /// let plan = HookPlan::from_hooks("/repo/.git", &hooks, &[HookPhase::PreMerge]);
    /// let approved = plan
    ///     .approve_with_prompt(&ApprovalsStore::default(), false, true, |_, _| true)
    ///     .unwrap();
    /// assert_eq!(approved.commands_for(HookPhase::PreMerge), vec!["cargo test"]);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn approve_with_prompt<F>(
        self,
        store: &ApprovalsStore,
        yes: bool,
        is_tty: bool,
        mut prompt: F,
    ) -> WtResult<ApprovedHookPlan>
    where
        F: FnMut(HookPhase, &str) -> bool,
    {
        for entry in &self.entries {
            if store.is_approved(&self.repo_key, &entry.raw_template) {
                continue;
            }
            if yes {
                continue;
            }
            if !is_tty || !prompt(entry.phase, &entry.raw_template) {
                return Err(WtError::HookApprovalRequired {
                    repo_key: self.repo_key,
                    phase: entry.phase.as_str().to_owned(),
                    commands: vec![entry.raw_template.clone()],
                });
            }
        }
        Ok(ApprovedHookPlan {
            repo_key: Some(self.repo_key),
            entries: self.entries,
        })
    }
}

/// Opaque, compile-time TOCTOU-safe set of pre-approved lifecycle hooks.
///
/// Can ONLY be constructed via [`ApprovedHookPlan::empty`] or [`HookPlan::approve`].
///
/// ```
/// use vibe_wt::hooks::{ApprovedHookPlan, HookPhase};
///
/// let plan = ApprovedHookPlan::empty();
/// assert!(plan.is_empty());
/// assert!(plan.commands_for(HookPhase::PostSwitch).is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ApprovedHookPlan {
    repo_key: Option<String>,
    entries: Vec<PlannedHook>,
}

impl ApprovedHookPlan {
    /// Construct an empty [`ApprovedHookPlan`] that executes no hooks.
    ///
    /// ```
    /// use vibe_wt::hooks::ApprovedHookPlan;
    ///
    /// assert!(ApprovedHookPlan::empty().is_empty());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn empty() -> Self {
        Self {
            repo_key: None,
            entries: Vec::new(),
        }
    }

    /// Return `true` if this approved plan has no commands in any phase.
    ///
    /// ```
    /// use vibe_wt::hooks::ApprovedHookPlan;
    ///
    /// assert!(ApprovedHookPlan::empty().is_empty());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Inspect frozen raw command templates scheduled for `phase`.
    ///
    /// ```
    /// use vibe_wt::hooks::{ApprovedHookPlan, HookPhase};
    ///
    /// let plan = ApprovedHookPlan::empty();
    /// assert!(plan.commands_for(HookPhase::PreRemove).is_empty());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn commands_for(&self, phase: HookPhase) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|e| e.phase == phase)
            .map(|e| e.raw_template.as_str())
            .collect()
    }

    /// Execute every frozen command registered for `phase`, scrubbing
    /// [`INHERITED_GIT_PATH_VARS`] before spawning each hook process.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_wt::config::{ApprovalsStore, HooksConfig};
    /// use vibe_wt::hooks::{HookContext, HookPhase, HookPlan};
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let mut hooks = HooksConfig::default();
    /// hooks.post_init.push("git --version".to_owned());
    /// let approved = HookPlan::from_hooks("/repo/.git", &hooks, &[HookPhase::PostInit])
    ///     .approve(&ApprovalsStore::default(), true, false)
    ///     .unwrap();
    /// let ctx = HookContext {
    ///     repo: "demo".to_owned(),
    ///     repo_root: dir.path().to_path_buf(),
    ///     worktree_path: dir.path().to_path_buf(),
    ///     branch: "main".to_owned(),
    ///     target_branch: Some("main".to_owned()),
    ///     slot: Some(0),
    ///     port_offset: Some(0),
    /// };
    /// let ran = approved.run_phase(HookPhase::PostInit, &ctx).unwrap();
    /// assert_eq!(ran.len(), 1);
    /// assert_eq!(ran[0].exit_code, Some(0));
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn run_phase(&self, phase: HookPhase, ctx: &HookContext) -> WtResult<Vec<HookRunResult>> {
        if let Some(wait) = SCHEDULE.get().wait
            && matches!(
                phase,
                HookPhase::PostInit | HookPhase::PostSwitch | HookPhase::PostMerge
            )
            && self.entries.iter().any(|e| e.phase == phase)
        {
            let common = self
                .repo_key
                .as_deref()
                .ok_or_else(|| WtError::InvalidInput {
                    field: "hooks".into(),
                    reason: "missing approved repository identity".into(),
                })?;
            let exe = std::env::current_exe().map_err(|e| WtError::io("vwt", e))?;
            launch_pipeline(self, phase, ctx, std::path::Path::new(common), &exe, wait)?;
            return Ok(Vec::new());
        }
        self.run_phase_foreground(phase, ctx)
    }

    pub(super) fn run_phase_foreground(
        &self,
        phase: HookPhase,
        ctx: &HookContext,
    ) -> WtResult<Vec<HookRunResult>> {
        let mut results = Vec::new();
        for entry in self.entries.iter().filter(|e| e.phase == phase) {
            let vars = crate::template::hook_vars(ctx, phase, self.repo_key.as_deref());
            let rendered = crate::template::eval_template(
                &entry.raw_template,
                crate::cli::EvalContext::Hook,
                &vars,
                "approved hooks",
                phase.as_str(),
            )?;
            let mut command = hook_command(&rendered, phase, ctx);
            if SCHEDULE.get().machine_output {
                command.stdout(std::io::stderr());
            }
            let status = command
                .status()
                .map_err(|e| WtError::io(&ctx.worktree_path, e))?;
            if !status.success() {
                return Err(WtError::HookFailed {
                    phase: phase.as_str().to_owned(),
                    command: rendered,
                    code: status.code(),
                });
            }
            results.push(HookRunResult {
                phase,
                command: rendered,
                exit_code: status.code(),
            });
        }
        Ok(results)
    }
}
