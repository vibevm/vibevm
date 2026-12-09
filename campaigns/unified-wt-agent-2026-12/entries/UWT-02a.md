# UWT-02a — Unified `vibe-cli` Launch Engine, `Result<i32>` Plumbing, Store Access, Pure `--dry-run` & `wt exec` → `wt agent` Migration

Outcome: Legacy `vibe wt exec` (`WtCommand::Exec`, `commands/wt_exec.rs`, `cli_wt_exec.rs`) is completely removed; `vibe agent`, `vibe wt agent` (`vibe worktree agent`, intercepting the single shared `WtCommand::Agent` leaf), and the `Ctrl-E` picker run ONE unified launch engine with `target_dir` cwd + 5 `GIT_*` scrubbed, named `agents.toml` launchers, full `PROP-076` across all 7 harnesses, stealth overrides, universal external `vibedeps` store access (`--no-store-access`), pure `--dry-run --json`, and clean `Result<i32>` exit-code return through `main.rs` (zero nested `process::exit`).
Write:   `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/cli/agent.rs`, `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`, `crates/vibe-cli/src/commands/mod.rs`, `crates/vibe-cli/src/commands/agent.rs`, `crates/vibe-cli/src/commands/agent/**`, `crates/vibe-cli/src/commands/prompt/flags.rs`, `crates/vibe-cli/src/commands/wt/**`, `crates/vibe-cli/src/commands/wt_exec.rs`, `crates/vibe-cli/tests/cli_wt_exec.rs`, `crates/vibe-cli/tests/cli_wt_agent.rs`, `crates/vibe-cli/tests/cli_wt_parity.rs`, `crates/vibe-cli/tests/cli_agent_launch.rs`
Check:   `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_agent uwt_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_agent_launch uwt_ && cargo test -p vibe-cli --test cli_wt_agent --test cli_wt_parity --test cli_agent_launch`
State:   accepted 85dd4d8ac, packets 1/6, failed checks 0/2
Note:    Depends on: UWT-01. Scope deliberately bounded (~500 lines net) by deferring `+wt` / `+wtui` / post-exit lifecycle to UWT-02b. Spec: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT`.

## Required Implementation Details

1. **Conform 600-line budget & clean module extraction (Gate F #6 & #8):**
   - `commands/agent/paths.rs` (NEW, ~50 lines): move shared Windows `agent_path()` here from `wt_exec.rs`; update `commands/prompt/flags.rs` and `commands/agent/launch.rs` to import from `commands/agent/paths.rs`.
   - `commands/agent/launch/store_access.rs` (NEW, ~110 lines): shared external `vibedeps` store access calculation (`Project::open(target_dir)` + `external_store_access_roots`, `--add-dir` for Claude/Codex/Agy, `--include-directories` for Qwen, `VIBE_VIBEDEPS_STORE_ROOT`, Hermes note, `--no-store-access` opt-out, scrubbing inherited `VIBE_VIBEDEPS_STORE_ROOT` when disabled/empty).
   - `commands/agent/launch/process.rs` (NEW, ~200 lines): `LaunchDisposition::Replace` (plain Unix `execvp`) vs `LaunchDisposition::Wait` (spawn & wait returning `ChildOutcome { code: i32, interrupted: bool }`), always applying `current_dir(target_dir)` when set, scrubbing the 5 `INHERITED_GIT_PATH_VARS` + `VIBE_VWT_DELEGATED`, and handing off corporate routes cleanly WITHOUT calling `std::process::exit`.
   - `crates/vibe-cli/src/main.rs` (`587` baseline lines — minimal 4-line edit to keep strictly `< 600` lines!): mirror `Command::Wt` at `:466` so `Command::Agent` returns `Result<i32>` and exits cleanly at the top level! Update `commands/agent.rs` & `commands/agent/launch.rs` (`< 480` lines!) to return `Result<i32>` across ALL branches (including soft launch, opted-out, Pi/Hermes native, and Hermes READY/selected!).

2. **Delete `vibe wt exec` & Intercept Shared `WtCommand::Agent` (Gate F #2):**
   - **Delete** `crates/vibe-cli/src/commands/wt_exec.rs` and remove `pub(crate) mod wt_exec;` from `commands/mod.rs`.
   - In `crates/vibe-cli/src/cli/wt.rs`: remove `WtCommand::Exec` and `ExecArgs` completely! `cli/wt.rs` now uses `vibe_wt::WtCommand` directly (which already carries the single shared `WtCommand::Agent(AgentForwardArgs)` leaf from `UWT-01`!).
   - In `crates/vibe-cli/src/commands/wt/mod.rs`:
     - Preserve `mutation_cwd` recovery-before-mutation refusal (`cli_wt_parity.rs:180-215`).
     - Intercept `WtCommand::Agent(args)` directly in host via `commands/wt/agent.rs` (NEVER delegate back to `vwt`!).
     - Wire `HostHooks.run_agent` and `HostHooks.exec_agent` (`picker_agent`, invoking `commands/wt/agent.rs` with `--pick-launcher --worktree <selected_path>`, mapping non-zero child exit to `WtError::CommandExit(code)`!).
   - In `crates/vibe-cli/src/commands/wt/agent.rs` (NEW, ~230 lines):
     - Parses `vibe wt agent` options (`--worktree <branch|path>`, `--use-prefix`, `--no-prefix`, `--agy-carrier`, `--no-store-access`, `--dry-run`, `--json`, `--pick-launcher`, `--` boundary consuming first `--`) and delegates directly into the unified `commands/agent/launch::launch_at(...)` engine!
     - `--pick-launcher`: lists resolved user launchers from `agents.toml` + all 7 built-in harnesses (via interactive `dialoguer::Select`, cancelling cleanly without launching), then launches in the selected worktree.
     - Stealth override fallback: when `target_dir` lacks `vibe.toml`, consults `resolve_stealth_override_for_path` (using stealth root as instruction source only while keeping child cwd at `target_dir`, never mutating foreign repo!).
     - Pure `--dry-run` / `--dry-run --json`: emits deterministic JSON plan (`agent`, `launcher`, `program`, `argv`, `env_overrides`, `use_prefix`, `agy_carrier`, `target_dir`, `source_kind`, `delivery_mode`, `store_access_roots`, `store_access_enabled`, `note`) with ZERO harness binary spawns, ZERO carrier writes, ZERO worktree mutations!

3. **Migrations & Bounded Witness Tests:**
   - Update `crates/vibe-cli/src/cli/mcp_inventory_tests.rs:170` (`wt exec` → `wt agent`).
   - Update `crates/vibe-cli/tests/cli_wt_parity.rs` (`exec` → `agent`).
   - Delete `crates/vibe-cli/tests/cli_wt_exec.rs` and create `crates/vibe-cli/tests/cli_wt_agent.rs` (`< 580` lines!) porting all coverage + adding `uwt_` tests:
     - `uwt_wt_exec_and_worktree_exec_are_rejected`
     - `uwt_wt_agent_runs_named_alias_and_all_seven_harnesses_with_store_access`
     - `uwt_wt_agent_dry_run_json_is_pure_and_preserves_double_dash_boundary`
     - `uwt_wt_agent_stealth_override_keeps_child_cwd_in_target`
   - In `crates/vibe-cli/tests/cli_agent_launch.rs`, add `uwt_plain_agent_grants_external_store_access_and_honors_no_store_access` (proving store access now works on plain `vibe agent` too while preserving legacy `--` passthrough!).

## Explicit Constraints
- Zero edits outside `Write` area. Keep every modified/new production `src/**` file and new test file strictly `< 600` lines.
- Verify zero live `wt_exec` / `WtCommand::Exec` references remain in `crates/vibe-cli/src/`.
- Run `rustfmt --edition 2024 --check` on all modified/new files, `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (zero warnings in any modified/new file), `cargo xtask fs-guard check`, `cargo xtask conform check` (0 new findings), and the FULL `Check` command before committing.
