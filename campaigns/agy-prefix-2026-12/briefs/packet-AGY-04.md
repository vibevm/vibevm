##subagent-quiet-clause

# Bounded Executor Packet — `AGY-04`

Input boundary: `bounded-packet` — read ONLY this packet, `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-04.md`, `/data/git/vibevm/campaigns/agy-prefix-2026-12/CONTRACT.md`, `crates/vibe-workspace/src/system_prompt/agy.rs`, and the exact files inside your `Write` area below. Do NOT load the full boot lane, do NOT spawn subagents, and do NOT run `git push` or regenerate `specmap.json`.

## Task
Implement entry **`AGY-04`** (unified `vibe-cli` single-binary wave) in full on branch `agy-prefix/AGY-04` (checked out in your worktree from `main` after `AGY-01`, `AGY-02`, and `AGY-03`).

Read `/data/git/vibevm/campaigns/agy-prefix-2026-12/entries/AGY-04.md` completely and wire against the exact public APIs already landed in `vibe_core`, `vibe_agent_projection`, `vibe_mcp`, and `vibe_workspace::system_prompt::agy`:
- `AgyCarrierMode` (`Hook`, `Agent`), `AgyCarrierPlan`, `AGY_VERIFIED_VERSION` (`"1.5.27"`), `agy_carrier_verdict`, `conflicting_flags`, `build_agy_hook_stdout`, `plan_agy_carrier`, `materialize_agy_carrier`, `PrefixDecisionSource`, `PrefixDecision`, `resolve_use_prefix`, `EffectiveDelivery` (`Launch`, `ReadProject`, `ReadUserDisabled(PrefixDecisionSource)`), `resolve_effective_delivery`, `CarrierModeSource`, `resolve_agy_carrier_mode`.

### Key Requirements (Execute Every One Verbatim)
1. **Conform 600-line budget:** Keep every modified file strictly `< 600` lines! Specifically:
   - Put CLI prefix-flag parsing & shared `UserConfig::load_own()` policy helpers in **NEW `crates/vibe-cli/src/commands/agent/launch/prefix_flags.rs`** (keeping `commands/agent/launch.rs` `< 600` lines!).
   - Put `vibe prompt agy-hook` handler in **NEW `crates/vibe-cli/src/commands/prompt/agy_hook.rs`**.
2. **`vibe prompt agy-hook --lane <path>`:**
   - `#[command(hide = true)] AgyHook { #[arg(long)] lane: PathBuf }` in `cli/prompt.rs`.
   - Reads hook stdin JSON, validates `--lane` is a regular file (<= 16 MiB, UTF-8), calls `build_agy_hook_stdout(&stdin, &lane_bytes)`, writes exact JSON to stdout, exits 0.
3. **Universal `--use-prefix` / `--no-prefix` & `--agy-carrier <hook|agent>` in `vibe prompt flags` and `vibe agent`:**
   - `cli/prompt.rs` (`Flags`): `--use-prefix` (`conflicts_with = "no_prefix"`), `--no-prefix` (`conflicts_with = "use_prefix"`), `--agy-carrier <hook|agent>` (reject on non-`agy`).
   - `commands/agent/launch/prefix_flags.rs`: strip `--use-prefix`, `--no-prefix`, `--agy-carrier <val>` / `--agy-carrier=<val>` ONLY before the first literal `--` (preserving all post-`--` args verbatim!). Reject simultaneous `--use-prefix` + `--no-prefix`, reject `=value` on `--use-prefix`/`--no-prefix`, reject `--agy-carrier` on non-`agy` kinds.
   - Read user config strictly via `UserConfig::load_own()` (NEVER `load()`).
   - Call `resolve_effective_delivery(kind, manifest_delivery, &own_cfg.system_prompt, cli_use_prefix)` for ALL 7 harnesses (`claude`, `codex`, `opencode`, `qwen`, `hermes`, `pi`, `agy` — INCLUDING native Pi/Hermes paths in `launch.rs`!).
   - When `EffectiveDelivery::ReadProject` or `EffectiveDelivery::ReadUserDisabled(source)`: emit ZERO prefix flags/env, create ZERO carrier files, skip conflict checks, emit concise dim note naming the reason!
   - When `EffectiveDelivery::Launch` for `HarnessKind::Agy`:
     - Resolve `(carrier_mode, _)` via `resolve_agy_carrier_mode(Some(&selected.manifest), &own_cfg.system_prompt, cli_agy_carrier)`.
     - In `vibe prompt flags`: pure `plan_agy_carrier(...)` (zero disk writes!) + exact planned flags + clear note.
     - In `vibe agent agy`: check `agy_carrier_verdict` via `harness_version.rs` (soft-launch cleanly if unverified/unknown); check `--agent` conflict ONLY when `carrier_mode == AgyCarrierMode::Agent`; call `materialize_agy_carrier(&plan, settings.path(), &lane_bytes)` right before exec; exec `agy`. (Check `vibe_exe = std::env::current_exe()?` and normalize Windows verbatim disk prefix before `plan_agy_carrier`!)
4. **`vibe wt exec` & Ctrl-E Picker (`cli/wt.rs`, `commands/wt_exec.rs`, `commands/wt/mod.rs`):**
   - `cli/wt.rs`: replace `gemini` with `agy` in help (`claude, codex, qwen, opencode, pi, hermes, agy`); add `--use-prefix`, `--no-prefix` (mutually exclusive), `--agy-carrier <hook|agent>` (reject on non-`agy`).
   - `commands/wt_exec.rs`:
     - Remove `ExecAgent::Gemini` completely (`ExecAgent` wraps `HarnessKind`; `wt exec gemini` rejected!).
     - Load optional `Manifest` from `root.join(Manifest::FILENAME)` when present to determine `project_delivery` (else `HarnessTable::default().delivery(kind.as_str())`), load user config via `UserConfig::load_own()?`, call `resolve_effective_delivery(...)` **BEFORE** any prefix flag, carrier planning/materialization, or `--agent` conflict check!
     - When `EffectiveDelivery::Launch` and `kind == HarnessKind::Agy`: prefer `AGENT-LANE.md` before `SYSTEM.md` in `carrier_file`; resolve `carrier_mode`; refuse conflicting user `--agent` ONLY when `carrier_mode == AgyCarrierMode::Agent`; use `plan_agy_carrier(...)` (zero writes on `--dry-run`!) and `materialize_agy_carrier(...)` ONLY when `!cmd.dry_run`; set `delivery_mode` to `"agy-session-start-hook"` or `"agy-custom-agent"`.
     - When `ReadProject` or `ReadUserDisabled(_)`: set `delivery_mode` to `"read"` / `"read-no-prefix"`, emit ZERO prefix flags/env, create ZERO carriers, add concise `note`.
     - Store access (independent of `use_prefix` and `delivery`): `HarnessKind::Claude | HarnessKind::Codex | HarnessKind::Agy => Some("--add-dir")`, separate `--add-dir <store_root>` + `VIBE_VIBEDEPS_STORE_ROOT`, disabled only by `--no-store-access`.
     - Extend `Plan` JSON with `use_prefix: bool` and `#[serde(skip_serializing_if = "Option::is_none")] agy_carrier: Option<&'static str>`.
   - `commands/wt/mod.rs`: replace `"gemini"` with `"agy"` in `picker_exec`, passing `use_prefix: false, no_prefix: false, agy_carrier: None`.
5. **`vibe show config`, `vibe mcp`, `vibe ai`, `commands/prompt/{harness_version,supplied_base}`:**
   - `commands/show/config.rs` & `config/view.rs`: include `own.system_prompt` in `ConfigReport` JSON; in human output emit a `system_prompt` row ONLY when `!own.system_prompt.is_default()` so existing default human fixture tests stay 100% unchanged! Add unit test `agy_show_config_default_and_override` in `--bin vibe`.
   - Add exhaustive `Agent::Agy` and `HarnessKind::Agy` arms across `commands/mcp/**`, `cli/mcp.rs`, `commands/ai/**`, `commands/prompt/harness_version.rs`, `commands/prompt/supplied_base.rs`.
6. **Bounded Witness Tests (prefixed `agy_`!) & Legacy Gemini Test Updates:**
   - Add `agy_` tests in `--bin vibe`, `cli_wt_exec`, `cli_agent_launch`, `cli_prompt` / `cli_prompt_matrix` covering: 310 KB `agy-hook` chunking + child exclusion (`{}`), `hook` & `agent` carriers, `--agy-carrier` refusal on non-`agy`, `--agent` conflict refusal on `agent` mode vs allowed on `hook`/`read`/`--no-prefix`, project `delivery = "read"` + user `use_prefix = true` → no carrier, 7-harness `use_prefix = false` suppression + `--use-prefix` override + `--` delimiter preservation, `--dry-run --json` zero writes, `--no-store-access` orthogonal to `--no-prefix`, stealth override, `wt exec gemini` rejected, `vibe show config` default vs override.
   - Update existing `cli_agent_preset_identity.rs`, `cli_app_agents.rs`, `cli_registry_mgmt.rs`, `cli_ai_connections.rs` cleanly (preserving negative `"gemini"` assertions!).

## Strict Write Area
ONLY touch files in:
- `crates/vibe-cli/src/cli/{prompt.rs,agent.rs,mcp.rs,wt.rs}`
- `crates/vibe-cli/src/commands/{prompt.rs,agent.rs,wt_exec.rs}`
- `crates/vibe-cli/src/commands/{prompt,agent,show,mcp,ai,wt}/**`
- `crates/vibe-cli/tests/{cli_agent_launch.rs,cli_agent_preset_identity.rs,cli_app_agents.rs,cli_prompt.rs,cli_prompt_matrix.rs,cli_mcp*.rs,cli_registry_mgmt.rs,cli_ai_connections.rs,cli_wt_exec.rs}`

## Required Gates Before Commit
1. `rustfmt --edition 2024 --check <all files you modified>` (and `cargo fmt -p vibe-cli -- --check`)
2. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe agy_`
4. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_exec agy_`
5. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_agent_launch agy_`
6. `cargo test -p vibe-cli --test cli_agent_launch --test cli_agent_preset_identity --test cli_app_agents --test cli_prompt --test cli_prompt_matrix --test cli_wt_exec --test cli_registry_mgmt --test cli_ai_connections`
7. `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (report if any pre-existing untouched `vibe-cli` file has a diagnostic outside your touched files; zero warnings allowed in touched files!)
8. `cargo xtask fs-guard check`
9. `cargo xtask conform check`

## Commit Rule
Create ONE clean human-authored Conventional Commit (NO `Co-authored-by`, NO AI mention, NO push) on `agy-prefix/AGY-04`:
`feat(cli): integrate agy dual carriers, universal use_prefix, and retire legacy gemini`
Report commit SHA, test counts, and gate results via `worker_done`.
Placement: this machine (local), the user named it.
