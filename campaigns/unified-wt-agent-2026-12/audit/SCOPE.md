# Mode 1 Audit Scope — `unified-wt-agent-2026-12`

- **Baseline SHA:** `23e1176df003f5ab66e1ed2837c8894677b892d4` (`main`)
- **Question:** How do `vibe agent`, `vibe wt exec`, `vibe-wt` (`switch`, `merge`, `remove`, `picker`, `petname`), and standalone `vwt` work at baseline, and what exact boundaries, parsing rules, process-lifecycle changes (`execvp` vs `spawn+wait`), and safety invariants are required to unify them under `vibe agent` + `+wt`/`+wtui`/`+ask`/`+keep`/`+merge`/`+merge/force`/`+remove`/`+remove/force` + `vibe wt agent` + `vwt agent` while deleting `vibe wt exec`?

## Areas in Scope

1. **Agent launch engine (`vibe-cli`):**
   - `crates/vibe-cli/src/cli/agent.rs`, `crates/vibe-cli/src/commands/agent.rs`, `crates/vibe-cli/src/commands/agent/**` (`launch.rs`, `launch/prefix_flags.rs`, `launch/worker_prefix.rs`, `launch/route.rs`, `launch/agent_types.rs`, `launchers.rs`, `native/**`, `program.rs`)
   - `crates/vibe-cli/src/commands/wt_exec.rs`, `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/wt/**`
   - `crates/vibe-cli/src/commands/prompt/flags.rs`
   - `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`
2. **Worktree engine & standalone `vwt` (`vibe-wt`):**
   - `crates/vibe-wt/src/cli/mod.rs`, `crates/vibe-wt/src/cli/dispatch/**` (`selection.rs`, `switch.rs`, `merge.rs`, `remove.rs`)
   - `crates/vibe-wt/src/ops_switch/**`, `crates/vibe-wt/src/ops_merge/**`, `crates/vibe-wt/src/ops_remove/**`
   - `crates/vibe-wt/src/picker/**`, `crates/vibe-wt/src/template/words/**` (petname generation!)
   - `crates/vibe-wt/src/bin/vwt.rs` (and sibling `vibe` resolution in VVM shims/bundles!)
3. **End-to-end safety, UX, parsing & process lifecycle (Cold Skeptic):**
   - `+wt <name>` vs positional agent prompt ambiguity, `--` delimiter rules, `+merge/force` & `+remove/force` edge cases
   - Unix `execvp` vs `spawn+wait` signal/TTY/CTRL-C/exit-code handling when post-exit lifecycle (`+ask`/`+merge`/`+remove`) is active
   - Dirty tree, non-zero agent exit, detached HEAD, non-git repo, stealth override, existing worktree vs newly created worktree (NEVER delete a pre-existing worktree or main worktree accidentally via `+remove`!)
   - Sibling `vibe` resolution from standalone `vwt agent` (Windows `.exe`/`.cmd`, VVM shims, `PATH` fallback, recursion guard!)

## Parallel Scout Assignments

| Role | Worktree | Brief | Raw Output |
|---|---|---|---|
| Scout 1 — `vibe agent` vs `wt_exec` Unification & `+` Grammar | `vibevm-builder-6` (`uwt/scout-1`) | `briefs/scout-1-agent-launch-engine.md` | `audit/raw/scout-1-agent-launch-engine.md` |
| Scout 2 — `vibe-wt` Create/Hydrate/Merge/Remove/Picker & `vwt agent` | `vibevm-builder-7` (`uwt/scout-2`) | `briefs/scout-2-wt-lifecycle-and-vwt.md` | `audit/raw/scout-2-wt-lifecycle-and-vwt.md` |
| Cold Skeptic — Data Loss, Signal/TTY, Ambiguity & `exec` Removal | `vibevm-builder-8` (`uwt/scout-3`) | `briefs/cold-skeptic.md` | `audit/raw/cold-skeptic.md` |
