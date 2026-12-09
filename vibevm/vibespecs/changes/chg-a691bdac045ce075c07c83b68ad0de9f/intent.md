# Intent — Unified Worktree Agent Engine, `+wt` Modifiers, `vwt agent`, and `wt exec` Retirement

Change ID: `chg-a691bdac045ce075c07c83b68ad0de9f`
Campaign: `campaigns/unified-wt-agent-2026-12`
Contract: `campaigns/unified-wt-agent-2026-12/CONTRACT.md`

## Why

1. `vibe agent` and `vibe wt exec` currently implement two separate launch planners: `vibe agent` owns named `agents.toml` launchers, full `PROP-076` cache-stable prefix delivery across all 7 harnesses, Pi/Hermes native bootstrap, Claude `vibe-worker`, Codex layered profile, Qwen identity sampling, and corporate routes, while `vibe wt exec` owns worktree targeting, stealth override fallback, external `vibedeps` store grants (`--add-dir` / `--include-directories` / `VIBE_VIBEDEPS_STORE_ROOT`), and `--dry-run`.
2. Developers want one unified launch engine reachable both from `vibe agent <launcher> +wt ...` (ergonomic `+` modifiers for instant worktree isolation + post-exit cleanup) AND symmetrically from `vibe wt agent <launcher>` / `vibe worktree agent` / standalone `vwt agent` / `Ctrl-E` picker — with `vibe wt exec` retired immediately.

## What Changes

1. **`vibe-wt` lifecycle & standalone `vwt agent` (`UWT-01`):**
   - Expose non-Jinja petname branch allocator with collision retry, `SwitchReport.branch_created: bool` + `SwitchOptions.require_new_branch: bool`, and pre-staging `is_branch_integrated_into(...)` helper.
   - Rename/update picker `ExecAgent` hint (`vibe wt exec --help` → `vibe wt agent --help`) and wire standalone `vwt agent <args...>` + standalone `Ctrl-E` to delegate byte-for-byte to sibling `vibe[.exe]` (with `PATH` fallback and `VIBE_VWT_DELEGATED=1` one-hop loop guard, zero Cargo dependency on `vibe-cli`, keeping `--no-default-features` lean).
2. **Unified `vibe-cli` engine, `+` modifiers, `vibe wt agent`, and `wt exec` removal (`UWT-02`):**
   - Delete `vibe wt exec` (`WtCommand::Exec`, `commands/wt_exec.rs`), moving shared Windows `agent_path()` to `commands/agent/paths.rs` and migrating `mcp_inventory_tests.rs`, `cli_wt_parity.rs`, and `cli_wt_exec.rs` → `cli_wt_agent.rs`.
   - Implement contiguous `+` modifier parser (`+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `+ask` default, `+keep`, `+merge`, `+merge/force`, `+remove`, `+remove/force`) with distinct `force_merge: bool` and `force_remove: bool`, symmetric with `vibe wt agent` / `vwt agent` flags (`--worktree`, `--on-exit`, `--force-merge`, `--force-remove`, `--use-prefix`, `--no-prefix`, `--agy-carrier`, `--no-store-access`, `--dry-run`, `--json`).
   - Unify `vibe agent` to accept `target_dir`, scrub the 5 `GIT_*` path env vars, support stealth override source selection, grant external `vibedeps` store access on ALL launches, support pure `--dry-run` / `--dry-run --json`, and switch between Unix `execvp` (plain launch) and `spawn + wait` (worktree mode) with terminal restoration before `+ask` and safe guarded post-exit finalization (`D1a-1`, `D1b-1`, `D2-A`).
3. **Specs, docs, `specmap.json` & E2E verification (`UWT-03`):**
   - Promote `PROP-074` `#WORKTREE-UNIFIED-AGENT`, update `PROP-076` & `docs/system-prompt/README.md`, regenerate `specmap.json`, verify zero live `wt exec` references, run full workspace + Windows cross-check + live E2E tests.
