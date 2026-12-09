##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area (plus read-only inspection of `crates/vibe-wt/src/git/integration.rs`, `crates/vibe-wt/src/lock_guard/` for existing helpers).

# Mode 3 Bounded Executor Packet — `WTF-02b` (Family-Aware `merge` & `remove` Guards + Agent-First `vwt family` CLI)

- **Campaign:** `worktree-family-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-02b.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
- **Branch:** `wtf/WTF-02b` (branched from Wave 2 `a6ca9f94e`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-wt/src/lib.rs`
  - `crates/vibe-wt/src/family/**`
  - `crates/vibe-wt/src/cli/mod.rs`
  - `crates/vibe-wt/src/cli/dispatch.rs`
  - `crates/vibe-wt/src/cli/dispatch/selection.rs`
  - `crates/vibe-wt/src/cli/family.rs` (NEW)
  - `crates/vibe-wt/src/ops_merge.rs`
  - `crates/vibe-wt/src/ops_remove.rs`
  - `crates/vibe-wt/src/ops_remove/**`
  - `crates/vibe-wt/src/recover/**`
  - `crates/vibe-wt/tests/wtf_family_cli.rs` (NEW integration suite)
  - `crates/vibe-cli/src/commands/agent/launch/worktree_exit.rs` (ONLY updating the `RemoveOptions` struct literal with `reparent: false, recursive: false` so `vibe-cli` compiles green!)
- **Zero edits outside your Write Area!** Do NOT edit `Cargo.toml`, `ops_switch.rs`, `hydrate.rs`, or any other file in `crates/vibe-cli/**`.

## Wave 1 & Wave 2 APIs Already Landed in `vibe_wt::family` (`a6ca9f94e`)
- `FamilyStore::new(&Path)`, `reconcile(&FamilyStore) -> WtResult<FamilyDocument>`
- `reserve_create`, `reserve_remove(&FamilyStore, node: &str, reparent: bool) -> WtResult<PendingOp>`, `commit_create`, `commit_remove(&FamilyStore, op_id: &str)`, `mark_phase`, `mark_partial`, `cancel_pending`, `reparent_node(&FamilyStore, node: &str, onto: &str)`
- `FamilyDocument`, `FamilyNode`, `FamilySelector`, `PendingKind`, `PendingOp`, `PendingPhase`, `TransferMode`

## Standing Rules & Critical Gate F Constraints
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `wtf/WTF-02b` (e.g. `feat(vibe-wt): add family CLI, parent-default merge, and non-leaf removal guards`). **NEVER run `git push`.**
3. **Strict `< 600`-line budget (Gate F #3):**
   - `ops_merge.rs` is 556 lines (keep `< 595`!), `ops_remove.rs` is 531, `cli/mod.rs` is 530, `cli/dispatch.rs` is 508!
   - Put ALL new logic in focused modules (`crates/vibe-wt/src/cli/family.rs`, `crates/vibe-wt/src/family/{render.rs,merge_target.rs,remove_plan.rs,remove_exec.rs}`) so EVERY modified and new `.rs` file stays strictly `< 600` lines!
   - Every new module in `crates/vibe-wt/src/**` MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY")` and compiling doc examples on public items.
   - Zero `unsafe`, zero new Cargo dependencies, zero direct `std::env::var` reads outside `env.rs`.
   - Zero triple backticks or `use clap::Parser` in clap doc comments (`WtCommand::Family`, `FamilyArgs`, `MergeArgs`, `RemoveArgs`) so `mcp_inventory_worktree_help_has_no_rustdoc_even_on_hidden_leaves` stays green!
4. **Exact Behavioral & Contract Guarantees:**
   - **`MergeOptions.expected_target_oid: Option<String>`:** MUST be enforced against the observed target OID right before merge mutation (rejecting stale/drifted target OID cleanly!).
   - **Non-leaf post-merge retention message:** exact substring `"merged; source worktree retained (has living children)"`.
   - **Recursive remove (`--recursive`):** reject combined with `force`, `force_delete`, `kill_holders`, or `reap`; pin ONE surviving integration target outside the deletion set and use THAT SAME target in BOTH preflight AND execution (do NOT fall back to repo default inside `remove_impl`!); preflight ALL nodes (locks with complete coverage, dirt incl. untracked, integration) BEFORE any deletion; recheck revision/identity before each bottom-up node removal and report removed/retained/unattempted truthfully on mid-execution drift!
   - **`vwt family` output ABI:** numeric ID sort (`wt0`, `wt1`, `wt2`, …, `wt10`), auto-plain on non-TTY, lossless percent-encoded `path=`, exact 8 keys in `pairs`, TAB-separated `tsv`, JSON Lines for `--format json` and global `--json` (rejecting `--json --format pairs|tsv` as usage error!), scalar queries returning 0 bytes / exit 0 on empty relations, and `recover/mod.rs` classifying `Family::Reparent` as mutation while read-only queries remain read-only!

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-02b.md`

## Verification Gates (ALL MUST EXIT 0 BEFORE COMMIT)
1. `cargo fmt -p vibe-wt -- --check` and `rustfmt --edition 2024 --check crates/vibe-cli/src/commands/agent/launch/worktree_exit.rs`
2. `bash tools/cargo-test-ran.sh -p vibe-wt --lib wtf_`
3. `bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib wtf_`
4. `bash tools/cargo-test-ran.sh -p vibe-wt --test wtf_family_cli wtf_`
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
When all 12 gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file, key public API signatures exposed for `WTF-03`, and gate counts.

Placement: this machine (local), the user named it.
