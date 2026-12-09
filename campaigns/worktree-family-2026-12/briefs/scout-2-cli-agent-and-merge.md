##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this brief and the crates you inspect. Make ZERO edits to product/source files — this is a strictly read-only Mode 1 audit!

# Mode 1 Scout 2 — Agent/Grep CLI (`vwt family`), Merge/Remove Family Semantics & `+wt --child` Integration

- **Campaign:** `worktree-family-2026-12`
- **Write ONLY this report:** `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/raw/scout-2-cli-agent-and-merge.md`
- **Read first:**
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/VISION.md`
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/SCOPE.md`
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/BASELINE.md`

## Audit Questions (Line-Cited Evidence Required)
1. **CLI surface in `vibe-wt` and `vibe-cli`:**
   - Inspect `crates/vibe-wt/src/cli/mod.rs` (524 lines!), `cli/dispatch.rs` (494 lines!), `cli/agent_forward.rs`, `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`.
   - Design `WtCommand::Family(FamilyArgs)` (and subcommands: default `tree`, `parent`, `children`, `siblings`, `root`, `lineage`, `reparent`), making sure `cli/mod.rs` and `cli/dispatch.rs` stay strictly `< 600` lines (recommend splitting `cli/family.rs`!).
   - Specify the exact **1-worktree-per-line `grep`-friendly output schema** (`tree`, `--plain`, `--flat`, `--format pairs|tsv|json`), exact token grammar (`id=`, `parent=`, `depth=`, `slot=`, `state=`, `ahead=`, `locks=`, `path=`), escaping rules for paths with spaces, and single-line scriptable output for `parent` / `children` / `siblings` / `root` / `lineage` (`--path`, `--branch`, `--id`, `--json`).
   - Check `mcp_inventory_worktree_help_has_no_rustdoc_even_on_hidden_leaves` so new clap doc comments never trip it!
2. **Family-aware `switch`, `merge`, and `remove`:**
   - Inspect `crates/vibe-wt/src/ops_switch.rs`, `ops_merge.rs`, `ops_remove.rs`, `git/integration.rs`.
   - On `vwt switch -c <name> --child [--no-stash]`: how does `--child` interact with `--base <ref>`, `--create`, bare `vwt switch --child` (auto petname?), and detached HEAD?
   - On `vwt merge`: currently `resolve_effective_target` resolves target branch when `--target` is omitted. How should family parent branch take precedence over repo default branch when merging a child worktree (and what if the parent worktree was deleted or detached)?
   - On `vwt remove`: currently removes one worktree. What happens when removing a worktree that still has living children? Propose exact CLI flags (`--reparent` vs `--recursive`) and safety guards (bottom-up recursive removal checking locks/dirty/integration on EVERY descendant BEFORE deleting any of them!).
3. **Unified `vibe agent` / `vibe wt agent` `+wt` modifier integration:**
   - Inspect `crates/vibe-cli/src/commands/agent/launch/worktree_mods.rs` (261 lines), `worktree_exit.rs` (246 lines), `request.rs` (109 lines), `commands/wt/agent.rs` (347 lines).
   - Design the exact modifier grammar for child creation in `vibe agent`: e.g. `+wt --child`, `+child` / `+child <name>` / `+child=<name>` (or `+wt/child`), `--no-stash` / `+no-stash` — analyze clashes, typos, `--dry-run --json` fields (`parent_worktree`, `transfer_dirty`), and `WorktreeLease` updates (pinning parent branch/OID as `launch_base_branch` / `launch_base_oid` so `+merge` / `+merge/force` merges back into the **family parent** automatically!).

## Output Format
Write a concise, line-cited Markdown report to `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/raw/scout-2-cli-agent-and-merge.md` separating **Observed (line-cited)** from **Proposed Design** and **Decisions for Owner**. When finished, call `worker_done` with `reportPath`.

Placement: this machine (local), the user named it.
