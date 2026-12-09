##subagent-quiet-clause

# Mode 1 Read-Only Scout 2 — `vibe-wt` Lifecycle APIs (`switch`, `petname`, `hydrate`, `merge`, `remove`, `picker`) & Standalone `vwt agent`

You are an independent read-only Mode 1 Audit scout for campaign `unified-wt-agent-2026-12`.
**Baseline SHA:** `23e1176df003f5ab66e1ed2837c8894677b892d4` (already checked out in your worktree).

## Strict Rules
- **DO NOT edit any product code, Cargo files, tests, or specs.**
- **DO NOT run git commit, git push, or modify any tracked files.**
- **Write ONLY ONE file:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/audit/raw/scout-2-wt-lifecycle-and-vwt.md`.
- Tag EVERY claim as `observed` (with exact `file:line`), `assumed`, or `unknown`.
- Do NOT spawn subagents.

## Your Audit Boundary

1. **Inspect `vibe-wt`'s existing library APIs for every step of the `+wt` / `+wtui` / `+merge` / `+remove` lifecycle:**
   - Read `/data/git/vibevm/crates/vibe-wt/src/lib.rs`, `cli/mod.rs`, `cli/dispatch/**`, `ops_switch/**`, `ops_merge/**`, `ops_remove/**`, `picker/**`, `template/words/**`, `crates/vibe-cli/src/commands/wt/**` (`mod.rs`, `hydrate.rs`).
   - Answer precisely with exact public/internal function signatures and `file:line`:
     - **Auto petname generation (`+wt`):** How does `vibe-wt` generate petnames today? (`crates/vibe-wt/src/template/words/` — is there already a public helper, how does it avoid colliding with existing git branches/worktrees?)
     - **Create / open worktree (`+wt` and `+wt <name>`):** What exact `vibe-wt` API creates a new worktree+branch (`switch --create`), opens an existing one, runs hydration (`hydrate.rs` — both `target/` copy/reflink and `vibedeps` install/CAS!), and returns the resolved `worktree_path`, `branch_name`, and `created_by_this_run: bool`?
     - **TUI Picker (`+wtui` and `Ctrl-E`):** How does `vibe-wt`'s interactive picker (`picker/mod.rs`, `cli/dispatch/selection.rs`, `vibe-cli/src/commands/wt/mod.rs`) work today? Does the picker already have a "create new worktree" action or only select existing ones? What happens when the user presses `Ctrl-E` inside `vibe wt` / `vwt`?
     - **Post-exit Merge (`+merge` and `+merge/force`):** What exact `vibe-wt` API runs `merge`? What flags/options does `MergeOptions` take today (squash, rebase, remove-after-merge, dirty/uncommitted/conflict handling, `force` behavior)? What exact conditions cause `merge` to refuse safely without deleting, and what does `force_merge = true` cleanly unlock vs what MUST STILL refuse (e.g., real merge conflicts)?
     - **Post-exit Remove (`+remove` and `+remove/force`):** What exact `vibe-wt` API runs `remove`? What flags/options does `RemoveOptions` take today (dirty tree, untracked files, unmerged branch, main worktree protection, active lock protection, `force` / `--force` / `-D` behavior)? What exact conditions cause `remove` to refuse safely without deleting, and what does `force_remove = true` unlock vs what MUST STILL refuse (e.g., removing the primary/main worktree!)?

2. **Standalone `vwt agent` delegation (`crates/vibe-wt/src/bin/vwt.rs` & VVM distribution):**
   - Read `crates/vibe-wt/src/bin/vwt.rs`, `crates/vibe-wt/src/cli/mod.rs`, `crates/vibe-wt/src/cli/dispatch/mod.rs`, and how VVM bundles `vibe` + `vwt` together (`crates/vibe-bootstrap/` or `crates/vibe-cli/src/commands/vvm/`).
   - Trace how standalone `vwt agent <args...>` can locate and delegate to its sibling `vibe` executable (`vibe wt agent <args...>`):
     - Sibling next to `std::env::current_exe()` (`vibe` / `vibe.exe`), fallback to `PATH` (`vibe`), clear actionable error if `vibe` is missing.
     - How does `vwt` handle `Ctrl-E` in the TUI picker when invoked as standalone `vwt` vs `vibe wt`? Can standalone `vwt`'s `Ctrl-E` ALSO delegate to sibling `vibe wt agent`?!
     - Note `vibe-wt` Cargo dependencies: `vibe-wt` MUST stay lean (remember `vibe-wt` lean/default feature tests!) and NOT pull `vibe-cli` as a Cargo dependency — delegation via spawning sibling `vibe` keeps `vibe-wt` 100% lean!

3. **Hydration + `vibe-wt` hooks interaction:**
   - When `+wt` creates a new worktree, check whether `vibe-cli/src/commands/wt/hydrate.rs` automatically runs `vibe` hydration (`vibedeps` + `copy-ignored` / `target/`) and whether `vibe prompt build` runs cleanly inside the new worktree before launching the agent!

## Deliverable Format
Write `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/audit/raw/scout-2-wt-lifecycle-and-vwt.md` with:
1. Exact `vibe-wt` API map (`petname`, `switch/create`, `hydrate`, `picker`, `merge`, `remove`) with `file:line`, options structs, and safe-refusal semantics.
2. Exact semantics proposal for `force_merge` vs `force_remove` grounded in actual `vibe-wt` options.
3. Standalone `vwt agent` + `vwt` picker `Ctrl-E` sibling-`vibe` delegation analysis (Unix + Windows + VVM shims + recursion guard).
4. Findings ranked `HIGH` / `MED` / `LOW` with epistemic tags.

When done, report concise summary via `worker_done`.
Placement: this machine (local), the user named it.
