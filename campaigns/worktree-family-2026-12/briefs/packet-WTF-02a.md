##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area (plus read-only inspection of `crates/vibe-reflink/src/lib.rs`, `crates/vibe-reflink/src/ops.rs`, `crates/vibe-wt/src/git/` for plumbing helpers).

# Mode 3 Bounded Executor Packet — `WTF-02a` (Parent → Child Creation, Read-Only 3-State Dirty Transfer & Protected Host Hydration)

- **Campaign:** `worktree-family-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-02a.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
- **Branch:** `wtf/WTF-02a` (branched from Wave 1 `ccd3fbc77`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-wt/src/lib.rs`
  - `crates/vibe-wt/src/family/**`
  - `crates/vibe-wt/src/ops_switch.rs`
  - `crates/vibe-wt/src/ops_switch/**`
  - `crates/vibe-wt/src/hydrate.rs`
  - `crates/vibe-wt/src/hydrate/**`
  - `crates/vibe-wt/src/cli/mod.rs`
  - `crates/vibe-wt/src/cli/dispatch.rs`
  - `crates/vibe-wt/tests/wtf_dirty_transfer.rs` (NEW integration suite)
  - `crates/vibe-cli/src/commands/wt/mod.rs`
  - `crates/vibe-cli/src/commands/wt/hydrate.rs`
- **Zero edits outside your Write Area!** Do NOT edit `Cargo.toml`, `ops_merge.rs`, `ops_remove.rs`, `crates/vibe-cli/src/commands/wt/agent.rs`, or `crates/vibe-cli/src/commands/agent/**`.

## Wave 1 APIs Already Landed in `vibe_wt::family` (`ccd3fbc77`)
- `FamilyStore::new(git_common_dir: &Path) -> FamilyStore`
- `reconcile(&FamilyStore) -> WtResult<FamilyDocument>`
- `reserve_create(&FamilyStore, parent: &str, branch: &str, path: &Path, oid: &str) -> WtResult<PendingOp>`
- `mark_phase(&FamilyStore, op_id: &str, phase: PendingPhase) -> WtResult<()>`
- `commit_create(&FamilyStore, op_id: &str, mode: TransferMode) -> WtResult<FamilyNode>`
- `mark_partial(&FamilyStore, op_id: &str) -> WtResult<()>`
- `cancel_pending(&FamilyStore, op_id: &str) -> WtResult<()>`
- `FamilyDocument`, `FamilyNode`, `TransferMode::{Root, Discovered, DirtyCopy, CommitsOnly}`, `PendingOp`, `PendingPhase::{Reserved, Added, Transferring, Removing, Partial}`

## Standing Rules & Critical Gate F Constraints
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `wtf/WTF-02a` (e.g. `feat(vibe-wt): add child worktree creation, 3-state dirty transfer, and protected hydration`). **NEVER run `git push`.**
3. **Strict `< 600`-line budget (Gate F #3):**
   - `crates/vibe-wt/src/hydrate.rs` is already near 576 lines — put ALL manifest-aware traversal in NEW `crates/vibe-wt/src/hydrate/protected.rs` so `hydrate.rs` stays strictly `< 595` lines!
   - `crates/vibe-wt/src/ops_switch.rs` is 538 lines — put child creation orchestration in NEW `crates/vibe-wt/src/ops_switch/child.rs` (extracting helpers from `ops_switch.rs` if needed) so EVERY modified and new `.rs` file stays strictly `< 600` lines!
   - Every new module in `crates/vibe-wt/src/**` MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY")` and compiling doc examples on public items.
   - Zero `unsafe`, zero new Cargo dependencies, zero direct `std::env::var` reads outside `env.rs`.
   - Zero triple backticks or `use clap::Parser` in clap doc comments (`SwitchArgs` `--child` / `--no-stash`) so `mcp_inventory_worktree_help_has_no_rustdoc_even_on_hidden_leaves` stays green!
4. **Host Compatibility & Protected Hydration Handoff (Gate F #2):**
   - Keep `SwitchOptions` backward-compatible via `Default` (`child: false, no_stash: false, defer_family_publish: false`) and `SwitchReport` updated in BOTH `ops_switch.rs` doctest AND return literal (`#[serde(default)]` fields `family_id`, `parent_family_id`, `parent_branch`, `parent_oid`, `transfer_mode`, `pending_op_id`, `protected_paths`).
   - Validate `--child` inputs (reject `--base` + `--child`, `--no-stash` without `--child`, existing/non-literal branch, detached/unborn/bare parent) BEFORE `ops_switch.rs:250` registers the repo!
   - Route unnamed `--child` petname allocation BEFORE `cli/dispatch.rs:195-198` invokes the picker!
   - Expose `finalize_pending_child(repo: &RepoContext, op_id: &str, mode: TransferMode) -> WtResult<FamilyNode>` and `mark_pending_child_partial(repo: &RepoContext, op_id: &str) -> WtResult<()>` (or equivalent clean API) so hosted `vibe wt switch --child` (via `crates/vibe-cli/src/commands/wt/{mod.rs,hydrate.rs}`) hydrates respecting `protected_paths` FIRST, then publishes `live` (or marks `Partial` on host failure without publishing a live edge!). Keep non-child callers in `crates/vibe-cli/src/commands/wt/agent.rs` compiling unchanged!

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-02a.md`

## Verification Gates (ALL MUST EXIT 0 BEFORE COMMIT)
1. `cargo fmt -p vibe-wt -- --check` and `rustfmt --edition 2024 --check crates/vibe-cli/src/commands/wt/mod.rs crates/vibe-cli/src/commands/wt/hydrate.rs`
2. `bash tools/cargo-test-ran.sh -p vibe-wt --lib wtf_`
3. `bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib wtf_`
4. `bash tools/cargo-test-ran.sh -p vibe-wt --test wtf_dirty_transfer wtf_`
5. `cargo test -p vibe-wt`
6. `cargo test -p vibe-wt --no-default-features`
7. `cargo check -p vibe-cli --bin vibe`
8. `cargo test -p vibe-cli --bin vibe mcp_inventory_worktree_help_has_no_rustdoc_even_on_hidden_leaves`
9. `cargo clippy --no-deps -p vibe-wt --tests -- -D warnings`
10. `cargo clippy --no-deps -p vibe-wt --no-default-features --tests -- -D warnings`
11. `cargo xtask fs-guard check`
12. `cargo xtask conform check`

If any ambiguity or blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all 12 gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file, key public API signatures exposed for `WTF-02b`/`WTF-03`, and gate counts.

Placement: this machine (local), the user named it.
