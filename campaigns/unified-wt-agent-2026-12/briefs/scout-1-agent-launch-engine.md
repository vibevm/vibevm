##subagent-quiet-clause

# Mode 1 Read-Only Scout 1 — `vibe agent` vs `wt_exec` Unification & `+` Modifier Grammar

You are an independent read-only Mode 1 Audit scout for campaign `unified-wt-agent-2026-12`.
**Baseline SHA:** `23e1176df003f5ab66e1ed2837c8894677b892d4` (already checked out in your worktree).

## Strict Rules
- **DO NOT edit any product code, Cargo files, tests, or specs.**
- **DO NOT run git commit, git push, or modify any tracked files.**
- **Write ONLY ONE file:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/audit/raw/scout-1-agent-launch-engine.md`.
- Tag EVERY claim as `observed` (with exact `file:line`), `assumed`, or `unknown`.
- Do NOT spawn subagents.

## Your Audit Boundary

1. **Gap analysis between `vibe agent` and `vibe wt exec`:**
   - Read `/data/git/vibevm/crates/vibe-cli/src/commands/agent/launch.rs`, `launch/prefix_flags.rs`, `launch/worker_prefix.rs`, `launch/route.rs`, `launch/agent_types.rs`, `launchers.rs`, `native.rs`, `program.rs`.
   - Read `/data/git/vibevm/crates/vibe-cli/src/commands/wt_exec.rs`, `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`, `crates/vibe-cli/src/commands/wt/hydrate.rs`, `crates/vibe-cli/src/commands/prompt/flags.rs`.
   - Read `/data/git/vibevm/crates/vibe-cli/src/cli/agent.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`.
   - Produce a **complete line-by-line capability matrix** comparing `vibe agent` vs `vibe wt exec`:
     - How does `vibe agent` select the workspace/cwd today? (Note: `launch.rs` uses `Path::new(".")` and `prompt::select(&effective_cwd, None)` — what needs to change so `launch.rs` can target ANY `target_dir: &Path` with `GIT_*` env scrubbed and `Command::current_dir(target_dir)`?)
     - How does `wt_exec.rs` handle stealth overrides (`resolve_stealth_override_for_path`) vs `launch.rs`? How should the unified engine handle a repo with NO `vibe.toml` when an enabled stealth override exists (vs no stealth override → soft launch)?
     - How should external `vibedeps` store access (`external_store_access_roots`, `--add-dir` / `--include-directories` / `VIBE_VIBEDEPS_STORE_ROOT`, `--no-store-access`, `agent_path()` Windows verbatim stripping) be unified into `vibe agent` for ALL launches (both plain `vibe agent` AND worktree launches)?
     - How should `--dry-run` / `--dry-run --json` work in the unified engine (without running `agy --version`, `codex --version`, or mutating carriers/files)?
     - Note exact file line counts (`launch.rs` is 593 lines — conform 600-line budget!) and propose exact module split!

2. **Complete `+` modifier & symmetric CLI grammar design:**
   - Analyze parsing of:
     - Target modifiers: `+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`
     - Exit strategy modifiers: `+ask` (default), `+keep`, `+merge`, `+merge/force`, `+remove`, `+remove/force`
     - Distinct internal fields: `strategy: WorktreeExitStrategy`, `force_merge: bool`, `force_remove: bool`
     - Symmetric long flags on `vibe wt agent` / `vwt agent`: `--worktree <branch|path>`, `--on-exit <ask|keep|merge|remove>`, `--force-merge`, `--force-remove`, `--dry-run`, `--no-store-access`, `--use-prefix`, `--no-prefix`, `--agy-carrier <hook|agent>`
   - Trace EVERY edge case of token scanning before `--`:
     - `vibe agent claude +wt`
     - `vibe agent claude +wt feat-x +merge`
     - `vibe agent claude +wt=feat-x +remove/force -- --prompt "hello"`
     - `vibe agent claude +wt -p "hello"` (`-p` starts with `-`, so `+wt` is auto-name!)
     - `vibe agent claude +wt +merge/force` (`+merge/force` starts with `+`, so `+wt` is auto-name!)
     - `vibe agent +wt claude` (what if user puts `+wt` BEFORE `<launcher>`? Should that be allowed or refused clearly?)
     - `vibe agent claude +wtui +ask`
     - `vibe agent claude +remove` (WITHOUT `+wt`/`+wtui` — must refuse clearly!)
     - `vibe agent claude +merge +remove` (conflicting strategies — must refuse!)
     - `vibe agent claude +wt +wtui` (conflicting targets — must refuse!)
     - `vibe agent claude +unknown` (typo like `+mrege` — refuse or pass through? Analyze carefully!)

3. **Full inventory of `wt exec` retirement (`WtCommand::Exec` removal):**
   - Grep across `crates/`, `docs/`, `vibevm/vibespecs/`, `schemas/` for every reference to `wt exec`, `worktree exec`, `wt_exec`, `ExecAgent`, `ExecArgs`, `picker_exec`, `cli_wt_exec` so Mode 2 doesn't miss a single file, doc, test, or MCP inventory check!

## Deliverable Format
Write `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/audit/raw/scout-1-agent-launch-engine.md` with:
1. Exact line-numbered unification matrix (`vibe agent` vs `wt_exec`).
2. Proposed modular architecture & conform 600-line split for unified `vibe agent` + `vibe wt agent`.
3. Complete `+` modifier grammar specification & edge-case table.
4. Exhaustive `wt exec` retirement inventory (`file:line`).
5. Findings ranked `HIGH` / `MED` / `LOW` with epistemic tags.

When done, report concise summary via `worker_done`.
Placement: this machine (local), the user named it.
