#![deny(unsafe_code)]
//! Worktree manager core engine (`vibe-wt`): git plumbing, 6-tier branch
//! integration ladder, 4-tier config and hook approvals, locked monotonic slot
//! allocation, `.worktreeinclude` 3-pass hydration, hardened shell wrappers,
//! lifecycle hooks, and CLI commands (`init`, `switch`, `remove`, `prune`,
//! `merge`, `list`, `df`, `for-each`, `approvals`, `shell-init`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

pub mod borrow_guard;
pub mod cache;
pub mod cards;
pub mod disk_scan;
pub mod lineage;
pub mod metadata;
pub mod ops_archive;
pub mod sparse;
pub mod standby;

pub mod cli;
pub mod config;
pub mod display;
pub mod env;
pub mod error;
pub mod family;
pub mod forge;
pub mod fs_watch;
pub mod git;
pub mod git_client;
pub mod hooks;
pub mod hydrate;
pub mod lease;
pub mod lifetime;
pub mod list;
pub mod local_history;
pub mod lock_guard;
pub mod marks;
pub mod ops_advance;
pub mod ops_branch;
pub use ops_branch::{
    BranchActionReport, BranchListEntry, BranchListReport, run_branch_adopt, run_branch_create,
    run_branch_delete, run_branch_list, run_branch_rename, run_branch_set_target,
};
pub mod ops_dry_run;
pub mod ops_inspect;
pub mod ops_journal;
pub mod ops_merge;
pub mod ops_promote;
pub mod ops_relocate;
pub mod ops_remove;
pub mod ops_sleep;
pub mod ops_subtree;
pub mod ops_switch;
pub mod ops_trash;
pub mod petname;
pub mod picker;
pub mod recipe;
pub mod recover;
/// Shared object replay and interactive rewrite sessions.
/// ```
/// use vibe_wt::replay_core::RebasePlan;
/// ```
pub mod replay_core;
pub mod repo_settings;
pub mod secret_filter;
pub mod selector;
pub mod shelf;
pub mod shell;
pub mod slots;
pub mod staged_io;
pub mod step;
pub mod template;

pub use cli::{
    Cli, CliLinkMode, HostHooks, WtCli, WtCommand, run_from_args, run_from_args_with_host,
};
pub use config::{
    ApprovalsStore, CliConfigOverrides, HooksConfig, HydrateRule, ResolvedConfig, TemplateVars,
    WtConfigLayer, expand_worktree_path, sanitize_branch_name,
};
pub use env::WtEnv;
pub use error::{WtError, WtResult};
pub use family::{PlaceRelabelReport, run_place_relabel};
pub use git::audit::{AUDIT_ROTATE_BYTES, AuditEntry, CommandAuditLog};
pub use git::integration::{
    IntegrationCheck, IntegrationReason, MAX_PATCH_ID_COMMITS, branch_oid,
    check_branch_integration, is_branch_integrated_into, is_branch_integrated_into_oid,
    resolve_effective_target,
};
pub use git::{
    DefaultBranchResult, DefaultBranchSource, GitCommandOutput, INHERITED_GIT_PATH_VARS,
    LS_REMOTE_TIMEOUT_SECS, RepoContext, WorktreeInfo, canonicalize_with_parents,
    parse_worktree_porcelain_z, run_git, run_git_with_timeout, strip_verbatim_prefix,
    validate_branch_name, worktree_add_args,
};
pub use hooks::{ApprovedHookPlan, HookContext, HookPhase, HookPlan, HookRunResult};
pub use hydrate::{
    BUILTIN_EXCLUDES, HydrateEntryReport, HydrateReport, discover_worktreeinclude_entries,
    hydrate_worktree, resolve_rule_mode,
};
pub use lock_guard::clear_with_consent;
pub use ops_advance::{AdvanceOptions, AdvanceReport, preview_advance, run_advance};
pub use ops_inspect::{
    ApprovalsAction, ApprovalsReport, DfEntry, DfReport, ForEachEntryResult, ForEachReport,
    ListReport, Tri, WorktreeListEntry, run_approvals, run_df, run_for_each,
    run_for_each_with_capture, run_list,
};
pub use ops_inspect::{
    BranchSnapshotEntry, BranchSnapshotEntryKind, BranchSnapshotFile, BranchSnapshotListing,
    BranchStatusGlyph, BranchTreeInventory, BranchTreeNode, inspect_branch_tree_inventory,
    list_branch_snapshot_dir, read_branch_snapshot_file,
};
pub use ops_inspect::{PlaceQuickPreview, QuickPreviewCommit, inspect_place_quick_preview};
pub use ops_merge::{MergeOptions, MergeReport, run_merge};
pub use ops_remove::{CleanLeafVerdict, classify_clean_leaf_place};
pub use ops_remove::{
    DEFAULT_PRUNE_MIN_AGE_SECS, PruneCandidate, PruneOptions, PruneReport, PruneSkipped,
    RemoveOptions, RemoveReport, parse_duration_secs, run_prune, run_remove,
};
pub use ops_switch::{
    InPlaceSwitchDryRunReport, InPlaceSwitchOptions, InPlaceSwitchReport, InitHydratedEntry,
    InitOptions, InitReport, ResourcesRecreateReport, SwitchOptions, SwitchReport,
    finalize_pending_child, mark_pending_child_partial, preview_switch_in_place, run_init,
    run_resources_recreate, run_switch, run_switch_in_place,
};
pub use ops_trash::{
    DrainReport, StagedTrash, drain_trash, drain_trash_with_placeholder, remove_tree_nofollow,
    spawn_background_drain, stage_to_trash, trash_lock_path, trash_root,
};
pub use petname::{allocate_unique_petname, generate_petname, is_valid_literal_branch_name};
pub use selector::{is_node_id_token, resolve_effective_port_slot, resolve_worktree_selector};
pub use shell::{
    ShellKind, SymlinkMapping, preserve_subdir, shell_init, withdraw_missing_cd_target,
    write_cd_directive,
};
pub use slots::{
    DEFAULT_PORT_STRIDE, RegisteredRepo, RepoRegistry, SlotAllocator, SlotEnvVars, SlotRecord,
    SlotState,
};

mod ops_undo;
pub use ops_inspect::{StatusReport, run_status};
pub use ops_undo::*;
pub use shelf::{
    SHELF_SCHEMA_VERSION, ShelfCaptureHooks, ShelfConflict, ShelfConflictKind, ShelfEntryKind,
    ShelfLayerEntry, ShelfManifest, ShelfRestoreOutcome, ShelfStore,
};

pub use ops_remove::{
    PruneBranchSkipped, PruneBranchesOptions, PruneBranchesReport, PrunedBranchEntry,
    run_prune_branches,
};
