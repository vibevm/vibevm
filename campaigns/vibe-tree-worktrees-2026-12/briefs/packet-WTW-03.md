##subagent-quiet-clause

# Mode 3 Execution Packet — `WTW-03` (Guarded Worktree Lifecycle Actions `n`/`m`/`d`, Host Child Hydration & Active-Root/CWD/Busy Interlock)

You are executing **Wave 3 (`WTW-03`)** of Cycle C (`vibe-tree-worktrees-2026-12`) on branch `wtw/WTW-03` rooted at `098d475d97789773ccbfd1b37530eb622c96c4e2`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/CONTRACT.md` (Section 3 & Section 6)
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-03.md`
3. Your permitted write files below, plus read-only inspection of:
   - `crates/vibe-cli/src/commands/wt/hydrate.rs`
   - `crates/vibe-cli/src/commands/workspace_tui/worktrees/{inventory.rs,probe.rs,embedded.rs}`
   - `crates/vibe-cli/src/commands/workspace_tui/file_manager/{mod.rs,state.rs}`
   - `crates/vibe-cli/src/commands/workspace_tui/runtime_project.rs`
   - `crates/vibe-wt/src/{ops_switch.rs,ops_merge.rs,ops_remove.rs,family/mod.rs,family/model.rs,family/merge_target.rs}` (public signatures & error/report types only)

## Permitted Write Area (Edit ONLY These Files)
- `crates/vibe-cli/src/commands/wt/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/actions.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/dialogs.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/executor.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/recovery.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/tests_actions.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/input.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/render.rs`
- `crates/vibe-cli/src/commands/workspace_tui/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/jobs.rs`
- `crates/vibe-cli/src/commands/workspace_tui/task_runner.rs`
- `crates/vibe-cli/src/commands/workspace_tui/shell.rs`
- `crates/vibe-cli/src/commands/workspace_tui/navigation.rs`
- `crates/vibe-cli/src/commands/workspace_tui/files_bridge.rs`

## Detailed Deliverables
1. **Narrow Host Child-Hydration Helper (`crates/vibe-cli/src/commands/wt/mod.rs`):**
   - Expose a narrow `pub(crate) fn hydrate_and_finalize_child(repo: &vibe_wt::RepoContext, env: &vibe_wt::WtEnv, report: &vibe_wt::ops_switch::SwitchReport) -> anyhow::Result<()>` (or matching exact parameters from `wt/mod.rs:104–110`) reusing the exact protected hydration → `finalize_pending_child` / `mark_pending_child_partial` flow without widening `wt/hydrate.rs` visibility.
2. **Immutable Target Binding & Unified Command Dispatcher (`worktrees/{actions,dialogs,executor}.rs`):**
   - Define immutable `WorktreeTargetRef { common_dir: PathBuf, canonical_path: PathBuf, family_id: Option<String>, expected_branch: Option<String>, expected_parent: Option<String>, expected_target_oid: Option<String>, is_detached: bool }` built strictly from the currently highlighted live node in `WorktreeModel` (NEVER `app.root` and NEVER re-resolved by visual row index!).
   - All three views (`List`, `Bricks`, `Treemap`) invoke the EXACT SAME `WorktreeCommand::{Create, Merge, Remove}` dispatcher on `n`, `m`, `d` (normalized EN/RU).
   - **Modals (`dialogs.rs`, capturing all input before shell shortcuts!):**
     - `n` (Create / Child): branch input (validated via `vibe_wt::is_valid_literal_branch_name`), toggle Independent vs Child (`child: bool`, default Child when highlighted node is live), toggle Dirty Transfer vs `--no-stash` (`no_stash: bool`, default `false` = dirty transfer).
     - `m` (Merge): preflight resolves verified family parent-default target (or repo default for root/primary) and `expected_target_oid`, displays exact `source -> target` and conservative `keep = true` default (with explicit remove-source toggle; never silently merging detached source or wrong worktree!).
     - `d` (Remove): preflight inspects live topology (leaf vs non-leaf vs unknown). For leaf: shows `DangerModal` with conservative `RemoveOptions { force: false, force_delete: false, yes: false, reparent: false, recursive: false, .. }`. For non-leaf: requires explicit mutually-exclusive choice (`Cancel` / `Reparent children (--reparent)` / `Recursive subtree (--recursive)`) BEFORE `DangerModal`! Unknown topology MUST NOT be treated as leaf permission. NEVER pass `force = true`, `force_delete = true`, or `yes = true` from modal Yes!
3. **Off-Thread Execution (`executor.rs`, `jobs.rs`, `task_runner.rs`, `mod.rs`):**
   - Add `PendingAction::Worktree(Box<WorktreeJobRequest>)` (or lightweight variant) executed on `TaskRunner` with explicit `WtEnv` + `is_tty: false` (no raw Git fallback, no auto-retry on error!).
   - Before executing, revalidate that the target worktree is still registered at `(common_dir, canonical_path)` with matching branch/parent (fail closed on stale or ABA-replaced target!).
   - For `n` child creation: run `run_switch` with `defer_family_publish: true` + `commands::wt::hydrate_and_finalize_child`; if hydration/finalization fails after creation, report partial state clearly, refresh inventory, and NEVER auto-retry!
   - On completion (success OR error!), always trigger a fresh worktree inventory refresh and display a structured summary/diagnostic toast.
4. **Bidirectional Active-Root, Process-CWD, Hidden-Files & Busy Interlock (`recovery.rs`, `navigation.rs`, `files_bridge.rs`, `shell.rs`):**
   - Compute the full affected victim scope (single path for leaf/merge-removal, or entire subtree for `--recursive`!).
   - **Refuse before launching destructive remove/merge-cleanup** when:
     - either `app.files` or `app.worktrees.embedded_files` reports `is_busy() == true` (`H1`);
     - `[7] Prefs` has unsaved edits;
     - the actual process `std::env::current_dir()` lies inside ANY victim path (including a descendant in `--recursive`!) because `runtime_project` does not `chdir` (`C3`) — surface a clear refusal telling the user to relaunch outside the victim;
     - victim contains `app.root` and no verified surviving worktree exists.
   - **Reverse interlock (`H1`):** in `files_bridge.rs`, refuse starting a new `FileManagerAction::RequestFsOp` while a conflicting `PendingAction::Worktree` job is running!
   - When process cwd is safe and victim contains `app.root`, embedded pane, or a hidden `[3] Files` pane, pick a verified surviving worktree (parent or primary outside victim scope), switch/rebind affected panes and `app.root` cleanly after verifying removal outcome, and invalidate probe tickets!
5. Put `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");` on all new files.

## Hard Constraints
- Every `crates/vibe-cli/src/commands/workspace_tui/worktrees/*.rs` file MUST be strictly **`< 450` physical lines**!
- Every other modified `src/**` file MUST be strictly **`< 600` physical lines**.
- Do NOT touch `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/tree/tui/goldens/**`.
- Do NOT introduce new raw `std::fs` / `std::env` bypasses (use `vibe-wt` / existing sanctioned helpers!) or production `.unwrap()`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `wtw/WTW-03`)
1. `rustfmt --edition 2024 --check` on every changed/created `.rs` file.
2. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe wtw3_` (must run real disposable-Git-repo `wtw3_` witnesses proving:
   - **C1:** Active Tree A, highlighted worktree B targeted identically across List/Bricks/Treemap; stale/reordered/ABA-replaced target fails closed without mutating A or C;
   - **C2:** Identical conservative `RemoveOptions` (`force=false, force_delete=false, yes=false`) across all 3 views; non-leaf refused by default; explicit `--reparent` and `--recursive` work; dirty/locked/primary/default-branch refused with zero mutated refs/files;
   - **C3 + H1:** Active-root, embedded-pane, hidden-Files rebind to verified survivor on removal; refusal when process cwd is inside victim or inside a recursive descendant; bidirectional busy interlock refusing remove during active Files FS op AND refusing Files FS op during active lifecycle job;
   - **H4:** Dirty child creation preserving parent bytes/index intact + failure-after-create partial report without retry + parent-default merge advancing parent OID cleanly).
3. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe workspace_tui`
4. `TMPDIR=/tmp cargo test -p vibe-cli --test cli_wt_family --test cli_wt_files`
5. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --all-targets`
6. `git diff --exit-code ba17eab3f -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/tree/tui/goldens`
7. `cargo xtask fs-guard check` (verify output contains `0 stale` and zero violations).
8. `cargo xtask conform check` (verify `0 new`).
9. `wc -l` on every modified/created file (report exact final line counts in your completion message!).

Commit cleanly on `wtw/WTW-03` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
