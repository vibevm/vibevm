##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area (plus read-only inspection of `crates/vibe-wt/src/family/**`, `crates/vibe-wt/src/ops_switch.rs`, `crates/vibe-wt/src/ops_merge.rs`, `crates/vibe-wt/src/ops_remove.rs` for exact parameter/report types).

# Mode 3 Bounded Executor Packet — `WTF-03` (`crates/vibe-cli` `+child` / `+wt --child` / `--no-stash` & Family Lease Integration)

- **Campaign:** `worktree-family-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-03.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
- **Branch:** `wtf/WTF-03` (branched from Wave 3 `ca496399d`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-cli/src/cli/wt.rs`
  - `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`
  - `crates/vibe-cli/src/commands/agent/launch/**`
  - `crates/vibe-cli/src/commands/wt/**`
  - `crates/vibe-cli/tests/cli_wt_family.rs` (NEW integration suite)
  - `crates/vibe-cli/tests/cli_wt_agent_lifecycle.rs`
  - `crates/vibe-cli/tests/cli_wt_parity.rs`
- **Zero edits outside your Write Area!** Do NOT edit `crates/vibe-wt/**`, `crates/vibe-cli/src/main.rs`, or `crates/vibe-cli/src/commands/init/mod.rs`.

## Wave 1–3 APIs Already Landed on `main` (`ca496399d`)
- `vibe_wt::family`: `FamilyStore::new(&Path)`, `store.read()`, `reconcile(&FamilyStore)`, `FamilyDocument`, `FamilyNode`, `TransferMode`, `PendingOp`, `PendingPhase`.
- `vibe_wt::ops_switch`: `SwitchOptions { child, no_stash, defer_family_publish, require_new_branch, .. }`, `SwitchReport { family_id, parent_family_id, parent_branch, parent_oid, transfer_mode, pending_op_id, protected_paths, .. }`, `finalize_pending_child(repo: &RepoContext, op_id: &str, mode: TransferMode) -> WtResult<FamilyNode>`, `mark_pending_child_partial(repo: &RepoContext, op_id: &str) -> WtResult<()>`.
- `vibe_wt::ops_merge`: `MergeOptions { expected_target_oid: Option<String>, .. }`, `run_merge(&Path, &WtEnv, &MergeOptions) -> WtResult<MergeReport>`.
- `vibe_wt::ops_remove`: `RemoveOptions { reparent: bool, recursive: bool, .. }`, `run_remove_guarded(...)`.
- `crates/vibe-cli/src/commands/wt/hydrate.rs`: protected hydration helper already wired for `WTF-02a`!

## Standing Rules & Critical Gate F Constraints
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `wtf/WTF-03` (e.g. `feat(vibe-cli): add +child agent modifiers and family lease guards`). **NEVER run `git push`.**
3. **Strict `< 600`-line budget:**
   - Every modified or newly created production file in `crates/vibe-cli/src/**` AND the new test file `crates/vibe-cli/tests/cli_wt_family.rs` MUST stay **strictly `< 600` lines**!
   - Every new module under `crates/vibe-cli/src/**` MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY")`.
   - Zero `std::process::exit` calls; return `Result<i32>` cleanly.
4. **Critical Contract Invariants (F5):**
   - Register `+child`, `+child <literal>`, `+child=<literal>`, `--child`, `--no-stash`, `+no-stash` in **BOTH** `request.rs` header allowlist AND `worktree_mods.rs`!
   - `--child` is a pure boolean flag, NOT a name consumer (`+wt --child fix` → auto child + native arg `"fix"`; `+child fix` → named child `"fix"`; `+child -- fix` → auto child + native arg `"fix"`).
   - Pure `--dry-run --json` MUST NOT mutate the repo, create `family.json`, create `family.lock`, or write audit logs! Emit `worktree_target: "create-child-auto" | "create-child-named"`, `target_dir: null`, `source_kind: "pending"`, `parent_worktree: { id, path, branch, oid } | null`, and `transfer_dirty: true | false | null` (`null` for non-child).
   - For created children: pass `defer_family_publish: true`, run host hydration with `report.protected_paths`, then call `finalize_pending_child` (or `mark_pending_child_partial` on host failure without launching the agent!).
   - Pin on `WorktreeLease`: `child_family_id`, `parent_family_id`, **`parent_parent_id`** (the parent's own parent edge!), `launch_base_branch`, and `launch_base_oid`. Before `+ask` / `+merge` / `+merge/force`, revalidate live child identity, live parent ID, branch, child→parent edge, AND `parent_parent_id`! If parent was deleted, detached, or reparented during the run, fail closed → retain child cleanly even under `+ask` and `+merge/force` (NEVER silently retarget to `main`!). Pass `expected_target_oid: Some(launch_base_oid)` into `MergeOptions` for plain `+merge`!
   - Post-exit cleanup MUST NEVER recursively remove grandchildren (if child gained living children during the session, retain with clear diagnostic!).
   - Plain `+remove` preserves inherited dirty state (idle exit-0 child with inherited dirt MUST be retained; clean `--no-stash` child removed cleanly!).
5. **Known pre-existing Clippy exception in `vibe-cli`:**
   - `crates/vibe-cli/src/commands/init/mod.rs:569` has a pre-existing diagnostic in untouched code. Do NOT touch `commands/init/mod.rs`; verify **ZERO diagnostics in any modified/new file**.

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-03.md`

## Verification Gates (ALL MUST PASS BEFORE COMMIT)
1. `rustfmt --edition 2024 --check` on ALL modified and newly created `.rs` files.
2. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe wtf_`
4. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_family wtf_`
5. `cargo test -p vibe-cli --test cli_wt_family --test cli_wt_agent_lifecycle --test cli_wt_agent --test cli_wt_parity`
6. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe`
7. `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (zero diagnostics in any modified/new file; note untouched `commands/init/mod.rs:569` if present).
8. `cargo xtask fs-guard check` (0 stale, 0 violations)
9. `cargo xtask conform check` (0 new findings)

If any ambiguity or blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all 9 gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file, and gate results.

Placement: this machine (local), the user named it.
