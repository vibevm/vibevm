# AGY-04 — Unified `vibe-cli`: `prompt agy-hook` & `flags`, `vibe agent`, `vibe show config`, `vibe mcp`, `vibe wt exec`, Ctrl-E Picker & Legacy Gemini Retirement

Outcome: The single `vibe` binary compiles cleanly and delivers full `agy` (`hook` + `agent` carriers, `--agy-carrier`), universal user-only `use_prefix` (`--use-prefix` / `--no-prefix`) across all 7 harnesses identically in `vibe prompt flags`, `vibe agent`, `vibe wt exec`, and the Ctrl-E picker, `vibe show config` override display, `vibe mcp --agent agy`, and complete retirement of legacy `gemini` (`ExecAgent::Gemini` removed, `wt exec gemini` rejected, `GEMINI.md` untouched).
Write:   `crates/vibe-cli/src/cli/prompt.rs`, `crates/vibe-cli/src/cli/agent.rs`, `crates/vibe-cli/src/cli/mcp.rs`, `crates/vibe-cli/src/cli/wt.rs`, `crates/vibe-cli/src/commands/prompt.rs`, `crates/vibe-cli/src/commands/prompt/**`, `crates/vibe-cli/src/commands/agent.rs`, `crates/vibe-cli/src/commands/agent/**`, `crates/vibe-cli/src/commands/show/config.rs`, `crates/vibe-cli/src/commands/show/config/**`, `crates/vibe-cli/src/commands/mcp/**`, `crates/vibe-cli/src/commands/ai/**`, `crates/vibe-cli/src/commands/wt_exec.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`, `crates/vibe-cli/tests/cli_agent_launch.rs`, `crates/vibe-cli/tests/cli_agent_preset_identity.rs`, `crates/vibe-cli/tests/cli_app_agents.rs`, `crates/vibe-cli/tests/cli_prompt.rs`, `crates/vibe-cli/tests/cli_prompt_matrix.rs`, `crates/vibe-cli/tests/cli_mcp*.rs`, `crates/vibe-cli/tests/cli_registry_mgmt.rs`, `crates/vibe-cli/tests/cli_ai_connections.rs`, `crates/vibe-cli/tests/cli_wt_exec.rs`
Check:   `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe agy_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_exec agy_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_agent_launch agy_ && cargo test -p vibe-cli --test cli_agent_launch --test cli_agent_preset_identity --test cli_app_agents --test cli_prompt --test cli_prompt_matrix --test cli_wt_exec --test cli_registry_mgmt --test cli_ai_connections`
State:   accepted df6e24e24
Note:    Depends on: AGY-02, AGY-03. Unified single-binary wave per Gate F finding #1. Spec: `spec://org.vibevm.core/vibevm/common/PROP-076#SYS-AGY`, `#SYS-USER-USE-PREFIX`, `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT`.

## Required Implementation Details

1. **Conform 600-line budget:** `commands/agent/launch.rs` is **570 lines**! Put CLI prefix-flag parsing (`--use-prefix`, `--no-prefix`, `--agy-carrier`) and `UserConfig::load_own()` policy helpers in **NEW `crates/vibe-cli/src/commands/agent/launch/prefix_flags.rs`** (modeled on `worker_prefix.rs`), and put `vibe prompt agy-hook` in **NEW `crates/vibe-cli/src/commands/prompt/agy_hook.rs`** so every file stays strictly `< 600` lines!

2. **`vibe prompt agy-hook --lane <path>` (`cli/prompt.rs`, `commands/prompt.rs`, `commands/prompt/agy_hook.rs`):**
   - Add `#[command(hide = true)] AgyHook { #[arg(long)] lane: PathBuf }` (hidden leaf avoids cluttering user help AND passes `mcp_inventory` cleanly!).
   - Reads hook JSON from stdin, validates `--lane` is a regular file (capped to a safe bound, e.g. 16 MiB, UTF-8), calls `vibe_workspace::system_prompt::agy::build_agy_hook_stdout(&stdin, &lane_bytes)`, writes exact JSON to stdout.

3. **Universal `--use-prefix` / `--no-prefix` & `--agy-carrier <hook|agent>` in `vibe prompt flags` and `vibe agent`:**
   - `cli/prompt.rs` (`Flags`): add `--use-prefix` (`conflicts_with = "no_prefix"`), `--no-prefix` (`conflicts_with = "use_prefix"`), and `--agy-carrier <hook|agent>` (reject on non-`agy` harness!).
   - `commands/agent/launch/prefix_flags.rs`: parse and strip `--use-prefix`, `--no-prefix`, `--agy-carrier <val>` / `--agy-carrier=<val>` ONLY before the first literal `--` (preserving all post-`--` args verbatim!). Reject simultaneous `--use-prefix` + `--no-prefix`, reject `=value` on `--use-prefix`/`--no-prefix`, reject `--agy-carrier` on non-`agy` kinds.
   - Read user config strictly via `UserConfig::load_own()` (never `load()`).
   - Call shared `resolve_effective_delivery(kind, manifest_delivery, &own_cfg.system_prompt, cli_use_prefix)` across BOTH `vibe prompt flags` and `vibe agent` (including native Pi/Hermes paths in `launch.rs:232-273` — when `use_prefix` resolves to `false`, native Pi/Hermes ALSO bypass prefix injection cleanly!).
   - **Observable `vibe prompt flags` contract (per Gate F #4):**
     - `vibe prompt flags` uses `plan_agy_carrier(...)` (pure, zero disk writes, never invents a nonexistent repo file), prints the exact planned flags + clear note explaining that `vibe agent agy` materializes the runtime carrier at launch.
     - `vibe agent agy` calls `plan_agy_carrier(...)`, checks `agy_carrier_verdict` via `harness_version.rs` (handling verified `1.5.27`, unverified/unknown cleanly via soft launch), checks `--agent` conflict ONLY when `effective_delivery == Launch && carrier_mode == AgyCarrierMode::Agent`, materializes the carrier via `materialize_agy_carrier(...)` right before exec, and execs `agy`.
     - When `EffectiveDelivery::ReadProject` or `EffectiveDelivery::ReadUserDisabled(_)`: emit ZERO prefix flags/env, create ZERO carrier files, skip conflict checks, emit 1-line dim note naming the reason!

4. **`vibe wt exec` & Ctrl-E Picker (`cli/wt.rs`, `commands/wt_exec.rs`, `commands/wt/mod.rs`):**
   - `cli/wt.rs`: update `agent` help to `claude, codex, qwen, opencode, pi, hermes, agy` (remove `gemini`); add `--use-prefix` (`conflicts_with = "no_prefix"`), `--no-prefix` (`conflicts_with = "use_prefix"`), `--agy-carrier <hook|agent>` (reject on non-`agy`).
   - `commands/wt_exec.rs`:
     - Remove `ExecAgent::Gemini` completely! `ExecAgent` wraps `HarnessKind` (`claude-code` -> `Claude`, `qwen-code` -> `Qwen`, `HarnessKind::parse` for all 7 kinds; unknown error lists the 7 names and rejects `gemini`).
     - Resolve optional project `Manifest` from `root.join(Manifest::FILENAME)` when present (in-repo or stealth override root) so `project_delivery = manifest.as_ref().map(|m| kind.delivery(m)).unwrap_or_else(|| HarnessTable::default().delivery(kind.as_str()))`.
     - Load user config strictly via `UserConfig::load_own()?`.
     - Call shared `resolve_effective_delivery(kind, project_delivery, &own_cfg.system_prompt, cli_use_prefix)` **BEFORE** any prefix flag, carrier preparation, or `--agent` conflict check! (Fixes Gate F #4: project `delivery = "read"` + default user `use_prefix = true` MUST NOT create an `agy` carrier or reject `--agent`!)
     - When `EffectiveDelivery::Launch` and `kind == HarnessKind::Agy`:
       - For `agy`, prefer `AGENT-LANE.md` before `SYSTEM.md` in `carrier_file` (falling back cleanly to `SYSTEM.md` → `STATIC.xml` → `STATIC.md` → `INDEX.md`).
       - Resolve `(carrier_mode, _)` via `resolve_agy_carrier_mode(manifest.as_ref(), &own_cfg.system_prompt, cmd.agy_carrier)`.
       - Refuse conflicting user `--agent` / `--agent=...` ONLY when `carrier_mode == AgyCarrierMode::Agent`.
       - Use `plan_agy_carrier(&settings, carrier_mode, &vibe_exe, &carrier_path, ...)` for deterministic `--dry-run` (zero writes!) and call `materialize_agy_carrier(...)` ONLY when `!cmd.dry_run`! Normalize paths via `agent_path()` for child argv & hook command on Windows.
       - Set `delivery_mode` to `"agy-session-start-hook"` (`Hook`) or `"agy-custom-agent"` (`Agent`).
     - When `EffectiveDelivery::ReadProject` or `EffectiveDelivery::ReadUserDisabled(_)`: set `delivery_mode` to `"read"` / `"read-no-prefix"`, emit ZERO prefix flags/env, create ZERO carriers, add concise `note`!
     - External `vibedeps` store access (independent of `use_prefix` and `delivery`):
       - `HarnessKind::Claude | HarnessKind::Codex | HarnessKind::Agy => Some("--add-dir")`.
       - Separate `--add-dir <store_root>` + `VIBE_VIBEDEPS_STORE_ROOT`, disabled only by `--no-store-access`.
     - Add `use_prefix: bool` and `#[serde(skip_serializing_if = "Option::is_none")] agy_carrier: Option<&'static str>` to `Plan` JSON.
   - `commands/wt/mod.rs`: replace `"gemini"` with `"agy"` in `picker_exec` and populate `use_prefix: false, no_prefix: false, agy_carrier: None`.

5. **`vibe show config`, `vibe mcp`, `vibe ai`, `commands/prompt/{harness_version,supplied_base}`:**
   - `commands/show/config.rs` & `config/view.rs`: include `own.system_prompt` in `ConfigReport` JSON (`skip_serializing_if` or typed summary); in human output render a `system_prompt` row ONLY when `!own.system_prompt.is_default()` so existing default human fixture tests (`view.rs:239-322`) remain 100% unchanged! Add unit tests `agy_show_config_default_and_override` in `--bin vibe`.
   - Update exhaustive `Agent` / `HarnessKind` arms in `commands/mcp/**`, `cli/mcp.rs`, `commands/ai/**`, `commands/prompt/harness_version.rs`, `commands/prompt/supplied_base.rs`.

6. **Bounded Acceptance Witness Tests (all prefixed `agy_` so `cargo-test-ran.sh` proves >0 tests ran!):**
   - `cli_prompt` / `cli_prompt_matrix`: `agy_hook_chunks_310kb_and_excludes_children`, `agy_flags_hook_and_agent_modes_and_no_prefix`, seven-harness `use_prefix = false` suppression test.
   - `cli_agent_launch`: `agy_launch_hook_agent_no_prefix_and_conflict`, `agy_seven_kind_user_use_prefix_and_pass_through_delimiter`.
   - `cli_wt_exec`: `agy_wt_exec_hook_agent_read_no_prefix_store_and_gemini_rejected` (covers `hook`, `agent`, project `delivery = "read"` + user `--agent` allowed + zero carrier, `--no-prefix` + `--use-prefix` across harnesses, `--no-store-access` orthogonal to `--no-prefix`, `--dry-run --json` creates zero carrier files, real stub child execution, stealth override, and `wt exec gemini` rejection!).
   - Update existing `cli_agent_preset_identity.rs`, `cli_app_agents.rs`, `cli_registry_mgmt.rs`, `cli_ai_connections.rs` cleanly (preserving negative `"gemini"` assertions!).

## Explicit Constraints
- Zero edits outside `Write` area. Keep every modified file strictly under conform's 600-line budget.
- Run `cargo fmt --check`, `cargo xtask fs-guard check`, `cargo xtask conform check`, and the FULL `Check` command before committing.
