//! Worktree manager core engine (`vibe-wt`): git plumbing, 6-tier branch
//! integration ladder, 4-tier config and hook approvals, locked monotonic slot
//! allocation, `.worktreeinclude` 3-pass hydration, and hardened shell wrappers.

#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#OVERRIDE-CONTROLS");

pub mod config;
pub mod env;
pub mod error;
pub mod git;
pub mod hydrate;
pub mod shell;
pub mod slots;

pub use config::{
    ApprovalsStore, CliConfigOverrides, HooksConfig, HydrateRule, ResolvedConfig, TemplateVars,
    WtConfigLayer, expand_worktree_path, sanitize_branch_name,
};
pub use env::WtEnv;
pub use error::{WtError, WtResult};
pub use git::audit::{AUDIT_ROTATE_BYTES, AuditEntry, CommandAuditLog};
pub use git::integration::{
    IntegrationCheck, IntegrationReason, MAX_PATCH_ID_COMMITS, check_branch_integration,
    resolve_effective_target,
};
pub use git::{
    DefaultBranchResult, DefaultBranchSource, GitCommandOutput, INHERITED_GIT_PATH_VARS,
    LS_REMOTE_TIMEOUT_SECS, RepoContext, WorktreeInfo, canonicalize_with_parents,
    parse_worktree_porcelain_z, run_git, run_git_with_timeout, strip_verbatim_prefix,
    validate_branch_name, worktree_add_args,
};
pub use hydrate::{
    BUILTIN_EXCLUDES, HydrateEntryReport, HydrateReport, discover_worktreeinclude_entries,
    hydrate_worktree, resolve_rule_mode,
};
pub use shell::{
    ShellKind, SymlinkMapping, preserve_subdir, shell_init, withdraw_missing_cd_target,
    write_cd_directive,
};
pub use slots::{
    DEFAULT_PORT_STRIDE, RegisteredRepo, RepoRegistry, SlotAllocator, SlotEnvVars, SlotRecord,
    SlotState,
};
