##subagent-quiet-clause

# Mode 1 Read-Only Scout 2 — User Config Consent, Closed Vocabularies & `wt_exec`

You are an independent read-only Mode 1 Audit scout for campaign `agy-prefix-2026-12`.
**Baseline SHA:** `dfeac84f70d6e83aaa0257780a16f05a0b984b5d` (already checked out in your worktree).

## Strict Rules
- **DO NOT edit any product code, Cargo files, tests, or specs.**
- **DO NOT run git commit, git push, or modify any tracked files.**
- **Write ONLY ONE file:** `/data/git/vibevm/campaigns/agy-prefix-2026-12/audit/raw/scout-2-config-consent-and-ids.md`.
- Tag EVERY claim as `observed` (with exact `file:line` or command output), `assumed`, or `unknown`.
- Do NOT spawn subagents.

## Your Audit Boundary

1. **User-level configuration & corporate overlay boundary:**
   - Read `/data/git/vibevm/crates/vibe-core/src/user_config.rs` and every relevant submodule under `/data/git/vibevm/crates/vibe-core/src/user_config/` (especially `load()` vs `load_own()`, `save_to()`, `#[serde(deny_unknown_fields)]`, comment-preserving edits, and `location.rs`).
   - Read `/data/git/vibevm/crates/vibe-cli/src/commands/vvm/site/layers.rs` and `apply.rs` and `/data/git/vibevm/crates/vibe-cli/src/commands/show/config.rs` and `/data/git/vibevm/crates/vibe-cli/src/commands/app/extras/settings.rs` (to see the exact canonical pattern for mutating `~/.vibe/config.toml` safely).
   - Answer precisely:
     - How does `UserConfig::load()` merge corporate site config vs user's own `~/.vibe/config.toml`?
     - Could a corporate site config or project `vibe.toml` accidentally set or override `[system_prompt.agy] paid_prefix` if we read `load()` instead of `load_own()`? What is the right precedence?
     - How should per-project overrides (if owner chooses them) be keyed so they don't break on worktrees, symlinks, or moved paths (compare with `override-bindings.toml` / git common-dir vs project coordinate `group/name`)?
     - How does `vibe show config` render sections and JSON output? Does adding a new section to `UserConfig` break any existing round-trip or snapshot tests?

2. **Exhaustive closed-vocabulary & agent-surface inventory (`gemini` vs `agy`):**
   - Inspect EVERY file across the workspace that enumerates harnesses, agents, presets, projections, MCP inventory, or CLI completions/help:
     - `crates/vibe-core/src/agent_ids.rs`
     - `crates/vibe-core/src/manifest/package/system_prompt/harness.rs` (and `system_prompt.rs`)
     - `crates/vibe-workspace/src/system_prompt/harness.rs`
     - `crates/vibe-app/src/agents/presets.rs` (and `crates/vibe-app/src/agents/**`)
     - `crates/vibe-agent-projection/**`
     - `crates/vibe-cli/src/commands/wt_exec.rs`, `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`
     - `crates/vibe-cli/src/commands/agent/**` (e.g. `add`, `list`, `launchers.rs`)
     - `crates/vibe-cli/src/commands/mcp/**` and `crates/vibe-cli/tests/mcp_inventory.rs` (or similar inventory tests)
     - `crates/vibe-cli/src/commands/init/**` or `prompt/init.rs` or `doc/**` or `specdoc`
     - `vibe-check` / `EntrypointFile::Gemini` (verify `GEMINI.md` stays untouched!)
   - Produce a COMPLETE table of every enum, match arm, test, doc, and help string that will be affected by:
     - Adding `agy` across all layers,
     - Option 1: Removing `ExecAgent::Gemini` from `wt_exec` + Ctrl-E picker (keeping or dropping `AgentId::Gemini` / `vibe-app` preset `"gemini"`),
     - Option 2: Keeping `gemini` alongside `agy`.

3. **Unified launch path between `vibe agent agy` and `vibe worktree exec agy`:**
   - Compare `crates/vibe-cli/src/commands/agent/launch.rs` and `crates/vibe-cli/src/commands/wt_exec.rs` line by line:
     - Note how `wt_exec.rs` currently resolves `carrier_file()` directly (`SYSTEM.md` / `AGENT-LANE.md` / `STATIC.xml` / `STATIC.md` / `INDEX.md`) AND supports stealth overrides (`resolve_stealth_override_for_path`) AND `--json` dry-run mode AND `--no-store-access`!
     - How must the 4× paid-prefix consent gate behave identically in BOTH `vibe agent agy` and `vibe wt exec agy` (including `vibe wt exec --json agy`, `vibe wt exec` from Ctrl-E picker, and stealth overrides)?
     - Check whether `vibe agent` has CLI flags of its own (like `--worker-prefix` in `worker_prefix.rs`) and how `--allow-paid-prefix` / `--no-paid-prefix` should be parsed without colliding with native `agy` flags!

## Deliverable Format
Write `/data/git/vibevm/campaigns/agy-prefix-2026-12/audit/raw/scout-2-config-consent-and-ids.md` with:
1. User-config & corporate-layer findings (exact `file:line`, `load()` vs `load_own()`, `save_to()`, `vibe show config`, test impact).
2. Complete cross-crate inventory table of every `gemini` / harness / agent touchpoint.
3. Exact `vibe agent` vs `vibe wt exec` alignment analysis (including `--json`, stealth overrides, CLI flag stripping).
4. Concrete findings list with severity (`HIGH` / `MED` / `LOW`) and epistemic tags.

When done, report concise summary via `worker_done`.
Placement: this machine (local), the user named it.
